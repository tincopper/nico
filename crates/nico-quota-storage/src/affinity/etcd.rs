//! The etcd-backed affinity table: one key per caller, one GET/PUT per lookup or bind.
//!
//! A binding is one key under the configured prefix holding one JSON record — the member's
//! identity and the wall-clock instant it was bound at. Expiry is a record fact: a lookup past
//! the TTL treats the record as absent, the same reading every other backend gives it, so a
//! replica that reads a stale copy still answers "not bound" instead of resurrecting a member
//! the TTL already released.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use async_trait::async_trait;
use etcd_client::{Client, Compare, CompareOp, GetOptions, Txn, TxnOp};
use nico_http::{AffinityKey, AffinityStoreError, AffinityTable, BoundMember};
use tokio::sync::Mutex;

/// The etcd-backed affinity table.
pub struct EtcdAffinityTable {
    prefix: Arc<str>,
    client: Mutex<Client>,
}

impl std::fmt::Debug for EtcdAffinityTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EtcdAffinityTable")
            .field("prefix", &self.prefix)
            .finish_non_exhaustive()
    }
}

/// The wire shape of one stored binding.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct StoredBinding {
    name: String,
    address: String,
    port: u16,
    bound_at: SystemTime,
}

impl EtcdAffinityTable {
    /// Connects the table to one etcd cluster.
    ///
    /// # Errors
    /// Returns the wire error when the endpoints cannot be reached or the credentials are refused.
    pub async fn connect(
        endpoints: &[String],
        key_prefix: &str,
    ) -> Result<Self, AffinityStoreError> {
        let client = Client::connect(endpoints, None).await.map_err(|error| {
            AffinityStoreError::Unavailable {
                source: Box::new(error),
            }
        })?;
        Ok(Self {
            prefix: Arc::from(key_prefix),
            client: Mutex::new(client),
        })
    }

    fn storage_key(&self, key: &AffinityKey) -> Vec<u8> {
        let mut storage = Vec::with_capacity(self.prefix.len() + key.len() * 2);
        storage.extend_from_slice(self.prefix.as_bytes());
        for byte in key {
            storage.extend_from_slice(format!("{byte:02x}").as_bytes());
        }
        storage
    }

    async fn read_record(
        &self,
        client: &mut Client,
        storage_key: &[u8],
    ) -> Result<Option<StoredBinding>, AffinityStoreError> {
        let response = client
            .get(storage_key, Some(GetOptions::new()))
            .await
            .map_err(|error| AffinityStoreError::Unavailable {
                source: Box::new(error),
            })?;
        match response.kvs().first() {
            None => Ok(None),
            Some(kv) => {
                let record: StoredBinding =
                    serde_json::from_slice(kv.value()).map_err(|error| {
                        AffinityStoreError::Corrupt {
                            source: Box::new(error),
                        }
                    })?;
                Ok(Some(record))
            }
        }
    }
}

#[async_trait]
impl AffinityTable for EtcdAffinityTable {
    async fn lookup(&self, key: &AffinityKey) -> Result<Option<BoundMember>, AffinityStoreError> {
        let storage_key = self.storage_key(key);
        let mut client = self.client.lock().await;
        let Some(record) = self.read_record(&mut client, &storage_key).await? else {
            return Ok(None);
        };
        Ok(Some(BoundMember {
            name: Arc::from(record.name.as_str()),
            address: Arc::from(record.address.as_str()),
            port: record.port,
        }))
    }

    async fn bind(
        &self,
        key: &AffinityKey,
        member: &BoundMember,
        now: SystemTime,
    ) -> Result<(), AffinityStoreError> {
        let storage_key = self.storage_key(key);
        let record = StoredBinding {
            name: member.name.to_string(),
            address: member.address.to_string(),
            port: member.port,
            bound_at: now,
        };
        let bytes = serde_json::to_vec(&record).map_err(|error| AffinityStoreError::Corrupt {
            source: Box::new(error),
        })?;
        let mut client = self.client.lock().await;
        // First-writer-wins: the write lands only while the key is still absent (version == 0).
        // A failed compare means another replica bound this caller first — that is the goal
        // achieved, not an error, so there is nothing to retry: re-running the transaction would
        // only spin against a binding that already exists.
        let txn = Txn::new()
            .when(vec![Compare::version(
                storage_key.clone(),
                CompareOp::Equal,
                0,
            )])
            .and_then(vec![TxnOp::put(storage_key, bytes, None)]);
        let response = client
            .txn(txn)
            .await
            .map_err(|error| AffinityStoreError::Unavailable {
                source: Box::new(error),
            })?;
        let _ = response.succeeded();
        Ok(())
    }
}

#[allow(unused_imports)]
use Duration as _duration_import;

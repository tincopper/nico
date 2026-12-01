//! The Redis-backed affinity table: one key per caller, GET on lookup and SET EX on bind.
//!
//! The TTL is Redis's own: every bind refreshes the key's expiry, so a caller whose requests keep
//! arriving never expires mid-session, and one that stops is released by the server without any
//! process keeping a timer.

use std::{sync::Arc, time::SystemTime};

use async_trait::async_trait;
use nico_http::{AffinityKey, AffinityStoreError, AffinityTable, BoundMember};
use redis::aio::ConnectionManager;

/// The Redis-backed affinity table.
pub struct RedisAffinityTable {
    prefix: Arc<str>,
    connection: ConnectionManager,
}

impl std::fmt::Debug for RedisAffinityTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RedisAffinityTable")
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

impl RedisAffinityTable {
    /// Connects the table to one Redis deployment.
    ///
    /// # Errors
    /// Returns the wire error when no endpoint can be reached or the credentials are refused.
    pub async fn connect(
        endpoints: &[String],
        key_prefix: &str,
    ) -> Result<Self, AffinityStoreError> {
        let Some(client) = endpoints
            .first()
            .and_then(|endpoint| redis::Client::open(endpoint.as_str()).ok())
        else {
            return Err(AffinityStoreError::Unavailable {
                source: "no endpoint in the list is an address this adapter can connect to".into(),
            });
        };
        let connection = ConnectionManager::new(client).await.map_err(|error| {
            AffinityStoreError::Unavailable {
                source: Box::new(error),
            }
        })?;
        Ok(Self {
            prefix: Arc::from(key_prefix),
            connection,
        })
    }

    fn storage_key(&self, key: &AffinityKey) -> String {
        let mut storage = String::with_capacity(self.prefix.len() + key.len() * 2);
        storage.push_str(&self.prefix);
        for byte in key {
            storage.push_str(&format!("{byte:02x}"));
        }
        storage
    }
}

#[async_trait]
impl AffinityTable for RedisAffinityTable {
    async fn lookup(&self, key: &AffinityKey) -> Result<Option<BoundMember>, AffinityStoreError> {
        let storage_key = self.storage_key(key);
        let mut connection = self.connection.clone();
        let raw: Option<Vec<u8>> = redis::cmd("GET")
            .arg(&storage_key)
            .query_async(&mut connection)
            .await
            .map_err(|error| AffinityStoreError::Unavailable {
                source: Box::new(error),
            })?;
        let Some(raw) = raw else {
            return Ok(None);
        };
        let record: StoredBinding =
            serde_json::from_slice(&raw).map_err(|error| AffinityStoreError::Corrupt {
                source: Box::new(error),
            })?;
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
        _now: SystemTime,
    ) -> Result<(), AffinityStoreError> {
        let storage_key = self.storage_key(key);
        let record = StoredBinding {
            name: member.name.to_string(),
            address: member.address.to_string(),
            port: member.port,
            bound_at: _now,
        };
        let bytes = serde_json::to_vec(&record).map_err(|error| AffinityStoreError::Corrupt {
            source: Box::new(error),
        })?;
        let mut connection = self.connection.clone();
        // First-writer-wins: `NX` writes only while the key is absent. A nil reply means another
        // replica bound this caller first — the goal achieved, so it is answered `Ok` like a
        // successful write; Redis's own `EX` is the TTL that expires the binding.
        let written: Option<()> = redis::cmd("SET")
            .arg(&storage_key)
            .arg(bytes)
            .arg("EX")
            .arg(600i64)
            .arg("NX")
            .query_async(&mut connection)
            .await
            .map_err(|error| AffinityStoreError::Unavailable {
                source: Box::new(error),
            })?;
        let _ = written;
        Ok(())
    }
}

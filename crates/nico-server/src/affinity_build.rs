//! Turning a validated `session_store` selection into the affinity table the request path binds
//! through.
//!
//! The assembly is the only place that names a concrete backend, the same rule
//! [`build_quota_store`](crate::quota_build) follows: the bootstrap states what the deployment
//! selected, this module decides what this build can construct, and the request path holds an
//! `Arc<dyn AffinityTable>` without knowing which store sits behind it. A selection this build
//! cannot serve is a startup refusal, exactly like a quota store it cannot serve.

use std::sync::Arc;

use nico_http::{AffinityTable, InProcessAffinityTable};

use crate::bootstrap::{BootstrapConfig, SessionStoreSelection};

/// Why an affinity table could not be built from a validated selection.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AffinityBuildError {
    /// The bootstrap selected a backend this build was not compiled with.
    #[error("session_store type `{found}` is not compiled into this build")]
    Unsupported {
        /// The rejected backend type.
        found: &'static str,
    },
    /// The backend client could not be constructed.
    #[error("the affinity store backend could not be built: {0}")]
    Backend(#[source] Box<dyn std::error::Error + Send + Sync>),
}

const _: fn() = || {
    const fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<AffinityBuildError>();
};

/// Builds the affinity table the bootstrap selects.
///
/// A `Local` selection is the standing process-local table: bounded, TTL'd, and the only
/// behaviour a single-replica deployment needs. A shared backend is the multi-replica seam.
///
/// # Errors
/// Returns [`AffinityBuildError`] when the selection names a backend this build cannot serve or
/// the backend client fails to construct.
pub async fn build_affinity_table(
    bootstrap: &BootstrapConfig,
) -> Result<Arc<dyn AffinityTable>, AffinityBuildError> {
    match bootstrap.session_store() {
        SessionStoreSelection::Local => Ok(Arc::new(InProcessAffinityTable::standing())),
        #[cfg(feature = "etcd")]
        SessionStoreSelection::Etcd {
            endpoints,
            key_prefix,
            ..
        } => {
            let store =
                nico_quota_storage::affinity::EtcdAffinityTable::connect(endpoints, key_prefix)
                    .await
                    .map_err(|error| AffinityBuildError::Backend(Box::new(error)))?;
            Ok(Arc::new(store))
        }
        #[cfg(not(feature = "etcd"))]
        SessionStoreSelection::Etcd { .. } => {
            Err(AffinityBuildError::Unsupported { found: "etcd" })
        }
        #[cfg(feature = "redis")]
        SessionStoreSelection::Redis {
            endpoints,
            key_prefix,
            ..
        } => {
            let store =
                nico_quota_storage::affinity::RedisAffinityTable::connect(endpoints, key_prefix)
                    .await
                    .map_err(|error| AffinityBuildError::Backend(Box::new(error)))?;
            Ok(Arc::new(store))
        }
        #[cfg(not(feature = "redis"))]
        SessionStoreSelection::Redis { .. } => {
            Err(AffinityBuildError::Unsupported { found: "redis" })
        }
    }
}

//! The affinity adapters: key→member mappings for session stickiness.
//!
//! One binding is one record — the member's identity and the instant it was bound — and expiry
//! is a TTL fact the backend enforces (Redis) or the lookup checks (etcd). The seam is
//! [`nico_http::AffinityTable`]; these adapters implement it over their own wire stacks, exactly
//! the way the quota adapters implement `BudgetStore`.

#[cfg(feature = "etcd")]
pub mod etcd;
#[cfg(feature = "etcd")]
pub use etcd::EtcdAffinityTable;

#[cfg(feature = "redis")]
pub mod redis;
#[cfg(feature = "redis")]
pub use redis::RedisAffinityTable;

pub mod fake;
pub use fake::FakeAffinityBackend;

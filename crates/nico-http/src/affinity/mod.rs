//! Session affinity: which member a caller's requests stick to, and what may unstick them.
//!
//! The contract is deliberately the same shape as every other cross-cutting fact this crate owns:
//! the table stores one mapping, the caller decides what a hit means. `nico-http` owns the key
//! derivation, the TTL arithmetic and the error vocabulary; a backend (the process itself, or a
//! shared store a multi-replica deployment selects) owns only read and write.
//!
//! - **The key is the caller, not the route.** One key space covers every pooled route: the
//!   route id is part of the key, so the same caller across two routes is two bindings, each with
//!   its own member.
//! - **A hit is a preference, not a command.** The bound member must still be selectable —
//!   healthy, in the generation's candidate set — before a request lands on it; the table never
//!   overrides what the health states decided.
//! - **Failure is eventual, not fatal.** A store that cannot answer loses one optimization, not a
//!   request: the caller's answer falls back to the ordinary strategy choice, and nothing in the
//!   response says a table was involved.

use std::{fmt, sync::Arc};

mod local;

use async_trait::async_trait;
pub use local::InProcessAffinityTable;

#[cfg(test)]
mod tests;

/// The identity one affinity binding names: the member a caller's requests go to.
///
/// The three fields are the member's own identity (`MemberId`'s shape, without the upstream name
/// the route already carries). A binding survives a reload exactly as long as these three still
/// name a member of the published table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundMember {
    /// The member's name, as the document's endpoint declared it.
    pub name: Arc<str>,
    /// The member's address.
    pub address: Arc<str>,
    /// The member's port.
    pub port: u16,
}

impl fmt::Display for BoundMember {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.name)
    }
}

/// Why one affinity lookup or write could not complete.
///
/// One variant per decision the caller makes. None of them changes what a request answers: the
/// sticky preference is lost, the ordinary strategy choice stands.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AffinityStoreError {
    /// The backend could not be reached, or the operation timed out.
    #[error("the affinity store is unavailable: {source}")]
    Unavailable {
        /// The underlying cause, kept for logs.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// The backend refused the credentials.
    #[error("the affinity store refused the credentials: {source}")]
    Unauthorized {
        /// The underlying cause, kept for logs.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// A stored record could not be interpreted.
    #[error("a stored affinity record could not be read: {source}")]
    Corrupt {
        /// The underlying cause, kept for logs.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

/// The fixed-width identity of one caller's affinity entry.
///
/// The bytes are opaque to every store and encode `(route, caller)` behind the same
/// domain separation the rest of the request path derives. The caller is the authenticated
/// identity when the request has one, and the client's address otherwise — both live in the same
/// space because a deployment never uses both for one route.
pub type AffinityKey = [u8; 32];

/// Where the affinity bindings live.
///
/// The standing implementation is the process-local table; a multi-replica deployment selects a
/// shared store so "the same caller" means the same member on every replica. The trait is the
/// boundary that keeps the request path identical between them.
#[async_trait]
pub trait AffinityTable: Send + Sync + fmt::Debug {
    /// Returns the member `key` was last bound to, or `None` when no live binding exists.
    async fn lookup(&self, key: &AffinityKey) -> Result<Option<BoundMember>, AffinityStoreError>;

    /// Records that `key`'s requests are served by `member`, **when no live binding exists**.
    ///
    /// The rule is first-writer-wins: one key belongs to the first replica that bound it, and a
    /// replica that finds a binding already present abandons its own write — that is the goal
    /// achieved, not a failure. Concurrent first requests of one caller therefore all stick to the
    /// same member instead of fighting, and a member change travels only through the binding's
    /// own expiry: TTL out, lookup misses, the next request binds fresh. The TTL is the table's
    /// own — the caller states no policy here, because a deployment tunes expiry in one place, not
    /// once per route.
    async fn bind(
        &self,
        key: &AffinityKey,
        member: &BoundMember,
        now: std::time::SystemTime,
    ) -> Result<(), AffinityStoreError>;
}

/// Derives the sticky key of one request, by the most specific caller fact available.
///
/// `sticky_value` — the value of a pool's configured explicit session header — comes first when
/// the request carried one: it is the deployment's own answer to "who is this session". An
/// authenticated identity is next (tenant included in the mix), the client's address last, and the
/// route is always in the mix. Each source hashes into its own domain, so a header value and a
/// subject with the same text are two callers. A request with neither a header value, an identity
/// nor an address (a Unix-socket peer in a test) yields `None` — inventing a key would pile every
/// such caller onto one member.
#[must_use]
pub fn sticky_key(
    ctx: &crate::context::HttpContext,
    sticky_value: Option<&str>,
) -> Option<AffinityKey> {
    let route = ctx.route_id().unwrap_or_default();
    if let Some(value) = sticky_value.filter(|value| !value.is_empty()) {
        return Some(mix_key(route, value, b'H'));
    }
    if let Some(identity) = ctx.identity() {
        let caller = match identity.tenant() {
            Some(tenant) => format!("{tenant}\u{1f}{}", identity.subject()),
            None => identity.subject().to_owned(),
        };
        return Some(mix_key(route, &caller, b'S'));
    }
    let address = ctx.client_ip()?;
    Some(mix_key(route, &address.to_string(), b'A'))
}

/// Mixes `route` and `caller` into the table's fixed-width key, domain-separated by `tag`.
fn mix_key(route: &str, caller: &str, tag: u8) -> AffinityKey {
    let mix = |bytes: &[u8], seed: u64| -> u64 {
        let mut hash = seed;
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    };
    let first = mix(
        caller.as_bytes(),
        mix(route.as_bytes(), 0xcbf2_9ce4_8422_2325 ^ u64::from(tag)),
    );
    let second = mix(caller.as_bytes(), first ^ 0x9e37_79b9_7f4a_7c15);
    let mut key = [0u8; 32];
    key[..8].copy_from_slice(&first.to_be_bytes());
    key[8..16].copy_from_slice(&second.to_be_bytes());
    key[16..24].copy_from_slice(&first.swap_bytes().to_le_bytes());
    key[24..].copy_from_slice(&second.to_le_bytes());
    key
}

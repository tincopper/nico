//! The standing affinity table: a bounded LRU of TTL'd bindings, process-local.
//!
//! The table is the single-replica implementation and the fallback every deployment falls back to
//! when no shared store is configured. One `Mutex<LruCache>` owns every entry, so a lookup and a
//! bind are atomic by construction — the property a shared backend must reproduce with its own
//! transaction semantics.
//!
//! Expiry is lazy: a `lookup` past the entry's TTL treats it as absent and the bind that follows
//! opens a fresh one. Nothing schedules expiry, because nothing reads an expired binding.

use std::{
    fmt,
    num::NonZeroUsize,
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

use async_trait::async_trait;
use lru::LruCache;

use super::{AffinityKey, AffinityStoreError, AffinityTable, BoundMember};

/// The TTL one binding lives for.
///
/// One duration for the whole table on purpose: a deployment tunes expiry in one place (the
/// document's per-route override composes with this by being the value the caller passes to
/// `bind` through the table's own constructor), and a per-entry expiry would make "how long does
/// a session stick" a property of the request.
const DEFAULT_TTL: Duration = Duration::from_secs(600);

/// One entry: the member the caller is bound to, and when the binding was made.
#[derive(Debug, Clone)]
struct Entry {
    member: BoundMember,
    bound_at: SystemTime,
}

/// The standing affinity table: a bounded LRU of TTL'd bindings.
pub struct InProcessAffinityTable {
    entries: Mutex<LruCache<AffinityKey, Entry>>,
    ttl: Duration,
}

impl InProcessAffinityTable {
    /// Builds an empty table holding at most `max_keys` callers, each binding living `ttl`.
    #[must_use]
    pub fn new(max_keys: usize, ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(LruCache::new(
                NonZeroUsize::new(max_keys).unwrap_or(NonZeroUsize::MAX),
            )),
            ttl,
        }
    }

    /// Builds the table with the standing defaults: 10 000 callers, a 10-minute TTL.
    #[must_use]
    pub fn standing() -> Self {
        Self::new(10_000, DEFAULT_TTL)
    }

    /// Takes the table's lock, recovering a poisoned one.
    fn lock(&self) -> MutexGuard<'_, LruCache<AffinityKey, Entry>> {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Reports whether `entry` is still live at `now`.
    fn live(entry: &Entry, ttl: Duration, now: SystemTime) -> bool {
        now.duration_since(entry.bound_at).unwrap_or(Duration::ZERO) < ttl
    }
}

impl Default for InProcessAffinityTable {
    fn default() -> Self {
        Self::standing()
    }
}

impl fmt::Debug for InProcessAffinityTable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("InProcessAffinityTable")
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl AffinityTable for InProcessAffinityTable {
    async fn lookup(&self, key: &AffinityKey) -> Result<Option<BoundMember>, AffinityStoreError> {
        let now = SystemTime::now();
        let mut entries = self.lock();
        let Some(entry) = entries.get(key) else {
            return Ok(None);
        };
        if Self::live(entry, self.ttl, now) {
            Ok(Some(entry.member.clone()))
        } else {
            // An expired binding is as good as absent: pop it so the LRU's recency tracks the
            // callers that still have live sessions.
            entries.pop_entry(key);
            Ok(None)
        }
    }

    async fn bind(
        &self,
        key: &AffinityKey,
        member: &BoundMember,
        _now: SystemTime,
    ) -> Result<(), AffinityStoreError> {
        let now = SystemTime::now();
        let mut entries = self.lock();
        // First-writer-wins: a live binding belongs to whoever bound it first. The single lock
        // makes read-and-keep atomic, which is the property the shared backends reproduce with
        // their own compare-and-put. An expired binding is as good as absent, so it is replaced —
        // that is the TTL-out path, not an overwrite.
        if let Some(entry) = entries.get(key) {
            if Self::live(entry, self.ttl, now) {
                return Ok(());
            }
            entries.pop_entry(key);
        }
        entries.put(
            *key,
            Entry {
                member: member.clone(),
                bound_at: now,
            },
        );
        Ok(())
    }
}

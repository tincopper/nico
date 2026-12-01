//! The store one mock server serves, driven directly by the test that owns the handle.
//!
//! It keeps the per-key revision history of every key written through it: a *watch* replays from
//! the history of the key it watches (the configuration document), and a *range* reads one key's
//! newest entry. A live broadcast carries a change to every watcher of the matching key. Nothing
//! here knows the wire: the services read this state and translate it.
//!
//! Multi-key is what makes the store an honest etcd double rather than a document reader: adapters
//! beyond the configuration source (the affinity tables) bind keys of their own, and their CAS
//! semantics need a store that can say "this key exists, that one does not".

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use tokio::sync::broadcast;

/// One key's revisions, ascending. An empty value is the tombstone a delete leaves behind.
pub(super) type History = Vec<(i64, Vec<u8>)>;

/// Unlocks a poisoned lock by keeping the state: a test harness with a panicked test is already a
/// failed test, so the data is safe to read.
pub(super) fn held<'a, T>(
    lock: Result<MutexGuard<'a, T>, PoisonError<MutexGuard<'a, T>>>,
) -> MutexGuard<'a, T> {
    lock.unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One live change the store broadcasts to its watch streams.
#[derive(Debug, Clone)]
pub(super) struct LiveChange {
    pub(super) key: Vec<u8>,
    pub(super) revision: i64,
    pub(super) value: Vec<u8>,
}

/// The shared state one server instance serves, driven directly by its tests.
#[derive(Debug)]
pub struct StoreState {
    /// Every key's full history, ascending by revision. An empty value is a delete tombstone.
    keys: Mutex<HashMap<Vec<u8>, History>>,
    /// The revision the store hands out next; global across keys, like etcd's.
    next_revision: Mutex<i64>,
    /// When set, every operation is refused with `permission_denied`.
    require_auth: Mutex<bool>,
    /// When set, every watch starting at or before this revision is canceled naming it.
    compact_to: Mutex<Option<i64>>,
    /// The live tail every watch stream subscribes to.
    live: broadcast::Sender<LiveChange>,
}

impl StoreState {
    /// Builds an empty store: no history, nothing compacted, no auth required.
    pub(super) fn new() -> Self {
        let (live, _initial) = broadcast::channel(64);
        Self {
            keys: Mutex::new(HashMap::new()),
            next_revision: Mutex::new(0),
            require_auth: Mutex::new(false),
            compact_to: Mutex::new(None),
            live,
        }
    }

    /// Stores a new revision of `key`, returns its mod revision, and broadcasts the change.
    ///
    /// The key is the caller's to state: the configuration-source scenarios pass the same key
    /// their bootstrap file names, so the mock serves exactly the document the adapter reads.
    pub fn put(&self, key: &[u8], value: &[u8]) -> i64 {
        self.append(key, value.to_vec())
    }

    /// Deletes `key`: a tombstone revision, broadcast like any other change.
    pub fn delete(&self, key: &[u8]) -> i64 {
        self.append(key, Vec::new())
    }

    /// Returns `key`'s newest value, or `None` when the key does not exist (or was deleted).
    pub fn get(&self, key: &[u8]) -> Option<Vec<u8>> {
        let history = self.history_of(key)?;
        history
            .last()
            .filter(|(_, value)| !value.is_empty())
            .map(|(_, value)| value.clone())
    }

    /// Atomically puts `key` = `value` only while `key` does not exist.
    ///
    /// Returns `true` when the write landed (the key was absent) and `false` when a live value
    /// was already there — the mock's own compare-and-put, matching real etcd's
    /// `version == 0` create-only transaction in one atomic step, which is what makes the mock
    /// itself race-free for the scenarios that assert CAS semantics.
    pub(super) fn put_if_absent(&self, key: &[u8], value: Vec<u8>) -> bool {
        let mut keys = held(self.keys.lock());
        let exists = keys
            .get(key)
            .and_then(|history| history.last())
            .is_some_and(|(_, value)| !value.is_empty());
        if exists {
            return false;
        }
        let revision = {
            let mut next = held(self.next_revision.lock());
            *next += 1;
            *next
        };
        keys.entry(key.to_vec())
            .or_default()
            .push((revision, value.clone()));
        drop(keys);
        let _ = self.live.send(LiveChange {
            key: key.to_vec(),
            revision,
            value,
        });
        true
    }

    fn append(&self, key: &[u8], value: Vec<u8>) -> i64 {
        let revision = {
            let mut next = held(self.next_revision.lock());
            *next += 1;
            *next
        };
        held(self.keys.lock())
            .entry(key.to_vec())
            .or_default()
            .push((revision, value.clone()));
        // No receivers is the normal case before a watch is established; the change is still in
        // the history for replay.
        let _ = self.live.send(LiveChange {
            key: key.to_vec(),
            revision,
            value,
        });
        revision
    }

    /// Sets the auth requirement. Every operation afterwards is refused until cleared.
    ///
    /// This is a *server-side* refusal — `permission_denied`, as a cluster with authentication
    /// enabled answers a client that presented no token — and it is independent of the credentials a
    /// server is started with, which refuse at the token check instead.
    pub fn set_require_auth(&self, required: bool) {
        *held(self.require_auth.lock()) = required;
    }

    /// Compacts history at or below `revision`: every watch starting there is canceled naming it,
    /// exactly as the roadmap's semantics state.
    pub fn compact(&self, revision: i64) {
        *held(self.compact_to.lock()) = Some(revision);
    }

    pub(super) fn auth_refused(&self) -> bool {
        *held(self.require_auth.lock())
    }

    pub(super) fn current_revision(&self) -> i64 {
        *held(self.next_revision.lock())
    }

    /// One key's history, ascending; empty when the key was never written.
    pub(super) fn history_of(&self, key: &[u8]) -> Option<History> {
        held(self.keys.lock()).get(key).cloned()
    }

    pub(super) fn compact_to(&self) -> Option<i64> {
        *held(self.compact_to.lock())
    }

    pub(super) fn subscribe(&self) -> broadcast::Receiver<LiveChange> {
        self.live.subscribe()
    }
}

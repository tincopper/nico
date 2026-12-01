//! The deterministic affinity backend: the mapping semantics real adapters must reproduce.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, SystemTime},
};

use async_trait::async_trait;
use nico_http::{AffinityKey, AffinityStoreError, AffinityTable, BoundMember};

/// One backend's worth of bindings, with the failure to inject.
pub struct FakeAffinityBackend {
    bindings: Mutex<HashMap<AffinityKey, (BoundMember, SystemTime)>>,
    failure: Mutex<Option<AffinityStoreError>>,
}

impl FakeAffinityBackend {
    /// Builds an empty backend with the standing TTL.
    #[must_use]
    pub fn new() -> Self {
        Self {
            bindings: Mutex::new(HashMap::new()),
            failure: Mutex::new(None),
        }
    }

    /// Makes every subsequent operation fail with the given error, until cleared.
    pub fn fail_with(&self, error: AffinityStoreError) {
        *self.lock_failure() = Some(error);
    }

    /// Clears the injected failure.
    pub fn clear_failure(&self) {
        *self.lock_failure() = None;
    }

    fn lock_failure(&self) -> std::sync::MutexGuard<'_, Option<AffinityStoreError>> {
        self.failure
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn lock_bindings(
        &self,
    ) -> std::sync::MutexGuard<'_, HashMap<AffinityKey, (BoundMember, SystemTime)>> {
        self.bindings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Default for FakeAffinityBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FakeAffinityBackend {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FakeAffinityBackend")
            .finish_non_exhaustive()
    }
}

#[async_trait]
impl AffinityTable for FakeAffinityBackend {
    async fn lookup(&self, key: &AffinityKey) -> Result<Option<BoundMember>, AffinityStoreError> {
        if let Some(error) = self.lock_failure().take() {
            return Err(error);
        }
        let bindings = self.lock_bindings();
        let Some((member, bound_at)) = bindings.get(key) else {
            return Ok(None);
        };
        let elapsed = SystemTime::now()
            .duration_since(*bound_at)
            .unwrap_or(Duration::ZERO);
        if elapsed >= Duration::from_secs(600) {
            return Ok(None);
        }
        Ok(Some(member.clone()))
    }

    async fn bind(
        &self,
        key: &AffinityKey,
        member: &BoundMember,
        _now: SystemTime,
    ) -> Result<(), AffinityStoreError> {
        if let Some(error) = self.lock_failure().take() {
            return Err(error);
        }
        let mut bindings = self.lock_bindings();
        // First-writer-wins: a live binding stays. An expired one is as good as absent and is
        // replaced — the TTL-out path, not an overwrite.
        if let Some((_, bound_at)) = bindings.get(key) {
            let elapsed = SystemTime::now()
                .duration_since(*bound_at)
                .unwrap_or(Duration::ZERO);
            if elapsed < Duration::from_secs(600) {
                return Ok(());
            }
        }
        bindings.insert(*key, (member.clone(), SystemTime::now()));
        Ok(())
    }
}

//! The hot-reload half of the inbound identity: the watcher that swaps a listener's certificates.
//!
//! [`CertReloader`] is the poll-and-digest watch over one listener's whole identity set — the
//! default pair plus every SNI override — and [`ReloadOutcome`]/[`ReloadFailure`] are the
//! vocabulary one pass answers with. The cadence belongs to the caller (`nico-server`'s
//! background service); this module owns only what one pass means.
//!
//! No type here prints certificate or key material: the identity's paths are configuration and
//! are printed through [`InboundTls`]'s `Display`; the bytes and the key are not.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use sha2::{Digest as _, Sha256};

use super::{
    DynamicCertResolver, IdentityReadError, InboundTls, ServerIdentityError, certified_key,
    read_identity,
};

/// What one reloader pass did about the identity it watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReloadOutcome {
    /// The identity files hold the bytes this process already serves.
    NoChange,
    /// The files hold a new valid identity: it has been swapped in for future handshakes.
    Swapped,
}

impl ReloadOutcome {
    /// The `result` value the reload metric carries.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NoChange => "unchanged",
            Self::Swapped => "swapped",
        }
    }
}

/// Watches one listener's identity set — the default pair plus every SNI override — and swaps the
/// listener's certificates when a new valid set appears.
///
/// The watch is **poll-and-digest**: each pass reads every file of every identity (default first,
/// then each override in declaration order), hashes the bytes, and only when the batch's digest
/// changed does it validate and swap. Certificates change rarely and are written atomically
/// (rename) by the tools that rotate them, so a poll finds every real change without a second
/// file-watch stack. A pass whose files fail to read or validate keeps the previous identity set
/// serving **as a whole** — a bad override never leaves a half-swapped listener — and returns that
/// failure as the pass's [`Err`]; the next pass retries on its own.
#[derive(Debug)]
pub struct CertReloader {
    identity: InboundTls,
    pub(super) resolver: Arc<DynamicCertResolver>,
    /// The digest of the bytes the last pass saw, so a poll over unchanged files costs a read and
    /// a hash and nothing else.
    seen: Mutex<Option<[u8; 32]>>,
}

impl CertReloader {
    /// Builds a reloader for one identity set over one listener's resolver.
    ///
    /// The identities' files were already read and paired when the listener was built, so the
    /// initial digest is primed from those same bytes the caller passes in — one digest over the
    /// default pair's bytes followed by each override's, in the same order a watch pass reads
    /// them (default first, then overrides in declaration order).
    #[must_use]
    pub fn new(
        identity: InboundTls,
        resolver: Arc<DynamicCertResolver>,
        primed: &[(Vec<u8>, Vec<u8>)],
    ) -> Self {
        let mut hasher = Sha256::new();
        for (certificate, key) in primed {
            hasher.update(certificate);
            hasher.update(key);
        }
        Self {
            identity,
            resolver,
            seen: Mutex::new(Some(hasher.finalize().into())),
        }
    }

    /// The identity this reloader watches.
    #[must_use]
    pub fn identity(&self) -> &InboundTls {
        &self.identity
    }

    /// Runs one watch pass: re-read the whole identity set, compare, and swap when a new valid
    /// set appears.
    ///
    /// The set is swapped as one fact: the default slot and the SNI map are replaced together,
    /// after every identity in the batch validated. Any failure keeps the previous set serving.
    ///
    /// # Errors
    /// Returns the failure that made this pass keep the previous identities (a read error or an
    /// identity error), so the caller can log it; the listener keeps serving either way.
    pub fn reload(&self) -> Result<ReloadOutcome, ReloadFailure> {
        let mut hasher = Sha256::new();
        let mut loaded = Vec::new();
        for identity in self.identity.all_identities() {
            let (certificate, key) = read_identity(&identity)?;
            hasher.update(&certificate);
            hasher.update(&key);
            let certified = certified_key(&certificate, &key).map_err(|source| ReloadFailure {
                field: source.field(),
                source: Box::new(source),
            })?;
            loaded.push(certified);
        }
        let digest: [u8; 32] = hasher.finalize().into();
        if self.locked_seen() == Some(digest) {
            return Ok(ReloadOutcome::NoChange);
        }

        // `all_identities` yields the default pair first, so the batch always has at least one
        // entry; `split_first` states that instead of panicking on it.
        let (default, sni_keys) = loaded.split_first().ok_or_else(|| ReloadFailure {
            field: "cert_file",
            source: Box::new(ServerIdentityError::EmptyCertificates),
        })?;
        let sni: HashMap<String, Arc<rustls::sign::CertifiedKey>> = self
            .identity
            .sni()
            .iter()
            .zip(sni_keys.iter())
            .map(|(entry, key)| (entry.host().to_owned(), Arc::clone(key)))
            .collect();
        self.resolver.swap(Arc::clone(default));
        self.resolver.swap_sni(sni);
        *self
            .seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(digest);
        Ok(ReloadOutcome::Swapped)
    }

    /// Reads the last-seen digest, recovering a poisoned lock (a poisoned guard still describes
    /// the last complete pass).
    fn locked_seen(&self) -> Option<[u8; 32]> {
        match self.seen.lock() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
}

/// Why one watch pass kept the previous identity.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
#[error("`{field}`: {source}")]
pub struct ReloadFailure {
    /// The identity file this failure belongs to: `cert_file` or `key_file`.
    pub field: &'static str,
    /// The underlying failure, typed so the caller can classify without re-parsing text.
    #[source]
    pub source: Box<ServerIdentityError>,
}

impl From<IdentityReadError> for ReloadFailure {
    fn from(error: IdentityReadError) -> Self {
        let field = match error {
            IdentityReadError::Certificate { .. } => "cert_file",
            IdentityReadError::Key { .. } => "key_file",
        };
        Self {
            field,
            source: Box::new(match error {
                IdentityReadError::Certificate { source } => {
                    ServerIdentityError::CertificatePem { source }
                }
                IdentityReadError::Key { source } => ServerIdentityError::KeyPem { source },
            }),
        }
    }
}

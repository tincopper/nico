//! The `mtls` kind: admission over the identity the connection layer established.
//!
//! A mutual-TLS listener already proved the caller before any plugin ran — the request filter
//! injects the certificate's fingerprint as an identity whose `source` is `mtls`. This kind is
//! the *authorization* half of that fact: it reads the identity, states who may still connect,
//! and refuses anyone else. It never establishes an identity itself, so a document that runs it
//! without a mutual-TLS listener is answered with the missing-credential refusal the connection
//! gap deserves.
//!
//! The allowlist is a set of SHA-256 certificate fingerprints, lowercase hex — the exact shape
//! the identity's subject carries. Validation refuses uppercase and wrong lengths at compile
//! time, the same rule the WASM artifact signature's digest applies, so a mis-pasted fingerprint
//! refuses the publication instead of silently never matching.
//!
//! The two refusals separate two facts: no certificate presented (`401 auth_missing`) means the
//! connection gap is the caller's; a fingerprint outside the allowlist (`403 forbidden`) means
//! the caller proved itself and the deployment declined it.

use std::{collections::HashSet, sync::Arc};

use nico_http::{Outcome, Plugin, PluginContext, PluginError, PluginInfo, PluginResult};

use crate::{PluginError as ConfigError, rejection::AuthRejections};

/// What an operator can learn about this kind before enabling it: one fingerprint in the list,
/// the shape every entry carries.
pub(crate) const DEFAULT_CONFIG: &str =
    r#"{"fingerprints":["<sha256 fingerprint, lowercase hex>"]}"#;

/// What an operator can learn about this kind before enabling it.
pub(crate) const INFO: PluginInfo = PluginInfo::new(
    env!("CARGO_PKG_VERSION"),
    "admission by client-certificate fingerprint over a mutual-TLS connection",
    DEFAULT_CONFIG,
);

/// The authenticated-connection source this kind authorizes.
///
/// The request filter names the connection layer's identity exactly this; a plugin establishing
/// an identity from a header or a token uses its own instance name, so the check is precise about
/// which fact it is admitting.
const MTLS_SOURCE: &str = "mtls";

/// One `mtls` entry: the instance that runs it and the fingerprints it admits.
pub(crate) struct MtlsPlugin {
    /// The plugin instance name: it becomes the `plugin` field of a refusal's log record.
    instance: Arc<str>,
    /// The certificates that may still connect.
    fingerprints: HashSet<String>,
    rejections: AuthRejections,
    /// The refusal for a proven-but-declined caller.
    forbidden: Arc<Rejection>,
}

use nico_http::Rejection;

impl MtlsPlugin {
    /// Builds one filter from its compiled entry and refusals.
    pub(crate) fn new(
        instance: Arc<str>,
        fingerprints: HashSet<String>,
        rejections: AuthRejections,
        forbidden: Arc<Rejection>,
    ) -> Self {
        Self {
            instance,
            fingerprints,
            rejections,
            forbidden,
        }
    }

    /// Logs the reason and answers with the rejection it describes.
    fn refuse(&self, detail: &'static str, rejection: Arc<Rejection>) -> PluginError {
        tracing::debug!(
            plugin = %self.instance,
            reason = detail,
            "the request was not admitted"
        );
        PluginError::Refused {
            rejection,
            detail,
            retry_after: None,
        }
    }
}

#[async_trait::async_trait]
impl Plugin for MtlsPlugin {
    fn name(&self) -> &str {
        &self.instance
    }

    fn info(&self) -> PluginInfo {
        INFO
    }

    async fn on_request(&self, ctx: &mut dyn PluginContext) -> PluginResult {
        // The connection layer's identity is the fact this kind authorizes. Anything else — no
        // identity at all, or one a header plugin established — is "no certificate presented",
        // whatever the caller's token says: this entry only answers for a mutual-TLS handshake.
        let admitted = ctx.authn_source() == Some(MTLS_SOURCE)
            && ctx
                .identity()
                .is_some_and(|subject| self.fingerprints.contains(subject));
        if admitted {
            return Ok(Outcome::Continue);
        }
        if ctx.authn_source() == Some(MTLS_SOURCE) {
            // The caller proved itself; the deployment declined it.
            return Err(self.refuse(
                "the certificate is not admitted",
                Arc::clone(&self.forbidden),
            ));
        }
        Err(self.refuse("no client certificate presented", self.rejections.missing()))
    }
}

/// Checks one fingerprint's shape: 64 lowercase hex characters.
///
/// The identity's subject is always lowercase hex — the hash is rendered that way — so an
/// uppercase entry could never match, and a wrong length could never name a real certificate.
/// Refusing the shapes that cannot work is the document speaking plainly.
pub(crate) fn check_fingerprint(plugin: &str, fingerprint: &str) -> Result<(), ConfigError> {
    let hex_ok = fingerprint.len() == 64
        && fingerprint
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if hex_ok {
        Ok(())
    } else {
        Err(crate::invalid_parameter(
            plugin,
            "fingerprints",
            "must be a SHA-256 fingerprint as lowercase hex (64 characters), the form the \
             request log's `authn.subject` carries",
        ))
    }
}

/// Compiles the allowlist, refusing an empty set or a malformed entry.
///
/// # Errors
/// [`crate::PluginError::InvalidParameter`] when the list is empty or an entry is not the
/// fingerprint shape the identity's subject carries.
pub(crate) fn compile_fingerprints(
    plugin: &str,
    entries: &[String],
) -> Result<HashSet<String>, ConfigError> {
    if entries.is_empty() {
        return Err(crate::invalid_parameter(
            plugin,
            "fingerprints",
            "must name at least one certificate; an empty allowlist admits nobody and is a \
             mistake rather than a policy",
        ));
    }
    let mut fingerprints = HashSet::with_capacity(entries.len());
    for fingerprint in entries {
        check_fingerprint(plugin, fingerprint)?;
        fingerprints.insert(fingerprint.clone());
    }
    Ok(fingerprints)
}

//! The `mtls` kind's factory: the one place a `mtls` entry becomes a running plugin.
//!
//! The factory owns everything fallible about the kind, so publication only asks it to build an
//! instance and the request path reads the result:
//!
//! 1. [`MtlsConfig`](super::config::MtlsConfig) reads `config` with `deny_unknown_fields` — the
//!    field names are this kind's, not the document model's;
//! 2. the allowlist is validated — lowercase hex, at least one entry;
//! 3. the refusals are compiled: the authentication pair plus the authorization refusal;
//! 4. the plugin is built over them.
//!
//! A failure at any step keeps the last known good document in service: it never becomes a request
//! failure, and it never quotes a credential value.

use std::sync::Arc;

use nico_core::PluginSpec;
use nico_http::{Plugin, PluginBuildError, PluginFactory, PluginPhase};

use super::MtlsPlugin;
use crate::{build_failure, rejection};

/// Loads the `mtls` kind.
pub(crate) struct MtlsFactory;

impl PluginFactory for MtlsFactory {
    fn kind(&self) -> &'static str {
        "mtls"
    }

    fn phase(&self) -> PluginPhase {
        // Admission over an existing identity: it runs with the authenticators, before anything
        // that charges a quota against a caller the deployment may be declining anyway.
        PluginPhase::Authenticate
    }

    fn default_config(&self) -> &'static str {
        super::plugin::DEFAULT_CONFIG
    }

    fn build(&self, spec: &PluginSpec) -> Result<Arc<dyn Plugin>, PluginBuildError> {
        let name = spec.name();
        let config = super::config::MtlsConfig::from_spec(spec)
            .map_err(|error| build_failure(name, error))?;
        let rejections = rejection::auth(name, None).map_err(|error| build_failure(name, error))?;
        let forbidden =
            rejection::forbidden(name, None).map_err(|error| build_failure(name, error))?;
        let plugin = MtlsPlugin::new(
            Arc::from(name),
            config.into_fingerprints(),
            rejections,
            forbidden,
        );
        Ok(Arc::new(plugin))
    }
}

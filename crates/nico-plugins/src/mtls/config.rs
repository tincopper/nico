//! The `mtls` kind's own configuration, read from the entry's `config` value.
//!
//! `nico_core` owns the envelope (`name`, `kind`, `enabled`); the field names below are this
//! kind's alone, checked while the document is compiled — the same publication step, the same
//! last-known-good behaviour — with `deny_unknown_fields`.

use std::collections::HashSet;

use nico_core::PluginSpec;
use serde::Deserialize;

use crate::PluginError;

/// One `mtls` entry's configuration, exactly as the document wrote it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MtlsConfig {
    /// The certificate fingerprints this entry admits.
    pub(crate) fingerprints: Vec<String>,
}

impl MtlsConfig {
    /// Reads one entry's `config` value and checks every rule of this kind.
    ///
    /// # Errors
    /// [`PluginError::InvalidParameter`] on an unknown field, an empty allowlist, or an
    /// entry that is not the fingerprint shape the identity's subject carries.
    pub(crate) fn from_spec(spec: &PluginSpec) -> Result<Self, PluginError> {
        let config: Self = crate::config_value(spec)?;
        config.validate(spec.name())?;
        Ok(config)
    }

    fn validate(&self, plugin: &str) -> Result<(), PluginError> {
        crate::mtls::compile_fingerprints(plugin, &self.fingerprints)?;
        Ok(())
    }

    /// Returns the compiled allowlist.
    pub(crate) fn into_fingerprints(self) -> HashSet<String> {
        self.fingerprints.into_iter().collect()
    }
}

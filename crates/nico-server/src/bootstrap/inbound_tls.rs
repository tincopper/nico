//! A `tls` block: the certificate and key one listener presents.
//!
//! The block describes an inbound identity, not the roots an upstream handshake trusts. The latter
//! is `proxy.tls`, which is the opposite direction and a different section. Two places carry this
//! block — an `http.listeners[]` entry and the optional `metrics` section — so it lives here rather
//! than under either of them: both callers have to reach the same conclusion, because a present
//! block without both files is a configuration error and never "TLS off". An operator who wrote the
//! block meant to terminate TLS, and silently serving plaintext would be the worst possible
//! fallback.
//!
//! Validation is deliberately done while the bootstrap file is read. Pingora's path-based TLS
//! settings load the files again during `build()` and panic on a bad or changed pair; the service
//! that consumes these settings re-checks the identity before building its listener, so a file that
//! changes in between is a clean startup failure, not an abort inside the framework.

use std::{collections::HashSet, fs, path::PathBuf};

use nico_http::{InboundTls, SniCert, validate_server_identity};
use serde::{Deserialize, Deserializer};

use super::BootstrapError;

/// One `tls` block exactly as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawTlsIdentity {
    cert_file: Option<PathBuf>,
    key_file: Option<PathBuf>,
    /// Per-host certificate overrides served on the same listener via SNI.
    sni: Option<Vec<RawSniCert>>,
    /// The trust root client certificates must chain to; present means mutual TLS.
    client_ca_file: Option<PathBuf>,
    /// The revocation list client certificates are checked against; requires `client_ca_file`.
    client_crl_file: Option<PathBuf>,
    /// Opt-in hot reload: absent means the identity is read once at startup.
    reload: Option<bool>,
}

/// One `sni` entry exactly as written.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSniCert {
    host: String,
    cert_file: PathBuf,
    key_file: PathBuf,
}

/// Reads a `tls` key when it is present, including when its body is empty.
///
/// An empty `tls:` deserializes as `None`, which would be indistinguishable from an omitted block —
/// and an omitted block means plaintext. Mapping it to an empty block lets [`RawTlsIdentity::resolve`]
/// report the missing file instead of serving plaintext where the operator asked for TLS.
///
/// # Errors
/// Returns the deserializer's error when the block is not a mapping, or has unknown fields.
pub(super) fn section<'de, D>(deserializer: D) -> Result<Option<RawTlsIdentity>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<RawTlsIdentity>::deserialize(deserializer)?.or(Some(RawTlsIdentity::default())))
}

impl RawTlsIdentity {
    /// Reads and validates the identity this block names.
    ///
    /// `field` is the block's own dotted path — `http.listeners[2].tls` or `metrics.tls` — because
    /// the section that owns the block is the only one that knows how it is named: a listener entry
    /// has an index, the self-reporting section does not, and an error has to point at the place the
    /// operator wrote rather than at the section as a whole.
    ///
    /// # Errors
    /// Returns [`BootstrapError::InvalidField`] naming `{field}.cert_file` or `{field}.key_file`
    /// when a file is missing, unreadable, or not a usable certificate/key pair. Neither the files'
    /// contents nor the underlying decoder's payload become part of the message.
    pub(super) fn resolve(&self, field: &str) -> Result<InboundTls, BootstrapError> {
        let cert_file = required(field, &self.cert_file, "cert_file")?;
        let key_file = required(field, &self.key_file, "key_file")?;

        // The overrides are validated exactly like the default pair: a file a handshake can be
        // answered with is a file whose bytes were checked before the listener was built. A host
        // that appears twice would make which certificate serves that name ambiguous, so the
        // duplicate is refused rather than resolved by order.
        let mut sni = Vec::new();
        let mut seen = HashSet::new();
        for entry in self.sni.as_deref().unwrap_or_default() {
            if entry.host.is_empty() {
                return Err(invalid(field, "sni.host", "must not be empty"));
            }
            let host = entry.host.to_ascii_lowercase();
            if !seen.insert(host.clone()) {
                return Err(invalid(
                    field,
                    "sni",
                    format!("names host `{host}` more than once"),
                ));
            }
            let certificate = fs::read(&entry.cert_file).map_err(|source| {
                invalid(
                    field,
                    "sni.cert_file",
                    format!("could not be read: {source}"),
                )
            })?;
            let key = fs::read(&entry.key_file).map_err(|source| {
                invalid(
                    field,
                    "sni.key_file",
                    format!("could not be read: {source}"),
                )
            })?;
            validate_server_identity(&certificate, &key).map_err(|error| {
                invalid(
                    field,
                    "sni",
                    format!("is not a usable TLS identity for `{host}`: {error}"),
                )
            })?;
            sni.push(SniCert::new(
                host,
                entry.cert_file.clone(),
                entry.key_file.clone(),
            ));
        }

        let certificate = fs::read(&cert_file).map_err(|source| {
            invalid(field, "cert_file", format!("could not be read: {source}"))
        })?;
        let key = fs::read(&key_file)
            .map_err(|source| invalid(field, "key_file", format!("could not be read: {source}")))?;

        validate_server_identity(&certificate, &key).map_err(|error| {
            invalid(
                field,
                error.field(),
                format!("is not a usable TLS identity: {error}"),
            )
        })?;
        // The client CA is a trust root: it is read and checked here like every other startup-time
        // root, and it never reloads (the acceptor bakes it in; the same semantics as the upstream
        // `proxy.tls.ca_file`). Its error names the field, never the bytes.
        let client_ca_file = match self
            .client_ca_file
            .as_ref()
            .filter(|path| !path.as_os_str().is_empty())
        {
            Some(path) => {
                let bytes = fs::read(path).map_err(|source| {
                    invalid(
                        field,
                        "client_ca_file",
                        format!("could not be read: {source}"),
                    )
                })?;
                nico_http::validate_client_ca(&bytes)
                    .map_err(|reason| invalid(field, "client_ca_file", reason))?;
                Some(path.clone())
            }
            None => None,
        };
        // The revocation list is a fact *about* client certificates: without the CA that issued
        // them there is nothing to check, so a lone `client_crl_file` is a configuration error
        // rather than a list the process would quietly forget.
        let client_crl_file = match self
            .client_crl_file
            .as_ref()
            .filter(|path| !path.as_os_str().is_empty())
        {
            Some(path) => {
                if client_ca_file.is_none() {
                    return Err(invalid(
                        field,
                        "client_crl_file",
                        "requires `client_ca_file`: a revocation list checks certificates a \
                         client CA has issued, and no CA is configured",
                    ));
                }
                let bytes = fs::read(path).map_err(|source| {
                    invalid(
                        field,
                        "client_crl_file",
                        format!("could not be read: {source}"),
                    )
                })?;
                nico_http::validate_client_crl(&bytes)
                    .map_err(|reason| invalid(field, "client_crl_file", reason))?;
                Some(path.clone())
            }
            None => None,
        };
        Ok(InboundTls::from_bootstrap(cert_file, key_file)
            .with_sni(sni)
            .with_client_ca_option(client_ca_file)
            .with_client_crl_option(client_crl_file)
            .with_reload(self.reload.unwrap_or(false)))
    }
}

/// Returns one required path, or the field error naming it.
fn required(
    field: &str,
    path: &Option<PathBuf>,
    name: &'static str,
) -> Result<PathBuf, BootstrapError> {
    match path.as_ref().filter(|path| !path.as_os_str().is_empty()) {
        Some(path) => Ok(path.clone()),
        None => Err(invalid(
            field,
            name,
            "is required when the `tls` block is present",
        )),
    }
}

/// Builds the rejection for a field of one `tls` block.
fn invalid(
    field: &str,
    name: &'static str,
    reason: impl Into<std::borrow::Cow<'static, str>>,
) -> BootstrapError {
    BootstrapError::InvalidField {
        field: format!("{field}.{name}").into(),
        reason: reason.into(),
    }
}

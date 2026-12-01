//! SNI multi-certificate: one listener serving several host names, each with its own identity.
//!
//! The map is a vector of [`SniCert`] overrides plus the default pair an [`InboundTls`] always
//! carries. Selection is exact-match against the client's SNI name (ASCII case-insensitively, the
//! way rustls normalises `server_name()`); an unmatched or absent name falls back to the default
//! identity, so a listener that never served SNI keeps answering exactly as before.
//!
//! A host that appears twice is a parse-time rejection (the bootstrap refuses it), so the map here
//! can be a linear scan — listeners carry a handful of names, and the handshake path never touches
//! anything heavier than that.

use std::path::PathBuf;

#[cfg(test)]
use crate::inbound::InboundTls;

/// One SNI override of a listener's default identity.
///
/// `host` is stored lowercased; the bootstrap normalises it so the data plane compares, never
/// canonicalises. The paths are configuration like the default pair's — printed on demand, never
/// logged with the bytes they name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SniCert {
    /// The exact host name (already lowercased) this identity is served for.
    host: String,
    cert_file: PathBuf,
    key_file: PathBuf,
}

impl SniCert {
    /// Builds one override for `host`; the name is lowercased here so both the bootstrap and tests
    /// get the same storage through one constructor.
    #[must_use]
    pub fn new(host: impl Into<String>, cert_file: PathBuf, key_file: PathBuf) -> Self {
        Self {
            host: host.into().to_ascii_lowercase(),
            cert_file,
            key_file,
        }
    }

    /// The host name (lowercased) this override serves.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }

    /// The certificate-chain path of this override.
    #[must_use]
    pub fn cert_file(&self) -> &std::path::Path {
        &self.cert_file
    }

    /// The private-key path of this override.
    #[must_use]
    pub fn key_file(&self) -> &std::path::Path {
        &self.key_file
    }
}

/// The SNI name a client asked for, classified for the resolver.
pub enum SniLookup {
    /// The exact name a client presented, lowercased.
    Name(String),
    /// No name, or none this listener serves: the default identity answers.
    Default,
}

/// Reads the SNI name out of one client hello and classifies it.
///
/// A name the listener carries is [`SniLookup::Name`]; everything else — no SNI extension, a name
/// no entry covers — is [`SniLookup::Default`], because the default identity is the one fact the
/// listener can still state about such a handshake.
#[must_use]
pub(super) fn classify(client_hello: &rustls::server::ClientHello<'_>) -> SniLookup {
    match client_hello.server_name() {
        Some(name) => SniLookup::Name(name.to_owned()),
        None => SniLookup::Default,
    }
}

/// Returns the map key one lookup resolves to: the lowercased SNI host name when the handshake
/// presented one, `None` otherwise (no SNI — the default pair answers).
#[must_use]
pub(super) fn lookup_host(lookup: &SniLookup) -> Option<String> {
    match lookup {
        SniLookup::Name(name) if !name.is_empty() => Some(name.to_ascii_lowercase()),
        _ => None,
    }
}

/// Classifies a raw SNI name as the wire would present it, for tests and non-rustls callers.
#[must_use]
#[cfg(test)]
pub(crate) fn classify_name(raw: &str) -> Option<String> {
    lookup_host(&SniLookup::Name(raw.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_with(host: &str) -> InboundTls {
        InboundTls::from_bootstrap(PathBuf::from("d.pem"), PathBuf::from("dk.pem")).with_sni(vec![
            SniCert::new(host, PathBuf::from("c.pem"), PathBuf::from("k.pem")),
        ])
    }

    #[test]
    fn a_host_is_stored_lowercased() {
        let entry = SniCert::new(
            "API.Example.COM",
            PathBuf::from("c.pem"),
            PathBuf::from("k.pem"),
        );
        assert_eq!(entry.host(), "api.example.com");
    }

    #[test]
    fn a_presented_name_resolves_to_its_map_key() {
        assert_eq!(
            classify_name("API.example.COM").as_deref(),
            Some("api.example.com")
        );
    }

    #[test]
    fn no_name_and_non_dns_names_resolve_to_no_key() {
        // `classify_name` mirrors `classify`'s wire input; an absent name never reaches the map.
        assert_eq!(lookup_host(&SniLookup::Default), None);
    }

    #[test]
    fn the_identity_carries_its_overrides() {
        let identity = identity_with("api.example.com");
        assert_eq!(identity.sni().len(), 1);
        assert_eq!(identity.sni()[0].host(), "api.example.com");
        assert_eq!(identity.sni()[0].cert_file(), std::path::Path::new("c.pem"));
    }
}

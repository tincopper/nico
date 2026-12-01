//! Materializing the client certificate an upstream presents.
//!
//! A document never carries secret bytes: `upstreams[].tls.client_cert` names two files, the same
//! way `providers[].credential_ref` names a credential. Reading them is the only I/O a publication
//! performs for a non-LLM upstream, and it happens **once per upstream the document declares**,
//! while the generation is compiled — never per request. A request that read a file would make the
//! process's certificate rotation a latency spike, and a missing file a per-request failure instead
//! of a refused publication.
//!
//! The failure semantics are the publication's own: a file that cannot be read, a chain that does
//! not parse, or a key that does not match refuses the whole publication — the last known good
//! generation keeps serving — because publishing a route whose upstream identity is unusable would
//! make every one of its requests answer a handshake failure, which is the operator's mistake
//! reported as the caller's.
//!
//! No failure quotes a byte of the material: the only variable part of any message is a path, and
//! a path is what the operator wrote.

use std::{collections::HashMap, sync::Arc};

use nico_core::Document;
use nico_http::ClientCertMaterial;

/// The client identities one publication's upstreams present, by upstream name.
pub(crate) type UpstreamCerts = HashMap<Arc<str>, Arc<ClientCertMaterial>>;

/// Reads the client certificate of every upstream that declared one.
///
/// # Errors
/// Returns [`CertPublishError`] naming the upstream and the file at fault when any identity
/// cannot be materialized.
pub(crate) fn materialize(document: &Document) -> Result<UpstreamCerts, CertPublishError> {
    let mut certs = HashMap::new();
    for upstream in document.upstreams() {
        // `filter_map` states the shape instead of asserting it: only an upstream that declared an
        // identity is read, and the reference travels with the loop.
        let Some(reference) = upstream.client_cert() else {
            continue;
        };
        let material = ClientCertMaterial::from_files(reference.cert_file(), reference.key_file())
            .map_err(|error| CertPublishError {
                upstream: upstream.name().to_owned(),
                field: match error {
                    nico_http::CertMaterialError::CertRead { .. }
                    | nico_http::CertMaterialError::Empty => "tls.client_cert.cert_file",
                    nico_http::CertMaterialError::KeyRead { .. }
                    | nico_http::CertMaterialError::Mismatch { .. } => "tls.client_cert.key_file",
                    _ => "tls.client_cert",
                },
                source: error,
            })?;
        certs.insert(Arc::from(upstream.name()), Arc::new(material));
    }
    Ok(certs)
}

/// Why one upstream's client identity could not be materialized.
#[derive(Debug, thiserror::Error)]
#[error("`upstreams[{upstream}].{field}`: {source}")]
pub(crate) struct CertPublishError {
    /// The upstream whose identity failed, for the publication report to name.
    pub(crate) upstream: String,
    /// The field an operator has to fix: `cert_file` or `key_file` side.
    pub(crate) field: &'static str,
    /// The underlying failure, typed so the caller can classify without re-parsing text.
    #[source]
    pub(crate) source: nico_http::CertMaterialError,
}

impl CertPublishError {
    /// The failure's category for the status surface: the document named files this process
    /// cannot turn into an identity, which is the operator's mistake.
    pub(crate) fn category(&self) -> nico_core::ErrorCategory {
        nico_core::ErrorCategory::Client
    }
}

// Compiled-in proof that a refusal crosses the publication path that stores it.
const _: fn() = || {
    const fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<CertPublishError>();
    assert_send_sync_static::<UpstreamCerts>();
};

#[cfg(test)]
mod tests {
    use nico_core::{Document, ParseLimits};

    use super::*;

    /// The workspace's shared fixture pair: a client identity the test root signed.
    fn fixture(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/tls")
            .join(name)
    }

    /// Parses a document whose one upstream presents the fixture identity.
    fn document_with_client_cert(scheme: &str) -> Document {
        let text = format!(
            concat!(
                "apiVersion: gateway/v1\n",
                "request:\n  max_body_bytes: 1048576\n  timeout_ms: 30000\n",
                "providers: []\nplugins: []\n",
                "upstreams:\n",
                "  - name: api-backend\n",
                "    scheme: {scheme}\n",
                "    host: api.example.test\n",
                "    port: 443\n",
                "    tls:\n      client_cert:\n",
                "        cert_file: \"{cert}\"\n",
                "        key_file: \"{key}\"\n",
                "routes:\n  - id: api\n    path_prefix: /api/\n    upstream: api-backend\n",
            ),
            scheme = scheme,
            cert = fixture("client.pem").display(),
            key = fixture("client.key").display(),
        );
        Document::parse(text.as_bytes(), ParseLimits::new(1 << 20))
            .expect("the fixture document parses")
    }

    #[test]
    fn a_declared_identity_is_materialized_by_upstream_name() {
        let document = document_with_client_cert("https");

        let certs = materialize(&document).expect("the fixture identity is usable");

        assert!(certs.contains_key("api-backend"), "keyed by upstream name");
        let material = certs.get("api-backend").expect("present");
        assert!(
            !material.cert_chain_der().is_empty() && !material.key_der().is_empty(),
            "the material carries both halves as DER"
        );
    }

    #[test]
    fn an_upstream_without_a_declaration_materializes_nothing() {
        let text = concat!(
            "apiVersion: gateway/v1\n",
            "request:\n  max_body_bytes: 1048576\n  timeout_ms: 30000\n",
            "providers: []\nplugins: []\n",
            "upstreams:\n",
            "  - name: api-backend\n    scheme: https\n    host: api.example.test\n    port: 443\n",
            "routes:\n  - id: api\n    path_prefix: /api/\n    upstream: api-backend\n",
        );
        let document = Document::parse(text.as_bytes(), ParseLimits::new(1 << 20))
            .expect("the plain document parses");

        let certs = materialize(&document).expect("nothing to read");

        assert!(certs.is_empty(), "no declaration, no entry");
    }

    #[test]
    fn a_missing_certificate_file_names_the_upstream_and_field() {
        let text = format!(
            concat!(
                "apiVersion: gateway/v1\n",
                "request:\n  max_body_bytes: 1048576\n  timeout_ms: 30000\n",
                "providers: []\nplugins: []\n",
                "upstreams:\n",
                "  - name: api-backend\n",
                "    scheme: https\n    host: api.example.test\n    port: 443\n",
                "    tls:\n      client_cert:\n",
                "        cert_file: \"{cert}\"\n",
                "        key_file: \"{key}\"\n",
                "routes:\n  - id: api\n    path_prefix: /api/\n    upstream: api-backend\n",
            ),
            cert = fixture("client.pem").display(),
            key = "/nonexistent/client.key",
        );
        let document = Document::parse(text.as_bytes(), ParseLimits::new(1 << 20))
            .expect("the document parses");

        let error = materialize(&document).expect_err("the key file is absent");

        assert_eq!(error.upstream, "api-backend");
        assert_eq!(error.field, "tls.client_cert.key_file");
        assert_eq!(error.category(), nico_core::ErrorCategory::Client);
    }
}

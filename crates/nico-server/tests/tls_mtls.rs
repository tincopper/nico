//! Mutual TLS: a listener that requires a client certificate, and the identity that certificate
//! becomes inside the pipeline.
//!
//! The listener's `tls.client_ca_file` is the fixture root; the client presents the fixture
//! `client` leaf signed by that same root. Three facts are asserted, one per scenario shape:
//!
//! 1. a client *with* a verified certificate reaches the ordinary HTTP pipeline, and its request
//!    log names `authn=mtls` with the certificate's fingerprint — the connection's own identity,
//!    recorded without any certificate byte or DN text;
//! 2. a client *without* one is refused at the handshake: no HTTP status exists for such a
//!    connection, and the upstream never sees it;
//! 3. a client whose certificate chains to a different root is refused the same way.
//!
//! The refusal being a handshake refusal — not a `4xx`/`5xx` — is part of the contract: rustls
//! rejects the connection before any request is parsed, so no error code the gateway owns can
//! describe it.
#![expect(
    clippy::expect_used,
    reason = "a fixture that cannot build its TLS exchange has nothing useful to return"
)]

mod support;

use std::time::Duration;

use support::{
    http::{
        RunningServer, free_port, log,
        resources::{Resources, Route},
        source::TestSource,
        tls_bootstrap::{write_bootstrap_tls_mtls, write_bootstrap_tls_mtls_with_crl},
        upstream::{MockUpstream, Reply},
    },
    inbound_tls::TlsClient,
    tls::fixture,
};

/// How long a fixture may take to reach a state it was told to reach.
const BUDGET: Duration = Duration::from_secs(20);

/// A path no fixture route matches, so the answer states only whether a generation is in service.
const UNROUTED: &str = "/probe";

/// The client fixture's certificate fingerprint: the SHA-256 of the leaf's DER, lowercase hex.
///
/// Computed from the fixture bytes rather than spelled out, so regenerating the fixture with the
/// same subject cannot silently invalidate this assertion.
fn client_fingerprint() -> String {
    use sha2::{Digest as _, Sha256};
    use tokio_rustls::rustls::pki_types::pem::PemObject;
    let pem = std::fs::read(fixture("client.pem")).expect("the fixture certificate reads");
    let der = tokio_rustls::rustls::pki_types::CertificateDer::pem_slice_iter(&pem)
        .next()
        .expect("the fixture certificate holds one PEM section")
        .expect("the fixture certificate parses");
    let digest: [u8; 32] = Sha256::digest(der.as_ref()).into();
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[tokio::test(flavor = "current_thread")]
async fn a_verified_client_certificate_reaches_the_pipeline_as_an_mtls_identity() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_mtls(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &fixture("test-root.pem"),
    );

    let upstream = MockUpstream::start(support::http::upstream::Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let document = Resources::new()
        .upstream("api", upstream.address())
        .route(Route::new("api", "/api/", "api"))
        .render();
    let source = TestSource::with_document(&document);
    let captured = log::capture();
    let server = RunningServer::start(directory.path(), source).await;

    let mut client = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client.pem"), &fixture("client.key"))),
    )
    .await
    .expect("a certificate the client CA signed completes the handshake");
    let response = client
        .get_with_header("/api/items", "api.test", Some(("x-request-id", "e2e-mtls")))
        .await
        .expect("the verified connection carries a request");
    assert!(
        response.starts_with(b"HTTP/1.1 200"),
        "the route answered over the mutual-TLS connection: {:?}",
        String::from_utf8_lossy(&response[..response.len().min(200)])
    );

    // The identity the certificate became: the request log names `mtls` as the authenticating
    // source and the fingerprint as the subject — never the DN, never a certificate byte.
    let line = log::wait_for_request_log(&captured, "e2e-mtls", BUDGET).await;
    assert!(
        line.contains("authn=mtls"),
        "the request log must attribute the identity to the client certificate: {line}"
    );
    let fingerprint = client_fingerprint();
    assert!(
        line.contains(&fingerprint),
        "the request log's subject is the certificate fingerprint {fingerprint}: {line}"
    );
    assert!(
        !line.contains("test-client"),
        "the subject CN is not a log field: {line}"
    );

    let _code = server.cancel_and_join().await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_client_without_a_certificate_is_refused_at_the_handshake() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_mtls(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &fixture("test-root.pem"),
    );

    let upstream = MockUpstream::start(support::http::upstream::Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let document = Resources::new()
        .upstream("api", upstream.address())
        .route(Route::new("api", "/api/", "api"))
        .render();
    let source = TestSource::with_document(&document);
    let server = RunningServer::start(directory.path(), source).await;

    let refused = TlsClient::connect(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
    )
    .await;
    // The refusal surfaces wherever the client learns of it: the server's `certificate required`
    // alert can land during the handshake or on the first read, so the exchange as a whole is the
    // fact being asserted — a client without a certificate never completes one request.
    let exchange = match refused {
        Err(_) => None,
        Ok(mut client) => Some(client.get(UNROUTED, "localhost").await),
    };
    assert!(
        !matches!(exchange, Some(Ok(_))),
        "a mutual-TLS listener must not serve a client without a certificate"
    );

    tokio::time::sleep(BUDGET / 10).await;
    assert_eq!(
        upstream.observation().requests.len(),
        0,
        "a refused handshake cannot reach the origin: {}",
        upstream.observation().summary()
    );

    let _code = server.cancel_and_join().await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_client_certificate_from_another_root_is_refused_at_the_handshake() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_mtls(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &fixture("other-root.pem"),
    );

    let upstream = MockUpstream::start(support::http::upstream::Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let document = Resources::new()
        .upstream("api", upstream.address())
        .route(Route::new("api", "/api/", "api"))
        .render();
    let source = TestSource::with_document(&document);
    let server = RunningServer::start(directory.path(), source).await;

    // The client presents a certificate the listener's CA (`other-root` here) did not sign. The
    // refusal surfaces wherever the client learns of it — handshake or first read — so the
    // exchange as a whole is the fact being asserted.
    let refused = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("other-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client.pem"), &fixture("client.key"))),
    )
    .await;
    let exchange = match refused {
        Err(_) => None,
        Ok(mut client) => Some(client.get(UNROUTED, "localhost").await),
    };
    assert!(
        !matches!(exchange, Some(Ok(_))),
        "a certificate outside the configured trust root must not verify"
    );

    tokio::time::sleep(BUDGET / 10).await;
    assert_eq!(
        upstream.observation().requests.len(),
        0,
        "an unverified client cannot reach the origin: {}",
        upstream.observation().summary()
    );

    let _code = server.cancel_and_join().await;
}

/// A listener that checks revocations: the CRL names the `client` fixture's certificate, so that
/// identity — which completed the handshake before revocation checking existed — is now refused,
/// while a certificate the CRL does not name completes it.
#[tokio::test(flavor = "current_thread")]
async fn a_revoked_client_certificate_is_refused_at_the_handshake() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_mtls_with_crl(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &fixture("test-root.pem"),
        Some(&fixture("test-root.crl.pem")),
    );

    let upstream = MockUpstream::start(Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let document = Resources::new()
        .upstream("api", upstream.address())
        .route(Route::new("api", "/api/", "api"))
        .render();
    let source = TestSource::with_document(&document);
    let server = RunningServer::start(directory.path(), source).await;

    // The revoked identity: the handshake refuses it — the caller sees an unreachable peer, the
    // same shape a chain failure produces, because the refusal is a TLS one.
    let refused = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client.pem"), &fixture("client.key"))),
    )
    .await;
    let exchange = match refused {
        Err(_) => None,
        Ok(mut client) => Some(client.get(UNROUTED, "localhost").await),
    };
    assert!(
        !matches!(exchange, Some(Ok(_))),
        "a revoked client certificate must not complete an exchange"
    );

    // A certificate the CRL does not name completes the same handshake: the check refuses the
    // listed identity, not the mechanism.
    let mut admitted = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client-valid.pem"), &fixture("client-valid.key"))),
    )
    .await
    .expect("a certificate the CRL does not revoke completes the handshake");
    let response = admitted
        .get_with_header(
            "/api/items",
            "localhost",
            Some(("x-request-id", "mtls-crl-ok")),
        )
        .await
        .expect("the admitted connection carries a request");
    assert!(
        response.starts_with(b"HTTP/1.1 200"),
        "the route answers over the revocation-checked connection: {:?}",
        String::from_utf8_lossy(&response[..response.len().min(200)])
    );

    let _code = server.cancel_and_join().await;
}

/// Admission over the identity the handshake established: the route runs the `mtls` plugin with an
/// allowlist naming the `client-valid` fixture, so a caller who proved that certificate is served,
/// and a caller whose (valid-chain) certificate is not on the list is declined with `403`.
#[tokio::test(flavor = "current_thread")]
async fn the_mtls_plugin_admits_only_the_listed_fingerprint() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_mtls(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &fixture("test-root.pem"),
    );

    let upstream = MockUpstream::start(Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let valid_fingerprint = std::fs::read(fixture("client-valid.pem"))
        .map(|pem| {
            use sha2::{Digest as _, Sha256};
            use tokio_rustls::rustls::pki_types::pem::PemObject;
            let der = tokio_rustls::rustls::pki_types::CertificateDer::pem_slice_iter(&pem)
                .next()
                .expect("the certificate holds one section")
                .expect("the certificate parses");
            let digest: [u8; 32] = Sha256::digest(der.as_ref()).into();
            digest
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        })
        .expect("the fixture certificate reads");
    let document = Resources::new()
        .plugin(support::http::resources::Plugin::mtls(
            "cert-admission",
            &[&valid_fingerprint],
        ))
        .upstream("api", upstream.address())
        .route(Route::new("api", "/api/", "api").plugins(&["cert-admission"]))
        .render();
    let source = TestSource::with_document(&document);
    let server = RunningServer::start(directory.path(), source).await;

    // Admitted: the caller proved the certificate the allowlist names.
    let mut admitted = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client-valid.pem"), &fixture("client-valid.key"))),
    )
    .await
    .expect("the listed certificate completes the handshake");
    let response = admitted
        .get("/api/items", "localhost")
        .await
        .expect("the admitted connection carries a request");
    assert!(
        response.starts_with(b"HTTP/1.1 200"),
        "the route answers over the admitted connection: {:?}",
        String::from_utf8_lossy(&response[..response.len().min(200)])
    );

    // Declined: this caller's chain verifies, but its fingerprint is not on the list — an
    // authorization decision, answered `403` rather than a handshake refusal.
    let mut declined = TlsClient::connect_with_client_cert(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
        Some((&fixture("client.pem"), &fixture("client.key"))),
    )
    .await
    .expect("the unlisted (but chain-valid) certificate completes the handshake");
    let response = declined
        .get("/api/items", "localhost")
        .await
        .expect("the declined connection carries a request");
    assert!(
        response.starts_with(b"HTTP/1.1 403"),
        "an unlisted caller is declined, got: {:?}",
        String::from_utf8_lossy(&response[..response.len().min(200)])
    );

    let _code = server.cancel_and_join().await;
}

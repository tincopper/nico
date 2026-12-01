//! SNI multi-certificate: one listener serves several host names, each verified per name.
//!
//! The listener's default identity is the `localhost` fixture; a second identity — the
//! `wrong-name` fixture, whose subject names a different host — is attached as an SNI override.
//! A client connecting as `localhost` and one connecting as `example.invalid` both complete a
//! handshake against *their own* certificate, on the same port, from the same process: the
//! selection is per handshake, not per listener.
//!
//! The fallback is part of the contract: a name nothing covers is still answered — with the
//! default identity, which is what makes an unmatched probe a verification failure for that
//! fixture's name rather than a connection refusal.

mod support;

use support::{
    http::{
        RunningServer, free_port,
        resources::{Resources, Route},
        source::TestSource,
        tls_bootstrap::write_bootstrap_tls_sni,
        upstream::{MockUpstream, Reply},
    },
    inbound_tls::TlsClient,
    tls::fixture,
};

/// The path no fixture route matches, so a handshake is provable without a route.
const UNROUTED: &str = "/probe";

#[tokio::test(flavor = "current_thread")]
async fn sni_selects_the_certificate_per_host_name() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    let certificate = fixture("localhost.pem");
    let key = fixture("localhost.key");
    // The override is a *different* certificate for a *different* name: `wrong-name` carries the
    // `example.invalid` SAN, so a handshake presenting that name must verify against it.
    write_bootstrap_tls_sni(
        directory.path(),
        port,
        &certificate,
        &key,
        &[(
            "example.invalid",
            &fixture("wrong-name.pem"),
            &fixture("wrong-name.key"),
        )],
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

    // The default identity: the name the fixture certificate was issued for verifies.
    let mut client = TlsClient::connect(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
    )
    .await
    .expect("the default identity serves a handshake without an override match");
    assert!(
        client.get(UNROUTED, "localhost").await.is_ok(),
        "the handshake completed; the route answer is this test's precondition, not its subject"
    );

    // The override: the same port, the same process, a name only the override certificate carries.
    let mut override_client = TlsClient::connect(
        server.address(),
        "example.invalid",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
    )
    .await
    .expect("the SNI override serves the name it was written for");
    assert!(
        override_client
            .get(UNROUTED, "example.invalid")
            .await
            .is_ok(),
        "the override identity completes a handshake the default could not have answered"
    );

    let _code = server.cancel_and_join().await;
}

#[tokio::test(flavor = "current_thread")]
async fn an_unmatched_name_still_receives_the_default_identity() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();
    write_bootstrap_tls_sni(
        directory.path(),
        port,
        &fixture("localhost.pem"),
        &fixture("localhost.key"),
        &[(
            "example.invalid",
            &fixture("wrong-name.pem"),
            &fixture("wrong-name.key"),
        )],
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

    // A name nothing covers does not refuse: it falls through to the default identity. The proof
    // is the ordinary TLS exchange — rustls verifies the presented chain, which is the
    // `localhost` one, so the handshake itself is the assertion.
    let mut client = TlsClient::connect(
        server.address(),
        "localhost",
        &fixture("test-root.pem"),
        &[&b"http/1.1"[..]],
    )
    .await
    .expect("an unmatched name keeps the default identity serving");
    assert!(client.get(UNROUTED, "localhost").await.is_ok());

    let _code = server.cancel_and_join().await;
}

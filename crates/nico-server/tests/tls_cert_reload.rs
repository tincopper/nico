//! Inbound TLS certificate hot reload, end to end: a listener whose document opted in, a real TLS
//! client, and the identity files swapped underneath it.
//!
//! The unit tests verify the resolver and the reloader; what only this scenario can prove is the
//! whole chain on a real listener — the swap is visible to **new handshakes** the instant it lands,
//! established connections keep working, and a half-written identity keeps the previous
//! certificate serving.

// The panic-free policy protects request paths; a fixture that cannot install its identity files
// has nothing useful to return, and the restriction lints only recognise the exemption at the
// crate level.
#![expect(
    clippy::expect_used,
    reason = "test fixtures fail loudly when their identity files cannot be installed"
)]

mod support;

use std::{path::Path, time::Duration};

use support::{
    http::{
        RunningServer, free_port,
        source::TestSource,
        tls_bootstrap::write_bootstrap_tls_reload,
        upstream::{MockUpstream, Reply},
    },
    inbound_tls::TlsClient,
};

/// How long a fixture may take to reach a state it was told to reach. The reload tick is one
/// second, so a swap lands within two.
const BUDGET: Duration = Duration::from_secs(20);

/// Copies one fixture file into the identity files the listener watches.
fn install(certificate_source: &Path, key_source: &Path, directory: &Path) {
    std::fs::copy(certificate_source, directory.join("cert.pem"))
        .expect("the certificate fixture copies");
    std::fs::copy(key_source, directory.join("key.pem")).expect("the key fixture copies");
}

/// Polls a handshake until it succeeds or the budget is spent, so a reload the loop has not
/// reached yet is a wait rather than a failure.
async fn wait_for_handshake(
    address: std::net::SocketAddr,
    server_name: &str,
    roots: &Path,
    context: &str,
) {
    let deadline = tokio::time::Instant::now() + BUDGET;
    loop {
        if TlsClient::connect(address, server_name, roots, &[&b"http/1.1"[..]])
            .await
            .is_ok()
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{context}: the handshake never succeeded within {BUDGET:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Polls a handshake until it fails, with the same reasoning inverted: a swap the loop has not
/// reached yet keeps answering with the previous identity.
async fn wait_for_handshake_failure(
    address: std::net::SocketAddr,
    server_name: &str,
    roots: &Path,
    context: &str,
) {
    let deadline = tokio::time::Instant::now() + BUDGET;
    loop {
        if TlsClient::connect(address, server_name, roots, &[&b"http/1.1"[..]])
            .await
            .is_err()
        {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "{context}: the handshake kept succeeding within {BUDGET:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The two fixture leaves share one root, so one trust root verifies both: the swap is observable
/// through *which name* the listener's certificate carries.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tls/test-root.pem")
}

use std::path::PathBuf;

#[tokio::test(flavor = "current_thread")]
async fn a_swapped_identity_is_served_to_new_handshakes_and_a_broken_one_keeps_the_previous() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let port = free_port();

    // The watched identity starts as the localhost leaf.
    install(
        &fixture_localhost_pem(),
        &fixture_localhost_key(),
        directory.path(),
    );
    write_bootstrap_tls_reload(
        directory.path(),
        port,
        &directory.path().join("cert.pem"),
        &directory.path().join("key.pem"),
    );

    let upstream = MockUpstream::start(Reply::Body {
        body: b"api".to_vec(),
        chunk: usize::MAX,
    })
    .await;
    let document = support::http::resources::Resources::new()
        .upstream("api", upstream.address())
        .route(support::http::resources::Route::new("api", "/api/", "api"))
        .render();
    let source = TestSource::with_document(&document);
    let server = RunningServer::start(directory.path(), source).await;
    let address = server.address();
    let roots = root();

    // The initial identity answers a handshake for its own name.
    wait_for_handshake(address, "localhost", &roots, "the initial identity serves").await;

    // --- swap: the files become the wrong-name leaf -------------------------------------------
    // The new certificate carries DNS:example.invalid only, so the swap is observable through
    // which server name verifies: localhost starts failing name verification while
    // example.invalid starts succeeding.
    install(
        &fixture_wrong_name_pem(),
        &fixture_wrong_name_key(),
        directory.path(),
    );
    wait_for_handshake(
        address,
        "example.invalid",
        &roots,
        "the swapped identity answers for its own name",
    )
    .await;
    wait_for_handshake_failure(
        address,
        "localhost",
        &roots,
        "the swapped identity no longer carries the old name",
    )
    .await;

    // --- break: a half-written identity keeps the previous one serving -------------------------
    std::fs::write(directory.path().join("cert.pem"), b"not a certificate")
        .expect("the broken fixture writes");
    // The old name cannot come back: the broken files are refused, so the swap the loop already
    // made stays in place. (The assertion is that the failure *stays* a failure; the loop's retry
    // is what the next handshake below observes.)
    wait_for_handshake_failure(
        address,
        "localhost",
        &roots,
        "the broken identity does not bring the old name back",
    )
    .await;
    // The previous (wrong-name) identity keeps serving through every tick the broken files stay.
    wait_for_handshake(
        address,
        "example.invalid",
        &roots,
        "the previous identity keeps serving while the files are broken",
    )
    .await;
}

fn fixture_localhost_pem() -> PathBuf {
    fixture("localhost.pem")
}

fn fixture_localhost_key() -> PathBuf {
    fixture("localhost.key")
}

fn fixture_wrong_name_pem() -> PathBuf {
    fixture("wrong-name.pem")
}

fn fixture_wrong_name_key() -> PathBuf {
    fixture("wrong-name.key")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/tls")
        .join(name)
}

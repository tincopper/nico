//! `tls.client_ca_file`: the trust root that turns a listener into mutual TLS.
//!
//! The fixtures and helpers are the parent module's; every test here asserts one resolution fact
//! about the client CA — what reaches the identity, absence keeping one-sided TLS, and the
//! rejections (unreadable file, non-certificate bytes, empty bundle).

use std::path::Path;

use nico_http::Listener;

use super::{BootstrapError, http_tls::*};

/// Renders one `client_ca_file` line for a `tls` block.
fn client_ca(ca: &Path) -> String {
    format!("        client_ca_file: {}\n", ca.display())
}

#[test]
fn a_client_ca_file_reaches_the_identity() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}",
            fixture_identity(),
            client_ca(&fixture("test-root.pem"))
        ),
    );

    let bootstrap = launched(&entries).expect("the fixture root is a valid client CA");

    let Listener::Tls { tls, .. } = &bootstrap.http().listeners()[0] else {
        panic!("the entry is a TLS listener");
    };
    assert_eq!(
        tls.client_ca_file(),
        Some(fixture("test-root.pem").as_path())
    );
}

#[test]
fn client_ca_absent_means_one_sided_tls() {
    let entries = listener("127.0.0.1:8443", &fixture_identity());

    let bootstrap = launched(&entries).expect("the plain identity is valid");

    let Listener::Tls { tls, .. } = &bootstrap.http().listeners()[0] else {
        panic!("the entry is a TLS listener");
    };
    assert!(
        tls.client_ca_file().is_none(),
        "an omitted client_ca_file keeps the standing one-sided handshake"
    );
}

#[test]
fn an_unreadable_client_ca_is_reported_by_field() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}",
            fixture_identity(),
            client_ca(&directory.path().join("absent-ca.pem"))
        ),
    );

    let error = launched(&entries).expect_err("the trust root does not exist");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_ca_file"
        ),
        "expected http.listeners[0].tls.client_ca_file, got {error:?}"
    );
    assert!(
        error.to_string().contains("could not be read"),
        "the reason says what failed: {error}"
    );
}

#[test]
fn a_client_ca_that_is_not_a_certificate_is_rejected() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let garbage = directory.path().join("bad-ca.pem");
    std::fs::write(&garbage, b"not a certificate").expect("fixture write succeeds");
    let entries = listener(
        "127.0.0.1:8443",
        &format!("{}{}", fixture_identity(), client_ca(&garbage)),
    );

    let error = launched(&entries).expect_err("garbage is not a trust root");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_ca_file"
        ),
        "expected http.listeners[0].tls.client_ca_file, got {error:?}"
    );
}

#[test]
fn an_empty_client_ca_file_is_rejected() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let empty = directory.path().join("empty-ca.pem");
    std::fs::write(&empty, b"").expect("fixture write succeeds");
    let entries = listener(
        "127.0.0.1:8443",
        &format!("{}{}", fixture_identity(), client_ca(&empty)),
    );

    let error = launched(&entries).expect_err("an empty bundle trust nothing");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_ca_file"
        ),
        "expected http.listeners[0].tls.client_ca_file, got {error:?}"
    );
    assert!(
        error.to_string().contains("contains no certificate"),
        "the reason states the bundle held nothing: {error}"
    );
}

/// Renders one `client_crl_file` line for a `tls` block.
fn client_crl(crl: &Path) -> String {
    format!("        client_crl_file: {}\n", crl.display())
}

/// The fixture CA plus the fixture CRL, the pair every revocation scenario configures.
fn mtls_with_crl(crl: &Path) -> String {
    format!(
        "{}{}{}",
        fixture_identity(),
        client_ca(&fixture("test-root.pem")),
        client_crl(crl)
    )
}

#[test]
fn a_client_crl_file_reaches_the_identity() {
    let entries = listener(
        "127.0.0.1:8443",
        &mtls_with_crl(fixture("test-root.crl.pem").as_path()),
    );

    let bootstrap = launched(&entries).expect("the fixture CRL is a valid list");

    let Listener::Tls { tls, .. } = &bootstrap.http().listeners()[0] else {
        panic!("the entry is a TLS listener");
    };
    assert_eq!(
        tls.client_crl_file(),
        Some(fixture("test-root.crl.pem").as_path())
    );
}

#[test]
fn a_client_crl_without_a_client_ca_is_rejected() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}",
            fixture_identity(),
            client_crl(fixture("test-root.crl.pem").as_path())
        ),
    );

    let error =
        launched(&entries).expect_err("a revocation list checks certificates no CA has issued");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_crl_file"
        ),
        "expected http.listeners[0].tls.client_crl_file, got {error:?}"
    );
    assert!(
        error.to_string().contains("requires `client_ca_file`"),
        "the reason names the missing CA: {error}"
    );
}

#[test]
fn an_unreadable_client_crl_is_reported_by_field() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}{}",
            fixture_identity(),
            client_ca(&fixture("test-root.pem")),
            client_crl(&directory.path().join("absent.crl.pem"))
        ),
    );

    let error = launched(&entries).expect_err("the revocation list does not exist");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_crl_file"
        ),
        "expected http.listeners[0].tls.client_crl_file, got {error:?}"
    );
}

#[test]
fn a_client_crl_that_is_not_a_crl_is_rejected() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let garbage = directory.path().join("bad.crl.pem");
    std::fs::write(&garbage, b"not a crl").expect("fixture write succeeds");
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}{}",
            fixture_identity(),
            client_ca(&fixture("test-root.pem")),
            client_crl(&garbage)
        ),
    );

    let error = launched(&entries).expect_err("garbage is not a revocation list");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. }
                if field == "http.listeners[0].tls.client_crl_file"
        ),
        "expected http.listeners[0].tls.client_crl_file, got {error:?}"
    );
}

#[test]
fn an_empty_client_crl_file_is_rejected() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let empty = directory.path().join("empty.crl.pem");
    std::fs::write(&empty, b"").expect("fixture write succeeds");
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}{}{}",
            fixture_identity(),
            client_ca(&fixture("test-root.pem")),
            client_crl(&empty)
        ),
    );

    let error = launched(&entries).expect_err("an empty file checks nothing");

    assert!(
        error.to_string().contains("contains no revocation list"),
        "the reason states the file held nothing: {error}"
    );
}

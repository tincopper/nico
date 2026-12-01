//! `tls.sni` entries: the per-host certificate overrides a listener serves via SNI.
//!
//! The fixtures and helpers are the parent module's; every test here asserts one resolution fact
//! about the `sni` list — what reaches the identity, name normalisation, and the rejections
//! (duplicate host, empty host, unreadable file, mismatched key).

use std::path::Path;

use nico_http::Listener;

use super::{BootstrapError, http_tls::*};

/// Renders one `sni` entry for `host`.
fn sni_entry(host: &str, cert: &Path, key: &Path) -> String {
    format!(
        "        - host: {host}\n          cert_file: {}\n          key_file: {}\n",
        cert.display(),
        key.display()
    )
}

#[test]
fn sni_entries_reach_the_identity() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}",
            fixture_identity(),
            sni_entry(
                "api.example.com",
                &fixture("localhost.pem"),
                &fixture("localhost.key")
            )
        ),
    );

    let bootstrap = launched(&entries).expect("a valid override set");

    let Listener::Tls { tls, .. } = &bootstrap.http().listeners()[0] else {
        panic!("the entry is a TLS listener");
    };
    assert_eq!(tls.sni().len(), 1);
    assert_eq!(tls.sni()[0].host(), "api.example.com");
    assert_eq!(tls.sni()[0].cert_file(), fixture("localhost.pem"));
}

#[test]
fn a_sni_host_is_normalised_to_lowercase() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}",
            fixture_identity(),
            sni_entry(
                "API.Example.COM",
                &fixture("localhost.pem"),
                &fixture("localhost.key")
            )
        ),
    );

    let bootstrap = launched(&entries).expect("case is not a distinction");

    let Listener::Tls { tls, .. } = &bootstrap.http().listeners()[0] else {
        panic!("the entry is a TLS listener");
    };
    assert_eq!(tls.sni()[0].host(), "api.example.com");
}

#[test]
fn a_duplicated_sni_host_is_rejected() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}{}",
            fixture_identity(),
            sni_entry(
                "api.example.com",
                &fixture("localhost.pem"),
                &fixture("localhost.key")
            ),
            sni_entry(
                "api.example.com",
                &fixture("wrong-name.pem"),
                &fixture("wrong-name.key")
            )
        ),
    );

    let error =
        launched(&entries).expect_err("two certificates for one name cannot both be the answer");

    match error {
        BootstrapError::InvalidField { field, reason } => {
            assert_eq!(field, "http.listeners[0].tls.sni");
            assert!(
                reason.contains("api.example.com"),
                "the reason names the duplicate host: {reason}"
            );
        }
        other => panic!("expected InvalidField, got {other:?}"),
    }
}

#[test]
fn an_empty_sni_host_is_rejected() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}",
            fixture_identity(),
            sni_entry("", &fixture("localhost.pem"), &fixture("localhost.key"))
        ),
    );

    let error = launched(&entries).expect_err("an override without a host names nothing");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. } if field == "http.listeners[0].tls.sni.host"
        ),
        "expected http.listeners[0].tls.sni.host, got {error:?}"
    );
}

#[test]
fn a_bad_sni_certificate_is_reported_by_field() {
    let directory = tempfile::TempDir::new().expect("temporary directory");
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}",
            fixture_identity(),
            sni_entry(
                "api.example.com",
                &directory.path().join("absent.pem"),
                &fixture("localhost.key")
            )
        ),
    );

    let error = launched(&entries).expect_err("the override's certificate does not exist");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. } if field == "http.listeners[0].tls.sni.cert_file"
        ),
        "expected http.listeners[0].tls.sni.cert_file, got {error:?}"
    );
}

#[test]
fn a_key_that_does_not_match_a_sni_certificate_is_rejected() {
    let entries = listener(
        "127.0.0.1:8443",
        &format!(
            "{}        sni:\n{}",
            fixture_identity(),
            sni_entry(
                "api.example.com",
                &fixture("localhost.pem"),
                &fixture("other-root.key")
            )
        ),
    );

    let error = launched(&entries).expect_err("two identities cannot be paired");

    assert!(
        matches!(
            &error,
            BootstrapError::InvalidField { field, .. } if field == "http.listeners[0].tls.sni"
        ),
        "expected http.listeners[0].tls.sni, got {error:?}"
    );
}

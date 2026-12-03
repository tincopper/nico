//! The `mtls` kind's decisions: who is admitted, who is refused with which fact.

use std::{collections::HashSet, sync::Arc};

use nico_http::{Outcome, Plugin, PluginContext, PluginError};

use super::MtlsPlugin;
use crate::{
    rejection::{auth, forbidden},
    test_support::TestContext,
};

/// The fingerprint fixture shapes use: 64 lowercase hex characters.
const FINGERPRINT: &str = "a0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// Builds one plugin admitting only `FINGERPRINT`.
fn plugin() -> MtlsPlugin {
    let mut fingerprints = HashSet::new();
    fingerprints.insert(FINGERPRINT.to_owned());
    let rejections = auth("mtls-entry", None).expect("the refusals compile");
    let declined = forbidden("mtls-entry", None).expect("the refusal compiles");
    MtlsPlugin::new(Arc::from("mtls-entry"), fingerprints, rejections, declined)
}

/// Stages the connection layer's identity on a context.
fn mtls_ctx(fingerprint: &str) -> TestContext {
    let mut ctx = TestContext::new("mtls-entry");
    ctx.set_identity(fingerprint)
        .expect("the identity is accepted");
    ctx.set_authn_source_for_test(Some("mtls"));
    ctx
}

#[tokio::test]
async fn a_listed_fingerprint_is_admitted() {
    let mut ctx = mtls_ctx(FINGERPRINT);
    let outcome = plugin().on_request(&mut ctx).await.expect("admitted");
    assert!(matches!(outcome, Outcome::Continue));
}

#[tokio::test]
async fn an_unlisted_fingerprint_is_declined_forbidden() {
    let mut ctx = mtls_ctx("b0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef");
    let error = plugin()
        .on_request(&mut ctx)
        .await
        .expect_err("the deployment declined this caller");
    assert!(
        matches!(error, PluginError::Refused { .. }),
        "the refusal is a typed one, got {error:?}"
    );
}

#[tokio::test]
async fn a_request_without_an_identity_is_refused_missing() {
    let mut ctx = TestContext::new("mtls-entry");
    let error = plugin()
        .on_request(&mut ctx)
        .await
        .expect_err("no identity means no certificate");
    assert!(matches!(error, PluginError::Refused { .. }));
}

#[tokio::test]
async fn an_identity_from_another_source_is_refused_missing() {
    // A header plugin's subject proves nothing about a handshake: this entry only answers for
    // the connection layer's own fact, whatever shape the token's subject carries.
    let mut ctx = TestContext::new("mtls-entry");
    ctx.set_identity(FINGERPRINT)
        .expect("the identity is accepted");
    ctx.set_authn_source_for_test(Some("public-jwt"));
    let error = plugin()
        .on_request(&mut ctx)
        .await
        .expect_err("a token's subject is not a handshake");
    assert!(matches!(error, PluginError::Refused { .. }));
}

#[test]
fn an_uppercase_fingerprint_is_refused_at_compile() {
    let error = super::plugin::check_fingerprint("mtls-entry", &FINGERPRINT.to_ascii_uppercase())
        .expect_err("an uppercase entry could never match");
    assert!(
        error.to_string().contains("lowercase hex"),
        "the reason names the shape: {error}"
    );
}

#[test]
fn a_wrong_length_fingerprint_is_refused_at_compile() {
    let error = super::plugin::check_fingerprint("mtls-entry", "abcd")
        .expect_err("a short entry could never name a certificate");
    assert!(error.to_string().contains("64 characters"), "{error}");
}

#[test]
fn an_empty_allowlist_is_refused_at_compile() {
    let error = super::plugin::compile_fingerprints("mtls-entry", &[])
        .expect_err("an empty allowlist admits nobody");
    assert!(
        error.to_string().contains("at least one certificate"),
        "{error}"
    );
}

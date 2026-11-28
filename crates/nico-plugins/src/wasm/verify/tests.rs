//! The supply-chain verification: digest pinning, HMAC signing, the fixed field names, and the
//! order the two checks run in.

// The panic-free policy protects request paths; a test that cannot write its fixture environment
// has nothing useful to return, and the restriction lint only recognises the exemption at the
// crate level.
#![expect(
    unsafe_code,
    reason = "the fixtures write their own test-only env keys"
)]

use std::sync::Arc;

/// Serializes every test that touches the process-global signing key variable.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use super::supply_chain;
use crate::{PluginBuildError, PluginSpec};

/// Signs `artifact` with `key`, returning the lowercase hex spelling.
fn sign(key: &[u8], artifact: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("the key is an HMAC key");
    mac.update(artifact);
    hex(&mac.finalize().into_bytes())
}

/// The lowercase hex spelling of `bytes`.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A spec whose config carries the fields the test states, parsed through the real document
/// surface: the same path a publication takes, so a schema drift fails here too.
fn spec_with(config: &str) -> PluginSpec {
    let document = format!(
        "apiVersion: gateway/v1\nrequest:\n  timeout_ms: 30000\n  max_body_bytes: 1024\nproviders: []\nupstreams: []\nroutes: []\nplugins:\n  - name: filter\n    kind: wasm\n    config: {config}\n"
    );
    let document =
        nico_core::Document::parse(document.as_bytes(), nico_core::ParseLimits::new(4096))
            .expect("the fixture document parses");
    document.plugins().first().expect("one plugin").clone()
}

/// The artifact every test verifies: any byte sequence works, because the digest and the signature
/// are both computed over exactly what the document pinned.
fn artifact() -> Vec<u8> {
    vec![0x00, 0x61, 0x73, 0x6d, 0xde, 0xad]
}

/// Extracts the `(field, reason)` pair a verification refusal carries.
fn refused(error: &PluginBuildError) -> (String, String) {
    let message = error.to_string();
    // The message reads "plugin `<name>`: <reason>". The reason either carries the field as its
    // leading backquoted token ("`<field>`: <detail>") or is the field's own sentence (the config
    // read refuses before wrapping, so its field is the leading token without a colon).
    let rest = match message
        .strip_prefix("plugin `")
        .and_then(|rest| rest.split_once("`: "))
    {
        Some((_plugin, rest)) => rest,
        None => message.as_str(),
    };
    match rest.strip_prefix('`') {
        Some(after) => {
            let (field, reason) = after
                .split_once('`')
                .expect("the field's opening backtick has a closing one");
            let reason = reason
                .strip_prefix(": ")
                .unwrap_or(reason)
                .trim_start()
                .to_owned();
            (field.to_owned(), reason)
        }
        None => (String::new(), rest.to_owned()),
    }
}

fn assert_refused(error: PluginBuildError, field: &str, contains: &str) {
    let (refused_field, reason) = refused(&error);
    assert_eq!(refused_field, field, "the refusal names {field}: {reason}");
    assert!(
        reason.contains(contains),
        "`{reason}` should mention {contains:?}"
    );
}

/// Sets an environment variable for one test, restoring nothing: each test owns its variable name.
///
/// # Safety
/// Test-only: every write in this module names a variable no other test reads, and the tests run
/// one at a time on the harness's thread.
#[allow(unsafe_code)]
unsafe fn set_key(value: &str) {
    // SAFETY: documented on this function.
    unsafe {
        std::env::set_var("NICO_WASM_SIGNING_KEY_TEST", value);
    }
}

/// Removes the variable [`set_key`] wrote.
///
/// # Safety
/// Same test-only serialization argument as [`set_key`].
#[allow(unsafe_code)]
unsafe fn unset_key() {
    // SAFETY: documented on this function.
    unsafe {
        std::env::remove_var("NICO_WASM_SIGNING_KEY_TEST");
    }
}

#[test]
fn a_matching_digest_pin_passes() {
    let artifact = artifact();
    let digest = hex(&Sha256::digest(&artifact));
    let spec = spec_with(&format!(r#"{{"module": "a.wasm", "sha256": "{digest}"}}"#));
    let config = crate::wasm::config_of(&spec);
    assert!(supply_chain(&spec, &config, &artifact).is_ok());
}

#[test]
fn a_digest_mismatch_refuses_naming_the_field() {
    let artifact = artifact();
    let other = hex(&Sha256::digest(b"different bytes"));
    let spec = spec_with(&format!(r#"{{"module": "a.wasm", "sha256": "{other}"}}"#));
    let config = crate::wasm::config_of(&spec);
    let error = supply_chain(&spec, &config, &artifact)
        .expect_err("the artifact does not hash to the pinned digest");
    assert_refused(
        error,
        "plugins[].config.sha256",
        "is not the one this document pinned",
    );
}

#[test]
fn a_valid_signature_passes_and_a_tampered_artifact_fails() {
    let _env = ENV_LOCK.lock().expect("the env lock");
    let artifact = artifact();
    let signature = sign(b"signing-key-bytes", &artifact);

    unsafe { set_key("signing-key-bytes") };
    let spec = spec_with(&format!(
        r#"{{"module": "a.wasm", "signature": "{signature}", "key_ref": "env:NICO_WASM_SIGNING_KEY_TEST"}}"#
    ));
    let config = crate::wasm::config_of(&spec);

    assert!(
        supply_chain(&spec, &config, &artifact).is_ok(),
        "the right key over the right bytes verifies"
    );

    // One flipped byte in the artifact breaks the signature.
    let tampered = {
        let mut bytes = artifact;
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        bytes
    };
    let error = supply_chain(&spec, &config, &tampered)
        .expect_err("the tampered artifact does not match the signature");
    assert_refused(
        error,
        "plugins[].config.signature",
        "the signature was computed over different bytes",
    );
    unsafe { unset_key() };
}

#[test]
fn a_wrong_key_fails_with_the_same_field() {
    let _env = ENV_LOCK.lock().expect("the env lock");
    let artifact = artifact();
    let signature = sign(b"the-real-key", &artifact);
    let spec = spec_with(&format!(
        r#"{{"module": "a.wasm", "signature": "{signature}", "key_ref": "env:NICO_WASM_SIGNING_KEY_TEST"}}"#
    ));
    let config = crate::wasm::config_of(&spec);
    unsafe { set_key("an-imposter-key") };
    let error = supply_chain(&spec, &config, &artifact)
        .expect_err("the imposter key cannot verify the signature");
    unsafe { unset_key() };
    assert_refused(
        error,
        "plugins[].config.signature",
        "or the key is not the one the artifact was signed with",
    );
}

#[test]
fn a_mismatched_digest_never_reads_the_key() {
    // The order is the contract: a digest that already failed means the bytes are not the pinned
    // ones, so the signature check (which would read the credential) is skipped. The key reference
    // names an unset variable, so a signature attempt would refuse with a *different* field.
    let artifact = artifact();
    let other = hex(&Sha256::digest(b"different bytes"));
    let signature = sign(b"any-key", &artifact);
    let spec = spec_with(&format!(
        r#"{{"module": "a.wasm", "sha256": "{other}", "signature": "{signature}", "key_ref": "env:NICO_WASM_ABSENT_KEY"}}"#
    ));
    let config = crate::wasm::config_of(&spec);
    let error = supply_chain(&spec, &config, &artifact).expect_err("the digest already failed");
    assert_refused(
        error,
        "plugins[].config.sha256",
        "is not the one this document pinned",
    );
}

#[test]
fn key_ref_alone_is_a_config_error() {
    let artifact = artifact();
    let spec = spec_with(r#"{"module": "a.wasm", "key_ref": "env:KEY"}"#);
    let config = crate::wasm::config_of(&spec);
    let error = supply_chain(&spec, &config, &artifact)
        .expect_err("a key with nothing to verify does nothing");
    assert_refused(
        error,
        "plugins[].config.key_ref",
        "is written without `signature`",
    );
}

#[test]
fn signature_without_key_ref_is_a_config_error() {
    let artifact = artifact();
    let signature = sign(b"k", &artifact);
    let spec = spec_with(&format!(
        r#"{{"module": "a.wasm", "signature": "{signature}"}}"#
    ));
    let config = crate::wasm::config_of(&spec);
    let error = supply_chain(&spec, &config, &artifact)
        .expect_err("a signature has no key to verify against");
    assert_refused(error, "plugins[].config.signature", "requires `key_ref`");
}

#[test]
fn a_malformed_hex_field_is_refused_naming_its_field() {
    let artifact = artifact();
    for (config_text, field) in [
        (
            r#"{"module": "a.wasm", "sha256": "UPPER"}"#,
            "plugins[].config.sha256",
        ),
        (
            r#"{"module": "a.wasm", "sha256": "00"}"#,
            "plugins[].config.sha256",
        ),
        (
            r#"{"module": "a.wasm", "signature": "zz"}"#,
            "plugins[].config.signature",
        ),
    ] {
        let spec = spec_with(config_text);
        let config = crate::wasm::config_of(&spec);
        let error = supply_chain(&spec, &config, &artifact)
            .expect_err("a hex field that does not parse is refused");
        assert_refused(error, field, "hex");
    }
}

#[test]
fn an_unreadable_key_refuses_naming_key_ref() {
    let artifact = artifact();
    let signature = sign(b"k", &artifact);
    let spec = spec_with(&format!(
        r#"{{"module": "a.wasm", "signature": "{signature}", "key_ref": "env:NICO_WASM_ABSENT_KEY"}}"#
    ));
    let config = crate::wasm::config_of(&spec);
    let error = supply_chain(&spec, &config, &artifact)
        .expect_err("the key reference cannot be materialized");
    // The key is read through the credential materializer, so the refusal is a SecretRef naming
    // the plugin and the reference — its own shape, never quoting the value it failed to read.
    assert!(
        error.to_string().contains("env:NICO_WASM_ABSENT_KEY")
            && error.to_string().contains("not set"),
        "the refusal names the reference and a fixed cause: {error}"
    );
}

#[test]
fn a_non_string_field_is_refused_at_config_read() {
    // A digest written as a number is refused when the config is read, before any verification:
    // the field's type is part of its shape, not of its verdict.
    let spec = spec_with(r#"{"module": "a.wasm", "sha256": 42}"#);
    let Err(error) = crate::wasm::WasmConfig::from_spec(&spec) else {
        panic!("a digest written as a number is not a digest");
    };
    assert_refused(error, "plugins[].config.sha256", "must be a string");
}

#[test]
fn no_supply_chain_fields_at_all_passes() {
    // The standing shape: a document that names no verification verifies nothing, and the compile
    // proceeds — the M1 behaviour every existing deployment keeps.
    let artifact = artifact();
    let spec = spec_with(r#"{"module": "a.wasm"}"#);
    let config = crate::wasm::config_of(&spec);
    assert!(supply_chain(&spec, &config, &artifact).is_ok());
    let _ = Arc::new(());
}

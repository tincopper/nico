//! The supply-chain verification a `kind: wasm` publication performs before compiling: the
//! digest the document pinned, and the HMAC the document signed the artifact with.
//!
//! Verification happens once, at publication, in a fixed order — digest first (the cheapest check;
//! a mismatch never reads the signing key), then signature. Every failure refuses the publication
//! with a message that names the field at fault and never quotes the artifact bytes, the key bytes
//! or a computed digest: an operator learns *which* fact failed, not the values that would help
//! forge it.

use hmac::{Hmac, Mac};
use nico_core::PluginSpec;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::WasmConfig;
use crate::PluginBuildError;

/// The number of hex characters a SHA-256 digest spells.
const SHA256_HEX_CHARS: usize = 64;

/// The number of hex characters an HMAC-SHA256 signature spells.
const SIGNATURE_HEX_CHARS: usize = 64;

/// Verifies the artifact against the supply-chain facts the document pinned, in the fixed order:
/// digest first, then signature. A failure refuses the publication (LKG keeps serving) and names
/// the field at fault; neither the artifact bytes, the key bytes, nor a computed digest is ever
/// part of the message.
///
/// # Errors
/// Returns [`PluginBuildError`] for a hex field that does not parse, a digest mismatch, a missing
/// key reference, an unreadable key, or a signature mismatch.
pub(super) fn supply_chain(
    spec: &PluginSpec,
    config: &WasmConfig,
    artifact: &[u8],
) -> Result<(), PluginBuildError> {
    let fail = |field: &str, reason: String| {
        PluginBuildError::new(spec.name(), format!("`plugins[].config.{field}`: {reason}"))
    };

    // Digest pin: the cheapest check, done first. A mismatch means the bytes are not the ones the
    // document pinned, so the signature check (which would need the key) is skipped.
    let expected_digest = config
        .sha256
        .as_deref()
        .map(|hex| {
            parse_hex(hex, SHA256_HEX_CHARS).map_err(|reason| {
                fail(
                    "sha256",
                    format!("is not a lowercase 64-hex-character digest: {reason}"),
                )
            })
        })
        .transpose()?;
    if let Some(expected) = &expected_digest {
        let actual = Sha256::digest(artifact);
        if !bool::from(actual.as_slice().ct_eq(expected.as_slice())) {
            return Err(fail(
                "sha256",
                "does not match the artifact: the file is not the one this document pinned".into(),
            ));
        }
    }

    // Signature: keyed by the credential the document references, verified in constant time.
    let Some(expected_signature_hex) = config.signature.as_deref() else {
        if config.key_ref.is_some() {
            return Err(fail(
                "key_ref",
                "is written without `signature`: a key with nothing to verify does nothing".into(),
            ));
        }
        return Ok(());
    };
    let expected_signature =
        parse_hex(expected_signature_hex, SIGNATURE_HEX_CHARS).map_err(|reason| {
            fail(
                "signature",
                format!("is not a lowercase 64-hex-character signature: {reason}"),
            )
        })?;
    let key_ref = config.key_ref.as_deref().ok_or_else(|| {
        fail(
            "signature",
            "requires `key_ref`: the signing key is read from a credential reference".into(),
        )
    })?;
    let Some(key) =
        crate::compile::credentials::materialize_all(spec.name(), std::iter::once(key_ref))
            .map_err(|error| PluginBuildError::new(spec.name(), error.to_string()))?
            .into_iter()
            .next()
    else {
        return Err(fail(
            "key_ref",
            "the credential materialized no value".into(),
        ));
    };
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).map_err(|_| {
        fail(
            "key_ref",
            "the credential is not usable as an HMAC key".into(),
        )
    })?;
    mac.update(artifact);
    let signature = mac.finalize().into_bytes();
    if !bool::from(signature.as_slice().ct_eq(expected_signature.as_slice())) {
        return Err(fail(
            "signature",
            "does not match the artifact: the signature was computed over different bytes, or the key is not the one the artifact was signed with".into(),
        ));
    }
    Ok(())
}

/// Parses `hex` into the bytes its lowercase spelling carries, requiring exactly `chars` digits.
///
/// # Errors
/// Names the reason: a wrong length or a character outside the lowercase hex alphabet. An uppercase
/// spelling is refused on purpose — the digest a tool prints is lowercase, and accepting two
/// spellings would make "the pinned value" a matter of taste.
fn parse_hex(hex: &str, chars: usize) -> Result<Vec<u8>, String> {
    if hex.len() != chars {
        return Err(format!("expected {chars} characters, found {}", hex.len()));
    }
    (0..chars)
        .step_by(2)
        .map(|at| {
            u8::from_str_radix(&hex[at..at + 2], 16)
                .map_err(|_| format!("`{}` is not lowercase hex at offset {at}", &hex[at..at + 2]))
        })
        .collect()
}

#[cfg(test)]
mod tests;

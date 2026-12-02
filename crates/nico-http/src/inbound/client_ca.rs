//! The client-side checks a bootstrap file runs while reading a `tls.client_ca_file` and a
//! `tls.client_crl_file`: the same parse the verifier builder performs, from the crate that knows
//! which one that is. Split from `inbound.rs` on the file budget.

use rustls::pki_types::{CertificateDer, CertificateRevocationListDer, pem::PemObject};

/// Checks that `pem` is a usable client-certificate trust root.
///
/// The bootstrap runs this while reading a `tls.client_ca_file`, so a document that passes cannot
/// fail again at listener assembly: the wording here is the same the verifier builder would
/// produce, from the crate that knows which parse that builder performs. One reason covers every
/// unusable shape — unreadable PEM, no certificate, a bundle rustls rejects — and none of them
/// names a PEM section.
///
/// # Errors
/// Returns the reason the bundle cannot serve, for the caller's field error to carry.
pub fn validate_client_ca(pem: &[u8]) -> Result<(), String> {
    let certificates = CertificateDer::pem_slice_iter(pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("is not a readable certificate bundle: {error}"))?;
    if certificates.is_empty() {
        return Err("contains no certificate".into());
    }
    let mut roots = rustls::RootCertStore::empty();
    for certificate in certificates {
        roots
            .add(certificate)
            .map_err(|error| format!("is not a usable trust root: {error}"))?;
    }
    Ok(())
}

/// Checks that `pem` is a usable certificate revocation list.
///
/// The mirror of [`validate_client_ca`] for the revocation side: the bootstrap runs it while
/// reading a `tls.client_crl_file`, so a document that passes cannot fail again at listener
/// assembly. One reason covers every unusable shape — unreadable PEM, no CRL section, a section
/// the verifier cannot parse — and none of them names a PEM section.
///
/// # Errors
/// Returns the reason the file cannot serve, for the caller's field error to carry.
pub fn validate_client_crl(pem: &[u8]) -> Result<(), String> {
    let lists = CertificateRevocationListDer::pem_slice_iter(pem)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("is not a readable revocation list: {error}"))?;
    if lists.is_empty() {
        return Err("contains no revocation list".into());
    }
    Ok(())
}

//! The client certificate one upstream presents, as signing material the data plane can use.
//!
//! The document names files (a [`ClientCertRef`](nico_core::ClientCertRef)); the publication
//! pipeline reads them and produces this value, so a handshake never meets a certificate that was
//! not validated. The DER bytes are the material's own currency: Pingora's `CertKey` takes DER,
//! and re-parsing a stored PEM per handshake would make rotation a latency spike.
//!
//! No type here prints its bytes: the paths a document wrote are configuration, the DER and the
//! key are not.

use std::{fmt, path::Path, sync::Arc};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};

/// The parsed client identity one upstream presents: the certificate chain and its private key.
///
/// Cloneable by intent — every member of an upstream presents the same identity, so one material
/// is shared across the peers a generation builds. The key is stored as DER because
/// `PrivateKeyDer` itself is not `Clone`; the DER is what `CertKey::new` consumes anyway.
pub struct ClientCertMaterial {
    cert_chain_der: Vec<Vec<u8>>,
    key_der: Vec<u8>,
}

impl ClientCertMaterial {
    /// Reads and pairs the identity the two files hold.
    ///
    /// The pairing check is the one rustls performs when a handshake would use the pair
    /// (`with_client_auth_cert`'s own validation), run here so a publication that cannot produce a
    /// usable identity is refused instead of discovered at request time.
    ///
    /// # Errors
    /// Returns a [`CertMaterialError`] when either file cannot be read, holds no certificate, is
    /// not parseable, or the two are not one identity.
    pub fn from_files(cert_file: &Path, key_file: &Path) -> Result<Self, CertMaterialError> {
        let certificates = CertificateDer::pem_file_iter(cert_file)
            .map_err(|source| CertMaterialError::CertRead {
                source: Box::new(source),
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|source| CertMaterialError::CertRead {
                source: Box::new(source),
            })?;
        if certificates.is_empty() {
            return Err(CertMaterialError::Empty);
        }
        let key = PrivateKeyDer::from_pem_file(key_file).map_err(|source| {
            CertMaterialError::KeyRead {
                source: Box::new(source),
            }
        })?;
        // The pairing check is a server-side build of the same identity; it is the cheapest
        // sentence rustls can say about whether the two files belong together. The DER is taken
        // before the check because `PrivateKeyDer` is consumed by it and is not `Clone`.
        let key_der = key.secret_der().to_vec();
        let _ = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certificates.clone(), key)
            .map_err(|source| CertMaterialError::Mismatch {
                detail: source.to_string(),
            })?;
        Ok(Self {
            cert_chain_der: certificates
                .iter()
                .map(|certificate| certificate.as_ref().to_vec())
                .collect(),
            key_der,
        })
    }

    /// Returns the certificate chain as DER, for Pingora's `CertKey::new`.
    #[must_use]
    pub fn cert_chain_der(&self) -> &[Vec<u8>] {
        &self.cert_chain_der
    }

    /// Returns the private key as DER, for Pingora's `CertKey::new`.
    #[must_use]
    pub fn key_der(&self) -> &[u8] {
        &self.key_der
    }
}

impl fmt::Debug for ClientCertMaterial {
    /// Prints nothing but the shape: the bytes are the identity.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClientCertMaterial")
            .field("certificates", &self.cert_chain_der.len())
            .finish_non_exhaustive()
    }
}

/// Why two files could not become one usable client identity.
///
/// Every variant is a publication refusal; the message names what an operator has to fix and
/// never quotes a byte of the material.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CertMaterialError {
    /// The certificate file could not be read or held no parsable chain.
    #[error("the client certificate cannot be read: {source}")]
    CertRead {
        /// The reader's diagnostic.
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// The certificate file held no certificate.
    #[error("the client certificate contains no certificate")]
    Empty,
    /// The private-key file could not be read.
    #[error("the client private key cannot be read: {source}")]
    KeyRead {
        /// The reader's diagnostic.
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    /// The certificate chain and the key are not one identity.
    #[error("the client certificate and private key do not match: {detail}")]
    Mismatch {
        /// rustls' own pairing diagnostic (a sentence, not key material).
        detail: String,
    },
}

// Compiled-in proof that a refusal crosses the publication path that stores it.
const _: fn() = || {
    const fn assert_send_sync_static<T: Send + Sync + 'static>() {}
    assert_send_sync_static::<CertMaterialError>();
    assert_send_sync_static::<Arc<ClientCertMaterial>>();
};

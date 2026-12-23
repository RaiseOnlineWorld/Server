//! TLS of the login API (and of the social services, Task 27): the certificate chain and private
//! key are read from the PEM files the configuration names (K91 item 11: the git-ignored `certs/`
//! folder). rustls with the aws-lc-rs provider (spec 6.4).
//!
//! Errors name the file and what was wrong, never a byte of its content: a PEM parser's error can
//! quote a line of the file, which may be key material (R-SEC-1).

use rustls::ServerConfig;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Paths of the TLS files. Development values: `certs/server-cert.pem`, `certs/server-key.pem`,
/// `certs/ca-cert.pem` (K91 item 11). Read once at start; reloading is Phase 8.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsConfig {
    /// The server certificate chain (PEM, leaf first).
    pub cert_path: PathBuf,
    /// The private key of the leaf certificate (PEM: PKCS#8, PKCS#1 or SEC1).
    pub key_path: PathBuf,
    /// A CA certificate (PEM) appended to the served chain, when set.
    #[serde(default)]
    pub ca_path: Option<PathBuf>,
}

/// Why the TLS configuration could not be built. Carries paths only.
#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    /// A file could not be read or holds no usable PEM item of the expected kind.
    #[error("{what} file {path} is unreadable or holds no {what} ({kind})")]
    File {
        /// `certificate`, `CA certificate` or `private key`.
        what: &'static str,
        /// The configured path.
        path: PathBuf,
        /// A fixed description of the failure.
        kind: &'static str,
    },
    /// rustls refused the certificate and key (for example a key that does not match).
    #[error("the certificate and key are refused by rustls")]
    Refused,
}

fn file_error(what: &'static str, path: &Path, kind: &'static str) -> TlsError {
    TlsError::File {
        what,
        path: path.to_path_buf(),
        kind,
    }
}

/// Every certificate of a PEM file, in file order.
fn read_certificates(
    what: &'static str,
    path: &Path,
) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    let iter = CertificateDer::pem_file_iter(path)
        .map_err(|_| file_error(what, path, "cannot be opened or read"))?;
    let mut certs = Vec::new();
    for cert in iter {
        certs.push(cert.map_err(|_| file_error(what, path, "malformed PEM"))?);
    }
    if certs.is_empty() {
        return Err(file_error(what, path, "no certificate in the file"));
    }
    Ok(certs)
}

/// The chain the server presents: the certificates of `cert_path`, then those of `ca_path`.
pub fn certificate_chain(cfg: &TlsConfig) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    let mut chain = read_certificates("certificate", &cfg.cert_path)?;
    if let Some(ca) = &cfg.ca_path {
        chain.extend(read_certificates("CA certificate", ca)?);
    }
    Ok(chain)
}

/// The rustls server configuration: the chain of [`certificate_chain`], the key of `key_path`,
/// HTTP/1.1 only.
pub fn server_config(cfg: &TlsConfig) -> Result<Arc<ServerConfig>, TlsError> {
    let chain = certificate_chain(cfg)?;
    let key = PrivateKeyDer::from_pem_file(&cfg.key_path).map_err(|e| {
        let kind = match e {
            rustls::pki_types::pem::Error::Io(_) => "cannot be opened or read",
            rustls::pki_types::pem::Error::NoItemsFound => "no private key in the file",
            _ => "malformed PEM",
        };
        file_error("private key", &cfg.key_path, kind)
    })?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| TlsError::Refused)?
        .with_no_client_auth()
        .with_single_cert(chain, key)
        .map_err(|_| TlsError::Refused)?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

//! The one TLS configuration of the HTTP and Socket.IO listeners: the login API and the panel
//! (`ro-login`) and the side services (`ro-social`, K31) terminate TLS in the application with
//! rustls and the aws-lc-rs provider (spec 6.4). It lives in this leaf so neither crate depends on
//! the other (G-Q-41; `ro-social` must not pull in the login API's database stack, R-ARCH-5).
//!
//! The certificate chain and private key are read from the PEM files the configuration names (K91
//! item 11: the git-ignored `certs/` folder). A caller may name hosts the leaf certificate must
//! cover; the side services do (every host the client reaches over TLS), the login API names none.
//!
//! Errors name the file or host and what was wrong, never a byte of the file: a PEM parser's error
//! can quote a line, which may be key material (R-SEC-1).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustls::ServerConfig;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use serde::Deserialize;

/// Paths of the TLS files. Development values: `certs/server-cert.pem`, `certs/server-key.pem`,
/// `certs/ca-cert.pem` (K91 item 11). Read once at start.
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

/// Why the TLS configuration could not be built. Carries paths and host names only.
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
    /// The leaf certificate does not cover a host the client connects to.
    #[error("the certificate {path} does not cover the host {host}")]
    HostNotCovered {
        /// The configured certificate path.
        path: PathBuf,
        /// The host name the certificate misses.
        host: &'static str,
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

/// Fails with the first host of `hosts` the leaf certificate (first of `chain`) does not cover.
/// With no hosts nothing is checked.
fn check_hosts(
    chain: &[CertificateDer<'static>],
    cert_path: &Path,
    hosts: &[&'static str],
) -> Result<(), TlsError> {
    if hosts.is_empty() {
        return Ok(());
    }
    let leaf = chain
        .first()
        .ok_or_else(|| file_error("certificate", cert_path, "no certificate in the file"))?;
    let leaf = webpki::EndEntityCert::try_from(leaf)
        .map_err(|_| file_error("certificate", cert_path, "not a valid X.509 certificate"))?;
    for &host in hosts {
        let covered = ServerName::try_from(host)
            .ok()
            .is_some_and(|name| leaf.verify_is_valid_for_subject_name(&name).is_ok());
        if !covered {
            return Err(TlsError::HostNotCovered {
                path: cert_path.to_path_buf(),
                host,
            });
        }
    }
    Ok(())
}

/// The chain the server presents: the certificates of `cert_path`, then those of `ca_path`.
pub fn certificate_chain(cfg: &TlsConfig) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    chain_covering(cfg, &[])
}

/// The chain of [`certificate_chain`], its leaf checked against `hosts` before the CA is read.
fn chain_covering(
    cfg: &TlsConfig,
    hosts: &[&'static str],
) -> Result<Vec<CertificateDer<'static>>, TlsError> {
    let mut chain = read_certificates("certificate", &cfg.cert_path)?;
    check_hosts(&chain, &cfg.cert_path, hosts)?;
    if let Some(ca) = &cfg.ca_path {
        chain.extend(read_certificates("CA certificate", ca)?);
    }
    Ok(chain)
}

/// The rustls server configuration: the chain of [`certificate_chain`], the key of `key_path`,
/// HTTP/1.1 only (the login API, the panel and Engine.IO over WebSocket need nothing else). The
/// leaf must cover every host of `hosts`; an empty list checks none.
pub fn server_config(
    cfg: &TlsConfig,
    hosts: &[&'static str],
) -> Result<Arc<ServerConfig>, TlsError> {
    let chain = chain_covering(cfg, hosts)?;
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

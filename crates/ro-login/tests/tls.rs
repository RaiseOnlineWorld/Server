//! TLS of the login API: the files of `TlsConfig` (K91 item 11) and a request over a real TLS
//! listener. The certificates are generated at run time into a temporary folder: no key is kept in
//! the repository, and none is printed (R-SEC-1).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::path::Path;
use std::sync::Arc;

use rand::SeedableRng;
use rand::rngs::StdRng;
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use ro_content::ContentHandle;
use ro_content::test_support::ContentBuilder;
use ro_db::{MemAccountRepo, MemCharacterRepo, MemServerSettings, PasswordHasher};
use ro_login::tls::{TlsConfig, TlsError, certificate_chain, server_config};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginState, WorldGateway, ZoneTicket, serve_listeners,
};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ManualClock};
use tokio::net::TcpListener;

struct Files {
    _dir: tempfile::TempDir,
    cfg: TlsConfig,
    ca_pem: String,
    key_pem: String,
}

/// A CA and a `localhost` leaf signed by it, written as PEM files.
fn files() -> Files {
    let dir = tempfile::tempdir().unwrap();
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    let ca = CertifiedIssuer::self_signed(ca_params, KeyPair::generate().unwrap()).unwrap();
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(vec!["localhost".to_owned()])
        .unwrap()
        .signed_by(&leaf_key, &ca)
        .unwrap();
    let write = |name: &str, text: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        path
    };
    let key_pem = leaf_key.serialize_pem();
    let cfg = TlsConfig {
        cert_path: write("server-cert.pem", &leaf.pem()),
        key_path: write("server-key.pem", &key_pem),
        ca_path: Some(write("ca-cert.pem", &ca.pem())),
    };
    Files {
        ca_pem: ca.pem(),
        key_pem,
        cfg,
        _dir: dir,
    }
}

#[test]
fn the_ca_certificate_is_appended_to_the_served_chain() {
    let f = files();
    assert_eq!(certificate_chain(&f.cfg).unwrap().len(), 2);
    let without_ca = TlsConfig {
        ca_path: None,
        ..f.cfg.clone()
    };
    assert_eq!(certificate_chain(&without_ca).unwrap().len(), 1);
    server_config(&f.cfg).unwrap();
}

/// The error names the file, never its content.
fn assert_names_file_only(error: &TlsError, path: &Path, content: &str) {
    let text = format!("{error} {error:?}");
    assert!(text.contains(&path.display().to_string()), "{text}");
    for line in content.lines().filter(|l| l.len() > 8) {
        assert!(!text.contains(line), "a line of the file reached the error");
    }
}

#[test]
fn unusable_files_are_reported_by_path_without_their_content() {
    let f = files();
    // Missing key file.
    let missing = TlsConfig {
        key_path: f.cfg.key_path.with_file_name("absent.pem"),
        ..f.cfg.clone()
    };
    let error = server_config(&missing).unwrap_err();
    assert_names_file_only(&error, &missing.key_path, "");

    // A key file whose PEM is broken in the middle of the key.
    let broken: String = f.key_pem.lines().take(3).collect::<Vec<_>>().join("\n");
    std::fs::write(&f.cfg.key_path, &broken).unwrap();
    let error = server_config(&f.cfg).unwrap_err();
    assert_names_file_only(&error, &f.cfg.key_path, &broken);

    // A certificate file that holds a key instead.
    let swapped = TlsConfig {
        cert_path: f.cfg.key_path.clone(),
        ..f.cfg.clone()
    };
    std::fs::write(&swapped.cert_path, &f.key_pem).unwrap();
    let error = server_config(&swapped).unwrap_err();
    assert_names_file_only(&error, &swapped.cert_path, &f.key_pem);
}

struct NoWorld;

impl WorldGateway for NoWorld {
    async fn open_session(&self, _: &ro_db::AccountRow) -> Result<SessionKey, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn session(&self, _: &SessionKey) -> Result<AccountId, GatewayError> {
        Err(GatewayError::SessionRejected)
    }
    async fn select(
        &self,
        _: AccountId,
        _: &SessionKey,
        _: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn open_channels(&self) -> Result<Vec<(ro_util::ZoneId, u16)>, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn logout(&self, _: &SessionKey) -> Result<(), GatewayError> {
        Ok(())
    }
}

#[tokio::test]
async fn check_answers_over_tls_and_on_the_development_listener() {
    let f = files();
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
    let cfg = LoginConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        dev_bind: None,
        tls: f.cfg.clone(),
        server_id: 1,
        servers: Vec::new(),
        session_ttl_s: 7_200,
        lan_public_ip: None,
        limits: ro_login::LoginLimits::default(),
        gm_networks: ro_util::source_limit::AllowedNetworks::EVERYWHERE,
        pre_login_salt: None,
    };
    let state = LoginState::new(
        &cfg,
        LoginDeps {
            accounts,
            characters,
            settings: Arc::new(MemServerSettings::new()),
            gateway: Arc::new(NoWorld),
            passwords: PasswordHasher::for_tests(1),
            content: ContentHandle::new(
                ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
                    .build()
                    .unwrap(),
            ),
            clock: clock as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(1)),
        },
    )
    .unwrap();
    let tls_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dev_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let tls_addr = tls_listener.local_addr().unwrap();
    let dev_addr = dev_listener.local_addr().unwrap();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve_listeners(
        tls_listener,
        Some(dev_listener),
        server_config(&f.cfg).unwrap(),
        state,
        async {
            let _ = stop_rx.await;
        },
    ));

    let client = reqwest::Client::builder()
        .tls_certs_only([reqwest::Certificate::from_pem(f.ca_pem.as_bytes()).unwrap()])
        .resolve("localhost", tls_addr)
        .build()
        .unwrap();
    let answer = client
        .get(format!("https://localhost:{}/check", tls_addr.port()))
        .send()
        .await
        .unwrap();
    assert_eq!(answer.status(), 200);
    assert_eq!(answer.text().await.unwrap(), "{}");

    let plain = reqwest::Client::new()
        .get(format!("http://{dev_addr}/check"))
        .send()
        .await
        .unwrap();
    assert_eq!(plain.status(), 200);

    // Plain HTTP on the TLS port gets no answer.
    assert!(
        reqwest::Client::new()
            .get(format!("http://{tls_addr}/check"))
            .send()
            .await
            .is_err()
    );

    stop_tx.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), server)
        .await
        .expect("serve_listeners did not return after shutdown")
        .unwrap();
}

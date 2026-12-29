//! The listener of the account web panel (Phase 8 Task 12): the login listeners' own accept loop with its
//! timeouts, on an address, with a certificate and with places of its own.

use super::*;
use crate::config::PanelConfig;
use crate::forwarded::{self, TrustedProxy};
use crate::panel::editor::{self, EditorState};
use crate::panel::{self, PanelState};

/// The panel's listener, bound and not yet serving.
#[derive(Debug)]
pub struct PanelListener {
    listener: TcpListener,
    tls: Option<Arc<ServerConfig>>,
    limits: LoginLimits,
    trusted_proxy: Option<Arc<TrustedProxy>>,
}

impl PanelListener {
    /// Reads the certificate and binds the listener.
    ///
    /// # Errors
    /// [`LoginError`]; a listener without a certificate outside loopback is refused before it is bound,
    /// since the panel's forms carry passwords.
    pub async fn bind(cfg: &PanelConfig) -> Result<Self, LoginError> {
        let tls = match &cfg.tls {
            Some(files) => Some(tls::server_config(files)?),
            None if cfg.bind.ip().to_canonical().is_loopback() => None,
            None => return Err(LoginError::PanelWithoutTls { addr: cfg.bind }),
        };
        Ok(Self {
            listener: bind(cfg.bind).await?,
            tls,
            limits: cfg.limits.clone(),
            trusted_proxy: cfg.trusted_proxy.clone().map(Arc::new),
        })
    }

    /// The bound address.
    ///
    /// # Errors
    /// The operating system's.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.listener.local_addr()
    }

    /// Serves until `shutdown` resolves; the open connections then finish their request within
    /// [`CONNECTION_STOP_LIMIT`].
    pub async fn serve(self, state: Arc<PanelState>, shutdown: impl Future<Output = ()> + Send) {
        let clock = Arc::clone(state.clock());
        let busy =
            Router::new().fallback(|request: Request| std::future::ready(panel::busy(&request)));
        self.run("account panel", clock, panel::router(state), busy, shutdown)
            .await;
    }

    /// [`Self::serve`] with the content editor (Phase 8 Task 22).
    pub async fn serve_editor(
        self,
        state: Arc<EditorState>,
        shutdown: impl Future<Output = ()> + Send,
    ) {
        let clock = Arc::clone(state.clock());
        let busy =
            Router::new().fallback(|request: Request| std::future::ready(panel::busy(&request)));
        self.run(
            "content editor",
            clock,
            editor::router(state),
            busy,
            shutdown,
        )
        .await;
    }

    async fn run(
        self,
        name: &'static str,
        clock: Arc<dyn Clock>,
        pages: Router,
        busy: Router,
        shutdown: impl Future<Output = ()> + Send,
    ) {
        if let Ok(addr) = self.listener.local_addr() {
            tracing::info!(%addr, tls = self.tls.is_some(), "{name} listening");
        }
        // Pages are small, but some ask the database: the login API's share of requests for each address.
        let requests = RequestRate::new(&self.limits, Arc::clone(&clock));
        let limited = pages.layer(axum::middleware::from_fn_with_state(
            requests,
            request_rate::limit,
        ));
        // Behind a trusted proxy the visitor's address replaces the proxy's before any limit reads it
        // (P9-618): the outermost layer runs first. The connection places still count the connection's
        // address (loopback, a proxy on this machine, is never limited by address).
        let served = match self.trusted_proxy {
            Some(proxy) => limited.layer(axum::middleware::from_fn_with_state(
                proxy,
                forwarded::client_address,
            )),
            None => limited,
        };
        let app = App {
            clock,
            served,
            busy,
            shop: None,
        };
        let slots = Slots::for_panel(&self.limits);
        let (stop, stopping) = watch::channel(false);
        let mut accepting = pin!(accept_loop(
            self.listener,
            self.tls.map(TlsAcceptor::from),
            app,
            slots,
            stopping,
        ));
        tokio::select! {
            () = shutdown => {
                stop.send_replace(true);
                accepting.await;
            }
            () = accepting.as_mut() => {}
        }
    }
}

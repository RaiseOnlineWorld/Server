//! The closed server (Phase 8 Task 7): with `maintenance` the boot does everything that can fail
//! without a player (configuration, schema, build, import, game-server rows, content, the instance
//! plan), then stops with the admin API alone listening. A deployment checks the server in that state
//! and can still go back to the backup it made, because nobody was let in. The admin command
//! `open_listeners` goes on with the ordinary boot ([`crate::wiring`]), whose last step is the login.
//!
//! Admin commands (loopback, like every admin route):
//!
//! | Route | State | Answer |
//! |---|---|---|
//! | `POST /cmd/server_state` | always | `{"state":"closed"\|"opening"\|"open","pid":…,"client_build":…}` |
//! | `POST /cmd/self_check` | closed | what was checked, or 422 with the first thing that failed |
//! | `POST /cmd/open_listeners` | always | the state; in the closed state it starts the opening |
//!
//! While it opens, the closed state's admin API makes room for the game's own on the same address, so
//! for a moment nothing answers there: a caller asks `server_state` until it says `open`. A boot that
//! fails while opening ends the process, and the login API, the last step, was then never served.
//!
//! The stop signal ends a closed server at once: it holds nothing that must be saved.

use std::sync::Arc;
use std::time::Duration;

use ro_admin::{AdminError, CommandRegistry, spawn_admin};
use ro_content::Content;
use ro_db::PgPool;
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::boot::BootError;
use crate::config::Config;
use crate::logging::subsystem;
use crate::network::Network;
use crate::public_sockets::{PublicSocket, check_free, public_sockets};
use crate::shutdown::ADMIN_STOP_LIMIT;
use crate::wiring::{AdminInputs, admin_error, plan_instances};

/// The admin command that tells whether players can come in.
pub const STATE_COMMAND: &str = "server_state";
/// The admin command that opens a closed server.
pub const OPEN_COMMAND: &str = "open_listeners";
/// The admin command that tries what the opened server will need.
pub const CHECK_COMMAND: &str = "self_check";

/// What the log says once the server is closed. `scripts/deploy.sh` looks for it.
pub const CLOSED_LINE: &str = "closed for maintenance";

/// How long the closed admin API stays after the opening was asked for, so that the caller gets its
/// answer. No wire value; the caller asks for the state afterwards in any case.
const ANSWER_TIME: Duration = Duration::from_millis(300);

/// Whether players can come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerState {
    /// Only the admin API listens.
    Closed,
    /// The game starts.
    Opening,
    /// The login API serves.
    Open,
}

impl ServerState {
    /// The state as the admin API and the log write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "closed",
            Self::Opening => "opening",
            Self::Open => "open",
        }
    }
}

/// The state of one server: written by the boot and by `open_listeners`. Cheap to clone.
#[derive(Debug, Clone)]
pub struct StateCell {
    state: Arc<watch::Sender<ServerState>>,
}

impl StateCell {
    /// The state at the start: closed under maintenance, else on the way to open.
    pub fn new(maintenance: bool) -> Self {
        let (state, _) = watch::channel(if maintenance {
            ServerState::Closed
        } else {
            ServerState::Opening
        });
        Self {
            state: Arc::new(state),
        }
    }

    /// The state now.
    pub fn get(&self) -> ServerState {
        *self.state.borrow()
    }

    /// Sets the state.
    pub fn set(&self, state: ServerState) {
        self.state.send_replace(state);
    }

    /// Starts the opening of a closed server; `false` when it was not closed (nothing changes).
    pub fn open(&self) -> bool {
        self.state.send_if_modified(|state| {
            let closed = *state == ServerState::Closed;
            if closed {
                *state = ServerState::Opening;
            }
            closed
        })
    }

    /// Waits until the opening was asked for.
    async fn opened(&self) {
        let mut states = self.state.subscribe();
        // Err: the sender is gone, which cannot be, it lives in `self`.
        let _ = states.wait_for(|state| *state != ServerState::Closed).await;
    }

    /// The answer of `server_state`. The process id lets a deployment tell this server from another
    /// one that answers on the same address.
    fn answer(&self) -> Value {
        json!({
            "state": self.get().as_str(),
            "pid": std::process::id(),
            "client_build": ro_protocol::CLIENT_BUILD,
        })
    }
}

/// Registers `server_state` and `open_listeners`.
///
/// # Errors
/// A name that is already registered.
pub fn register_state_commands(
    registry: &mut CommandRegistry,
    state: &StateCell,
) -> Result<(), AdminError> {
    let asked = state.clone();
    registry.register(
        STATE_COMMAND,
        Arc::new(move |_| {
            let answer = asked.answer();
            Box::pin(async move { Ok(answer) })
        }),
    )?;
    let state = state.clone();
    registry.register(
        OPEN_COMMAND,
        Arc::new(move |_| {
            if state.open() {
                tracing::info!(target: subsystem::ADMIN, "opening the server for players");
            }
            let answer = state.answer();
            Box::pin(async move { Ok(answer) })
        }),
    )
}

/// What `self_check` tries. Everything else a start needs was checked before the closed state.
#[derive(Clone)]
struct SelfCheck {
    pool: PgPool,
    sockets: Vec<PublicSocket>,
    login_tls: ro_login::TlsConfig,
    social_tls: ro_social::TlsConfig,
    /// The account web panel's; `None`: no panel, or one without a certificate.
    panel_tls: Option<ro_login::TlsConfig>,
}

impl SelfCheck {
    /// Runs the checks; the error text names the first that failed (paths, ports and database texts,
    /// never a secret).
    async fn run(self) -> Result<Value, String> {
        let character = ro_db::try_character_save(&self.pool)
            .await
            .map_err(|e| format!("a character could not be loaded and saved: {e}"))?;
        for socket in &self.sockets {
            check_free(socket).map_err(|e| {
                format!(
                    "{} cannot listen on {} {}: {e}",
                    socket.service,
                    socket.transport.as_str(),
                    socket.addr
                )
            })?;
        }
        let (login, social, panel) = (self.login_tls, self.social_tls, self.panel_tls);
        tokio::task::spawn_blocking(move || {
            ro_login::tls::server_config(&login).map_err(|e| format!("login TLS: {e}"))?;
            ro_social::tls::server_config(&social, &ro_social::tls::TLS_HOSTS)
                .map_err(|e| format!("side service TLS: {e}"))?;
            if let Some(panel) = &panel {
                ro_login::tls::server_config(panel).map_err(|e| format!("panel TLS: {e}"))?;
            }
            Ok::<(), String>(())
        })
        .await
        .map_err(|e| format!("the TLS check stopped: {e}"))??;
        Ok(json!({
            "ok": true,
            // null: the database holds no character yet, so no save was tried.
            "character_saved_and_taken_back": character.map(|id| id.0),
            "sockets_free": self.sockets.len(),
            "tls": "readable",
        }))
    }
}

/// Holds the boot in the closed state until `open_listeners` (module documentation).
///
/// # Errors
/// Rows the content cannot open, or an admin API that cannot start.
pub(crate) async fn hold_closed(
    cfg: &Config,
    network: &Network,
    pool: &PgPool,
    content: &Content,
    admin: AdminInputs,
) -> Result<(), BootError> {
    // The start plans them again; here only the errors matter, while there is a way back.
    let instances = plan_instances(cfg, network, content)?.len();
    let limits = cfg
        .limits
        .clone()
        .unwrap_or_default()
        .login()
        .map_err(|e| BootError::Config(format!("{e:#}")))?;
    let panel = crate::account_panel::listener_config(cfg, network, &limits)?;
    let check = SelfCheck {
        pool: pool.clone(),
        sockets: public_sockets(network).map_err(BootError::Endpoint)?,
        login_tls: cfg.login.tls.clone(),
        social_tls: cfg.social_tls.clone(),
        panel_tls: panel.and_then(|(config, _)| config.tls),
    };
    let state = admin.state;
    let mut registry = CommandRegistry::new();
    register_state_commands(&mut registry, &state)?;
    registry.register(
        CHECK_COMMAND,
        Arc::new(move |_| {
            let check = check.clone();
            Box::pin(check.run())
        }),
    )?;
    let closed = spawn_admin(
        admin.config,
        registry,
        admin.events,
        admin.metrics,
        admin.log_tail,
    )
    .map_err(admin_error)?;
    tracing::warn!(
        target: subsystem::BOOT,
        addr = %closed.local_addr(),
        instances,
        "{CLOSED_LINE}: only the admin API listens until {OPEN_COMMAND}"
    );
    state.opened().await;
    tokio::time::sleep(ANSWER_TIME).await;
    closed.shutdown(ADMIN_STOP_LIMIT).await?;
    Ok(())
}

//! Command registry behind `POST /cmd/<name>`. Shared with the GM chat commands later (spec 14).

use crate::AdminError;
use futures::future::BoxFuture;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Future returned by a command handler.
pub type CommandFuture = BoxFuture<'static, Result<Value, String>>;

/// A command handler: arguments in, JSON value or an error text out. The error text is sent to
/// the caller as a `422` body, so it must not contain secrets. The handler must yield (await)
/// regularly: it runs on the single-threaded admin runtime and cannot be preempted.
pub type CommandHandler = Arc<dyn Fn(Vec<String>) -> CommandFuture + Send + Sync>;

/// Default time a command may run before the request is answered with 504 and the command
/// is aborted.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

/// Result of running a command, mapped to HTTP by the server:
///
/// | outcome | status | body |
/// |---|---|---|
/// | `Ok(v)` | 200 | `v` |
/// | `Failed(msg)` | 422 | `{"error": msg}` |
/// | `Panicked` | 500 | `{"error":"command panicked"}` |
/// | `TimedOut` | 504 | `{"error":"command timed out; …"}`: it may have been carried out |
/// | `Unknown` | 404 | `{"error":"unknown command"}` |
#[derive(Debug, PartialEq)]
pub(crate) enum CommandOutcome {
    Ok(Value),
    Failed(String),
    Panicked,
    TimedOut,
    Unknown,
}

/// A read-only view the admin API serves under a fixed `GET` route (spec 14). The server wiring
/// registers its source ([`CommandRegistry::register_view`]); a view without a source answers `[]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum View {
    /// `GET /sessions`: the login sessions and the players in the game.
    Sessions,
    /// `GET /world/instances`: the running instances (channels).
    WorldInstances,
    /// `GET /game-servers`: the game-server rows with their listeners and zone endpoints (K116).
    GameServers,
    /// `GET /cmd/players`: the players in the game (the GM command `players`, Phase 2 Task 29).
    Players,
}

/// Name to handler map, plus the sources of the [`View`]s. Built before [`crate::spawn_admin`],
/// read-only afterwards (R-ARCH-3).
pub struct CommandRegistry {
    handlers: HashMap<&'static str, CommandHandler>,
    views: HashMap<View, CommandHandler>,
    timeout: Duration,
}

impl View {
    /// The route of the view, also its name in logs.
    pub const fn route(self) -> &'static str {
        match self {
            Self::Sessions => "/sessions",
            Self::WorldInstances => "/world/instances",
            Self::GameServers => "/game-servers",
            Self::Players => "/cmd/players",
        }
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRegistry {
    /// A registry holding the built-in `ping` command (answers `"pong"`).
    pub fn new() -> Self {
        let mut handlers: HashMap<&'static str, CommandHandler> = HashMap::new();
        handlers.insert(
            "ping",
            Arc::new(|_args| Box::pin(async { Ok(json!("pong")) })),
        );
        Self {
            handlers,
            views: HashMap::new(),
            timeout: DEFAULT_COMMAND_TIMEOUT,
        }
    }

    /// Sets how long a command may run before it is aborted.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Registers a command. A name that is already taken (including `ping`) is an error; the
    /// existing handler stays.
    pub fn register(
        &mut self,
        name: &'static str,
        handler: CommandHandler,
    ) -> Result<(), AdminError> {
        if self.handlers.contains_key(name) {
            return Err(AdminError::DuplicateCommand(name));
        }
        self.handlers.insert(name, handler);
        Ok(())
    }

    /// Sets the source of a view. A view that already has a source is an error; the existing
    /// source stays. The handler gets no arguments and follows the command rules (yield, timeout,
    /// no secret in an error text).
    pub fn register_view(&mut self, view: View, handler: CommandHandler) -> Result<(), AdminError> {
        if self.views.contains_key(&view) {
            return Err(AdminError::DuplicateView(view.route()));
        }
        self.views.insert(view, handler);
        Ok(())
    }

    /// Runs a command in its own task, so a panic or a hang affects only this request.
    pub(crate) async fn run(&self, name: &str, args: Vec<String>) -> CommandOutcome {
        let Some(handler) = self.handlers.get(name) else {
            return CommandOutcome::Unknown;
        };
        self.run_handler(name, Arc::clone(handler), args).await
    }

    /// Runs the source of a view like a command; a view without a source is `Ok([])`.
    pub(crate) async fn run_view(&self, view: View) -> CommandOutcome {
        let Some(handler) = self.views.get(&view) else {
            return CommandOutcome::Ok(json!([]));
        };
        self.run_handler(view.route(), Arc::clone(handler), Vec::new())
            .await
    }

    async fn run_handler(
        &self,
        name: &str,
        handler: CommandHandler,
        args: Vec<String>,
    ) -> CommandOutcome {
        // The timeout lives inside the task: if the client leaves, the task still ends by itself.
        let timeout = self.timeout;
        let task = tokio::spawn(async move { tokio::time::timeout(timeout, handler(args)).await });
        match task.await {
            Ok(Ok(Ok(value))) => CommandOutcome::Ok(value),
            Ok(Ok(Err(message))) => CommandOutcome::Failed(message),
            Ok(Err(_elapsed)) => {
                tracing::warn!(command = name, "admin command timed out");
                CommandOutcome::TimedOut
            }
            Err(_join_error) => {
                tracing::error!(command = name, "admin command panicked");
                CommandOutcome::Panicked
            }
        }
    }
}

//! Panic supervision of instance tasks (R-ARCH-10, K41): a panic is a bug, but it closes only its
//! own instance, never the process.
//!
//! The supervisor awaits the instance task's `JoinHandle` outside any tick, logs a panic at
//! `error` with `instance_id`, and reports [`InstanceClosed`] to World, which disconnects the
//! instance's players; their last committed save stays in the database. Each player's leave
//! report waits for the item transactions its instance had queued (the fence of its
//! `LeaveReporter`, final review B I-1), so the next admission loads after them.
//!
//! Inspiration: the HDKO reference server contains a fault per pass of its AI loop
//! (`C:/ko/hdko/Server/game/core/GameServer.cpp`, `GameServer::AiLoop`) so one bad state cannot end
//! the world. Here the containment boundary is the instance task instead of the pass: with one
//! task per instance (K13) a panic unwinds only that task, and the instance is closed rather than
//! resumed, because its state may be half-applied.
//!
//! The instances of channels that open and close by load (Phase 8 Task 25) are started by a
//! [`ChannelStarter`] and stopped with [`super::InstanceInput::Shutdown`]; this supervision covers
//! them like any other instance.

use super::InstanceId;
use super::metrics::INSTANCES_ENDED;
use crate::world::{ChannelKey, ChannelOpen};
use ro_util::CharacterId;
use std::any::Any;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Report to World that an instance task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceClosed {
    /// The instance that ended.
    pub id: InstanceId,
    /// Whether it ended by a panic (otherwise it stopped on request or was cancelled).
    pub panicked: bool,
    /// The character whose work the panic interrupted, if it was one's (`suspect.rs`): World holds back
    /// one that does it again (Phase 8 Task 11).
    pub culprit: Option<CharacterId>,
}

/// World's receiving end for instance lifecycle reports.
#[derive(Debug, Clone)]
pub struct WorldNotifier {
    tx: mpsc::Sender<InstanceClosed>,
}

impl WorldNotifier {
    /// Wraps the bounded channel World reads [`InstanceClosed`] reports from.
    pub fn new(tx: mpsc::Sender<InstanceClosed>) -> Self {
        Self { tx }
    }
}

/// Watches an instance task and reports its end to World. Returns the supervisor task.
pub fn supervise(handle: JoinHandle<()>, id: InstanceId, world: WorldNotifier) -> JoinHandle<()> {
    let (_, nobody) = oneshot::channel();
    supervise_with(handle, id, world, nobody)
}

/// [`supervise`]; the task leaves in `suspect` whose work its panic interrupted.
pub(super) fn supervise_with(
    handle: JoinHandle<()>,
    id: InstanceId,
    world: WorldNotifier,
    mut suspect: oneshot::Receiver<CharacterId>,
) -> JoinHandle<()> {
    // Registered here, before the instance can end: the series exist at zero, so the first panic is an
    // increase a monitoring sees.
    let ended = ["stopped", "panic"].map(|reason| {
        let counter = ::metrics::counter!(INSTANCES_ENDED, "reason" => reason);
        counter.increment(0);
        counter
    });
    tokio::spawn(async move {
        let ended_as = handle.await;
        // The task has ended, so what it had to say is there.
        let culprit = suspect.try_recv().ok();
        let panicked = match ended_as {
            Ok(()) => {
                tracing::info!(instance_id = id.0, "instance stopped");
                false
            }
            Err(e) if e.is_panic() => {
                let payload = e.into_panic();
                // The line names the character whose work the panic interrupted (G-P8-30).
                match culprit {
                    Some(character) => tracing::error!(
                        instance_id = id.0,
                        character_id = character.0,
                        panic = panic_message(payload.as_ref()),
                        "instance panicked; closing it and disconnecting its players"
                    ),
                    None => tracing::error!(
                        instance_id = id.0,
                        panic = panic_message(payload.as_ref()),
                        "instance panicked; closing it and disconnecting its players"
                    ),
                }
                true
            }
            Err(_) => {
                tracing::info!(instance_id = id.0, "instance task cancelled");
                false
            }
        };
        let [stopped, by_panic] = ended;
        let counter = if panicked { by_panic } else { stopped };
        counter.increment(1);
        let closed = InstanceClosed {
            id,
            panicked,
            culprit,
        };
        if world.tx.send(closed).await.is_err() {
            // World is gone (process shutdown); nobody is left to disconnect the players.
            tracing::error!(
                instance_id = id.0,
                "world is gone; instance closure not delivered"
            );
        }
    })
}

/// Starts the instance of a channel World opens by load (Phase 8 Task 25, R-ARCH-8): the server's
/// wiring, which starts it the way the boot starts every channel (the level, its monsters, the
/// endpoint and seats of the channel's game-server row, K116), or a fake of the tests. Starting
/// places the level's monsters and may take a while, so World calls it off the async threads and
/// never waits for it.
pub trait ChannelStarter: Send + Sync {
    /// Starts channel `key`: its running instance (supervised like every instance), endpoint,
    /// advertised address, seats and list entry.
    ///
    /// # Errors
    /// [`ChannelStartError`]; nothing runs then.
    fn start(&self, key: ChannelKey) -> Result<ChannelOpen, ChannelStartError>;
}

/// Why a channel's instance was not started.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChannelStartError {
    /// No enabled game-server row of this server names the channel: no endpoint is made up (K116).
    #[error("no game-server row of this server serves channel {} of zone {}", .0.channel, .0.zone.0)]
    NoRow(ChannelKey),
    /// The content cannot open the zone or its level, or the instance did not start.
    #[error("{0}")]
    Start(String),
}

/// The text of a panic payload (`panic!` with a literal or a formatted message).
fn panic_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        "non-string panic payload"
    }
}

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

use super::InstanceId;
use std::any::Any;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

/// Report to World that an instance task ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InstanceClosed {
    /// The instance that ended.
    pub id: InstanceId,
    /// Whether it ended by a panic (otherwise it stopped on request or was cancelled).
    pub panicked: bool,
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
    tokio::spawn(async move {
        let panicked = match handle.await {
            Ok(()) => {
                tracing::info!(instance_id = id.0, "instance stopped");
                false
            }
            Err(e) if e.is_panic() => {
                let payload = e.into_panic();
                tracing::error!(
                    instance_id = id.0,
                    panic = panic_message(payload.as_ref()),
                    "instance panicked; closing it and disconnecting its players"
                );
                true
            }
            Err(_) => {
                tracing::info!(instance_id = id.0, "instance task cancelled");
                false
            }
        };
        let closed = InstanceClosed { id, panicked };
        if world.tx.send(closed).await.is_err() {
            // World is gone (process shutdown); nobody is left to disconnect the players.
            tracing::error!(
                instance_id = id.0,
                "world is gone; instance closure not delivered"
            );
        }
    })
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

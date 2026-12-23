//! Bounded outbound queues written from the tick (spec 10 "Outbound direction", R-ARCH-1).
//!
//! The tick never waits for a slow client: a message for a full queue is dropped at once and
//! counted. What a drop means is the caller's decision: on UDP the packet counts as lost and the
//! NAK/resend path recovers it; on TCP a frame cannot be dropped, so the caller treats the
//! connection as a slow consumer and closes it (Tasks 31, 32).

use super::InstanceId;
use super::metrics::OUTBOUND_DROPPED;
use ::metrics::Counter;
use tokio::sync::mpsc::{self, error::TrySendError};

/// What happened to a message handed to a non-blocking queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    /// The message is in the queue.
    Sent,
    /// The queue was full; the message was dropped and counted.
    Full,
    /// The receiver is gone; the message was dropped.
    Closed,
}

/// A bounded outbound queue that the tick writes with `try_send` only.
#[derive(Debug, Clone)]
pub struct Outbound<T> {
    tx: mpsc::Sender<T>,
    dropped: Counter,
}

impl<T> Outbound<T> {
    /// Wraps `tx`; drops are counted in `ro_outbound_dropped_total{instance_id, queue}`.
    /// Called when a connection joins, outside the tick's hot path.
    pub fn new(tx: mpsc::Sender<T>, instance: InstanceId, queue: &'static str) -> Self {
        let dropped = ::metrics::counter!(
            OUTBOUND_DROPPED,
            "instance_id" => instance.0.to_string(),
            "queue" => queue
        );
        Self { tx, dropped }
    }

    /// Queues `msg` without waiting.
    pub fn try_push(&self, msg: T) -> Delivery {
        match self.tx.try_send(msg) {
            Ok(()) => Delivery::Sent,
            Err(TrySendError::Full(_)) => {
                self.dropped.increment(1);
                Delivery::Full
            }
            Err(TrySendError::Closed(_)) => Delivery::Closed,
        }
    }
}

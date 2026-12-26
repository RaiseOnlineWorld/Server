//! How long the server keeps a player waiting (spec 10, limit L2 of Phase 8): from the arrival of a
//! datagram to the moment the answers of its tick have left through the socket.
//!
//! The endpoint sends a mark behind a datagram through the same queues the datagram takes
//! ([`LatencyProbe`]): into the instance's inbound queue, through the tick that serves the datagram, and
//! back behind the tick's own datagrams through the outbound queue. So the number holds the wait in both
//! queues, the wait for the tick and the tick itself. It does not hold the way through the network, nor
//! the write of a zone TCP answer, which goes through the connection's own queue.
//!
//! At most one mark per instance and [`PROBE_INTERVAL`]; a mark that finds a full queue is dropped (the
//! datagrams dropped there are counted by `ro_inbound_dropped_total`).

use super::udp_conn::OutboundDatagram;
use crate::instance::{InstanceHandle, InstanceId, InstanceInput};
use ::metrics::Histogram;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{self, error::TrySendError};

/// `ro_server_latency_seconds{instance_id}`: histogram, arrival of a datagram to the answers sent.
const SERVER_LATENCY: &str = "ro_server_latency_seconds";

/// The time between two marks of one instance: about three ticks at 30 Hz, so 600 a minute (guessed).
const PROBE_INTERVAL: Duration = Duration::from_millis(100);

/// A mark on its way through an instance's tick.
#[derive(Debug)]
pub struct LatencyProbe {
    instance: InstanceId,
    /// When the datagram before it arrived (the endpoint's clock).
    arrived: Instant,
    back: mpsc::Sender<OutboundDatagram>,
}

impl LatencyProbe {
    /// The mark of a datagram for `instance` that arrived at `arrived`; it goes back to `back`.
    pub fn new(
        instance: InstanceId,
        arrived: Instant,
        back: mpsc::Sender<OutboundDatagram>,
    ) -> Self {
        Self {
            instance,
            arrived,
            back,
        }
    }

    /// The tick has queued its datagrams: the mark goes behind them. Never waits (R-ARCH-1); a full
    /// queue drops it.
    pub(crate) fn answer(self) {
        let back = self.back.clone();
        let _ = back.try_send(self.into_mark());
    }

    /// The mark as it goes back.
    pub fn into_mark(self) -> OutboundDatagram {
        OutboundDatagram::LatencyMark {
            instance: self.instance,
            arrived: self.arrived,
        }
    }
}

/// One instance as the endpoint measures it.
#[derive(Debug)]
struct Measured {
    next: Instant,
    latency: Histogram,
}

/// The marks of one UDP endpoint.
#[derive(Debug, Default)]
pub(super) struct Latency {
    instances: HashMap<InstanceId, Measured>,
}

impl Latency {
    /// A datagram that arrived at `arrived` is in the queue of `instance`: a mark follows it when one is
    /// due.
    pub(super) fn follow(
        &mut self,
        instance: &InstanceHandle,
        arrived: Instant,
        back: &mpsc::Sender<OutboundDatagram>,
    ) {
        let measured = self
            .instances
            .entry(instance.id)
            .or_insert_with(|| Measured {
                next: arrived,
                latency: ::metrics::histogram!(
                    SERVER_LATENCY,
                    "instance_id" => instance.id.0.to_string()
                ),
            });
        if arrived < measured.next {
            return;
        }
        measured.next = arrived.checked_add(PROBE_INTERVAL).unwrap_or(arrived);
        let probe = LatencyProbe::new(instance.id, arrived, back.clone());
        let probe = InstanceInput::LatencyProbe(probe);
        if let Err(TrySendError::Closed(_)) = instance.tx.try_send(probe) {
            self.instances.remove(&instance.id);
        }
    }

    /// A mark came back at `now`.
    pub(super) fn record(&self, instance: InstanceId, arrived: Instant, now: Instant) {
        if let Some(measured) = self.instances.get(&instance) {
            measured
                .latency
                .record(now.saturating_duration_since(arrived).as_secs_f64());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handle(capacity: usize) -> (InstanceHandle, mpsc::Receiver<InstanceInput>) {
        let (tx, rx) = mpsc::channel(capacity);
        let handle = InstanceHandle {
            id: InstanceId(3),
            tx,
        };
        (handle, rx)
    }

    #[test]
    fn one_mark_follows_in_an_interval() {
        let (instance, mut inputs) = handle(16);
        let (back, _out) = mpsc::channel(16);
        let mut latency = Latency::default();
        let start = Instant::now();
        // Ten datagrams 30 ms apart: 0, 120 and 240 ms are the first at or after a due time.
        for step in 0..10 {
            latency.follow(&instance, start + Duration::from_millis(30 * step), &back);
        }
        let mut arrived = Vec::new();
        while let Ok(InstanceInput::LatencyProbe(probe)) = inputs.try_recv() {
            arrived.push(probe.arrived.duration_since(start).as_millis());
        }
        assert_eq!(arrived, [0, 120, 240]);
    }

    #[test]
    fn a_mark_is_dropped_by_a_full_queue_and_an_ended_instance_is_forgotten() {
        let (instance, inputs) = handle(1);
        let (back, _out) = mpsc::channel(1);
        let mut latency = Latency::default();
        let start = Instant::now();
        latency.follow(&instance, start, &back);
        latency.follow(&instance, start + PROBE_INTERVAL, &back);
        assert_eq!(inputs.len(), 1);
        assert_eq!(latency.instances.len(), 1);
        drop(inputs);
        latency.follow(&instance, start + PROBE_INTERVAL * 2, &back);
        assert!(latency.instances.is_empty());
    }
}

//! The datagrams over a link's limit ([`EndpointLimits::udp_inbound`](crate::zone::EndpointLimits), Phase 4
//! Task 20).

use std::time::Instant;

use super::{Endpoint, UdpConnector};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::UdpLinkId;

impl<C: UdpConnector> Endpoint<C> {
    /// Whether the link may send `len` bytes more at `now`. A datagram over the limit is dropped before
    /// anything of it is read. The link stays, however long it goes on
    /// ([`UdpInboundLimit`](crate::zone::UdpInboundLimit)): what is over the limit costs only this task.
    pub(super) fn within_limit(&mut self, id: UdpLinkId, len: usize, now: Instant) -> bool {
        let Some(link) = self.links.get_mut(&id) else {
            return true;
        };
        if link.inbound.admit(now, len) {
            return true;
        }
        link.last_seen = now;
        let character = link.state.character();
        self.metrics.dropped_flood.increment(1);
        self.floods.record(
            &Violation {
                kind: ViolationKind::FloodRate,
                severity: Severity::Low,
                context: ViolationContext {
                    character,
                    opcode: None,
                    detail: "more udp datagrams than the limit allows",
                },
            },
            now,
        );
        false
    }
}

//! The datagrams over a link's limit ([`EndpointLimits::udp_inbound`](crate::zone::EndpointLimits), Phase 4
//! Task 20).

use std::time::Instant;

use super::{Endpoint, LinkState, UdpConnector};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::UdpLinkId;

impl<C: UdpConnector> Endpoint<C> {
    /// A datagram over the link's limit was dropped. The link stays, however long it goes on
    /// ([`UdpInboundLimit`](crate::zone::UdpInboundLimit)): what is over the limit costs only this task.
    pub(super) fn on_flood(&mut self, id: UdpLinkId, now: Instant) {
        self.metrics.dropped_flood.increment(1);
        let character = self.links.get(&id).and_then(|link| match &link.state {
            LinkState::Attached { character, .. } | LinkState::Attaching { character, .. } => {
                Some(*character)
            }
            LinkState::Login(_) => None,
        });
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
    }
}

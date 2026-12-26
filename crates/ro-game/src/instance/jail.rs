//! Exile Island in the instance ([`crate::jail`]): what a player there may not do, and the questions to the
//! server's desk. Nothing here waits.

use super::Instance;
use crate::gm::is_full_gm;
use crate::item::Container;
use crate::jail::{self, ASK_GAP, GATE_REACH_CM, JAIL_ZONE, JailAsk, JailDesk, REDEMPTION_SCROLL};
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use jiff::Timestamp;
use ro_util::CharacterId;
use std::collections::HashMap;
use std::time::Instant;

/// The island's desk and who asked it lately; empty in every other zone.
#[derive(Debug, Default)]
pub(super) struct JailState {
    desk: Option<JailDesk>,
    /// When each player last asked at the gate. Old entries go with the next question.
    asked: HashMap<CharacterId, Instant>,
}

impl Instance {
    /// Where this instance asks for the sentences. Before it runs.
    pub fn set_jail_desk(&mut self, desk: JailDesk) {
        self.jail.desk = Some(desk);
    }

    /// Whether this is Exile Island.
    pub(super) fn is_jail(&self) -> bool {
        self.def.zone == JAIL_ZONE
    }

    fn ask_jail(&self, ask: JailAsk) {
        if !self.is_jail() {
            return;
        }
        let Some(desk) = &self.jail.desk else {
            tracing::error!("Exile Island runs without its desk: nobody is let out");
            return;
        };
        if desk.try_send(ask).is_err() {
            tracing::error!(?ask, "jail: the desk is full or closed; question dropped");
        }
    }

    /// The character came in: the time it was away does not count.
    pub(super) fn jail_entered(&self, character: CharacterId, logged_out_at: Option<Timestamp>) {
        self.ask_jail(JailAsk::Entered {
            character,
            logged_out_at,
        });
    }

    /// The client of the character is in the game: it is told how long it stays.
    pub(super) fn jail_ready(&self, character: CharacterId) {
        self.ask_jail(JailAsk::Ready(character));
    }

    /// Whether the player may not leave this zone by its own wish: everybody on the island but a full GM. A
    /// GM's order and the gate are no wish of the player ([`Self::on_jail_escape`]).
    pub(super) fn is_held_in_jail(&self, id: PlayerId) -> bool {
        self.is_jail()
            && self
                .players
                .get(id)
                .is_some_and(|placed| !is_full_gm(placed.player.authority))
    }

    /// `JailEscape(EscapeObje)`: the click on the island's gate. The object is the client's word and is not
    /// looked at: where the player stands decides. The desk looks whether the time is over and lets it out.
    pub(super) fn on_jail_escape(&mut self, id: PlayerId, now: Instant) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let character = player.character;
        let content = &self.session.content;
        let distance = player.unit.position.distance(jail::gate_position(content));
        // A distance that is no number is not within reach either.
        let is_near = distance <= GATE_REACH_CM;
        let problem = if !self.is_jail() {
            Some("a click on the gate of Exile Island in another zone")
        } else if !is_near {
            Some("a click on the gate of Exile Island from afar")
        } else {
            None
        };
        if let Some(detail) = problem {
            // The client looks at the distance itself before it sends this.
            let violation = Violation {
                kind: ViolationKind::UnexpectedMessage,
                severity: Severity::Low,
                context: ViolationContext {
                    character: Some(character),
                    opcode: None,
                    detail,
                },
            };
            self.record_violation(&violation);
            return;
        }
        if player.is_dead() || placed.transfer_pending() {
            return;
        }
        let asked = &mut self.jail.asked;
        asked.retain(|_, at| now.saturating_duration_since(*at) < ASK_GAP);
        if asked.contains_key(&character) {
            return;
        }
        asked.insert(character, now);
        let has_scroll = player
            .inventory
            .iter(Container::Inventory)
            .any(|(_, held)| held.item == REDEMPTION_SCROLL && held.amount > 0);
        if has_scroll {
            self.ask_jail(JailAsk::AtTheGate(character));
        } else {
            self.service_line(id, jail::NO_SCROLL, false);
        }
    }
}

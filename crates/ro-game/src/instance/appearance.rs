//! The appearance requests in the instance (Phase 4 Task 31, [`crate::appearance`]), in the apply
//! phase (R-ARCH-2): the player's display state changes at once; at the end of the phase its mirror goes
//! to its own pawn and to every player that sees it, at the pace of [`crate::appearance::Mirrors`].

use std::time::Instant;

use super::Instance;
use crate::appearance::{AppearanceRpc, Mirror};
use crate::item::ItemCall;
use crate::progression::PawnTarget;
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// An appearance request of the player `id` between ticks, as if its client sent it. Test
    /// support only (a player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn appearance_request(&mut self, id: PlayerId, rpc: &AppearanceRpc) {
        self.on_appearance_rpc(id, rpc);
    }

    /// Apply phase: an appearance request of the player `id`. A refused one changes nothing and is
    /// answered with nothing (logged).
    pub(super) fn on_appearance_rpc(&mut self, id: PlayerId, rpc: &AppearanceRpc) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character = placed.player.character.0;
        let mirror = match placed.player.apply_appearance(rpc) {
            Ok(mirror) => mirror,
            Err(refusal) => {
                tracing::debug!(
                    character_id = character,
                    rpc = rpc.name(),
                    %refusal,
                    "appearance request refused"
                );
                return;
            }
        };
        tracing::debug!(
            character_id = character,
            rpc = rpc.name(),
            "appearance changed"
        );
        if let Some(mirror) = mirror {
            placed.mirrors.want(mirror);
        }
    }

    /// The end of the apply phase at `now`: every mirror that may be shown goes out once.
    pub(super) fn show_appearances(&mut self, now: Instant) {
        let mut due: Vec<(PlayerId, Mirror)> = Vec::new();
        for (id, placed) in &mut self.players {
            let player = &placed.player;
            due.extend(
                placed
                    .mirrors
                    .due(now)
                    .filter(|mirror| player.still_shows(mirror))
                    .map(|mirror| (id, mirror)),
            );
        }
        for (id, mirror) in due {
            self.show_mirror(id, &mirror);
        }
    }

    fn show_mirror(&mut self, id: PlayerId, mirror: &Mirror) {
        let observers = self.observers_of(UnitRef::Player(id));
        self.queue_item_call(
            id,
            ItemCall::Appearance(Box::new(mirror.on(PawnTarget::Own))),
        );
        for viewer in observers.into_iter().filter(|viewer| *viewer != id) {
            let call = mirror.on(PawnTarget::Remote(id));
            self.queue_item_call(viewer, ItemCall::Appearance(Box::new(call)));
        }
    }
}

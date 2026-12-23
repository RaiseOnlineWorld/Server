//! The settings requests of a player ([`crate::options`]) and the items it shows in the chat
//! ([`crate::item::link`]), served in apply (Phase 4 Task 35).

use std::time::Instant;

use ro_protocol::TcpMessage;
use ro_protocol::enums::LocamatifEnum;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;

use super::Instance;
use crate::effect::Effect;
use crate::item::link::{self, Audience};
use crate::options::{AutoLootFilter, OptionCall, OptionRpc};
use crate::progression::PawnTarget;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, ViolationKind};

impl Instance {
    /// A settings request: a filter the options window cannot send is a violation and changes
    /// nothing (R-SEC-3).
    pub(super) fn on_option_rpc(&mut self, id: PlayerId, request: OptionRpc) {
        match request {
            OptionRpc::WalkStyle(style) => {
                self.apply_effect(Effect::ChangeWalkStyle { player: id, style });
            }
            OptionRpc::AutoLoot(sent) => match AutoLootFilter::try_from(sent) {
                Ok(filter) => self.apply_effect(Effect::SetAutoLoot { player: id, filter }),
                Err(error) => {
                    let Some(character) = self.players.get(id).map(|p| p.player.character) else {
                        return;
                    };
                    tracing::debug!(character_id = character.0, %error, "auto-loot filter refused");
                    self.record_client_violation(
                        id,
                        ViolationKind::MalformedPacket,
                        Severity::Medium,
                        "auto-loot filter refused",
                    );
                }
            },
        }
    }

    /// Apply of [`Effect::SetAutoLoot`]: the filter is kept and answered.
    pub(super) fn set_auto_loot(&mut self, id: PlayerId, filter: AutoLootFilter) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.auto_loot.set(filter);
        let answer = placed.player.auto_loot.filter().result();
        if let Some(session) = self.udp_session_mut(id) {
            session.queue_option_call(OptionCall::AutoLoot(answer));
        }
    }

    /// Apply of [`Effect::ChangeWalkStyle`]: the style waits for [`Self::show_walk_styles`]. A player
    /// that asks far more often than a hand can is a violation; its last style still counts.
    pub(super) fn change_walk_style(&mut self, id: PlayerId, style: LocamatifEnum) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if placed.walk_styles.ask(style) {
            self.record_client_violation(
                id,
                ViolationKind::FloodRate,
                Severity::Medium,
                "walk style requests far faster than a hand",
            );
        }
    }

    /// The end of the apply phase at `now`: every walk style that may be shown goes out once
    /// ([`crate::options::WalkStyles`]).
    pub(super) fn show_walk_styles(&mut self, now: Instant) {
        let due: Vec<(PlayerId, LocamatifEnum)> = self
            .players
            .iter_mut()
            .filter_map(|(id, placed)| placed.walk_styles.due(now).map(|style| (id, style)))
            .collect();
        for (id, style) in due {
            self.show_walk_style(id, style);
        }
    }

    /// `MultiChangeLocamatif` on the player's pawn for its owner and every observer.
    fn show_walk_style(&mut self, id: PlayerId, style: LocamatifEnum) {
        let cast = pawn::MultiChangeLocamatifParams {
            type_value: Some(style),
        };
        let observers = self.observers_of(UnitRef::Player(id));
        let targets = std::iter::once((id, PawnTarget::Own))
            .chain(observers.into_iter().map(|o| (o, PawnTarget::Remote(id))));
        for (viewer, on) in targets {
            if let Some(session) = self.udp_session_mut(viewer) {
                session.queue_option_call(OptionCall::WalkStyle(on, cast.clone()));
            }
        }
    }

    /// `Server_UserItemShowWithRegion`: the record of the held item to the players of the channel.
    pub(super) fn show_item_link(
        &mut self,
        id: PlayerId,
        asked: &social::ServerUserItemShowWithRegionParams,
    ) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        let left = placed
            .last_item_link_at
            .map(|at| link::INTERVAL.saturating_sub(now.saturating_duration_since(at)))
            .filter(|left| !left.is_zero());
        let (audience, record) = match placed.player.item_link(asked) {
            Ok(shown) => shown,
            Err(refusal) => {
                tracing::debug!(character_id, ?refusal, "item not shown");
                return;
            }
        };
        if let Some(left) = left {
            self.service_line(id, &link::too_soon_text(left), false);
            return;
        }
        placed.last_item_link_at = Some(now);
        let viewers: Vec<PlayerId> = match audience {
            Audience::Nearby => std::iter::once(id)
                .chain(self.observers_of(UnitRef::Player(id)))
                .collect(),
            Audience::Instance => self.players.iter().map(|(viewer, _)| viewer).collect(),
        };
        for viewer in viewers {
            self.queue_tcp(viewer, TcpMessage::ChatItemLink(record.clone()));
        }
    }
}

//! The professions in the instance (Phase 4 Task 32, [`crate::craft`]; apply phase): the requests, the
//! Exchange of a craft or a dismantling, and what follows its answer.

use std::sync::Arc;

use jiff::Timestamp;
use ro_content::ChannelRule;
use ro_protocol::enums::CraftSytemType;
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;

use super::Instance;
use crate::buff::BuffType;
use crate::craft::dismantle::{self, DismantleNotice, DismantleRefusal};
use crate::craft::exchange::{self, CraftNotice, CraftRefusal};
use crate::craft::grandmaster::grand_master_level;
use crate::craft::wire::{CraftCall, craft_result, craft_status, dismantle_result};
use crate::effect::Effect;
use crate::gm::is_full_gm;
use crate::item::service::{asset_path, may_act};
use crate::item::{ItemCall, TxnNotice};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

impl Instance {
    pub(super) fn craft_call(&mut self, id: PlayerId, call: CraftCall) {
        self.queue_item_call(id, ItemCall::Craft(Box::new(call)));
    }

    /// A buff of `kind` started or ended on `unit`: for a crafting speed potion the player's client is told
    /// the process speed byte, 100 + the potion's percent at its start and 100 at its end
    /// (`Client_CraftingProcessSpeedChange`, `+0xACA`, K269 RE; that the potion is its cause is `guessed`).
    pub(super) fn tell_process_speed(&mut self, unit: UnitRef, kind: BuffType) {
        if kind != BuffType::CRAFTING_SPEED {
            return;
        }
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let speed = placed.player.crafting_process_speed(self.content());
        let call = pawn::ClientCraftingProcessSpeedChangeParams {
            speed_value: Some(speed),
        };
        self.craft_call(id, CraftCall::ProcessSpeed(call));
    }

    /// The rules of this channel; none while its row is off.
    pub(super) fn channel_rule(&self) -> ChannelRule {
        self.content()
            .channel_rules
            .rule(self.def.zone, self.def.channel)
            .filter(|rule| rule.is_row_enable)
            .copied()
            .unwrap_or_default()
    }

    /// Records the violation of a refused profession request, if it is one (R-SEC-3).
    pub(super) fn record_profession_refusal(
        &mut self,
        id: PlayerId,
        violation: Option<(ViolationKind, Severity)>,
        detail: &'static str,
    ) {
        let character = self.players.get(id).map(|placed| placed.player.character);
        if let Some((kind, severity)) = violation {
            self.apply_effect(Effect::Violation(Violation {
                kind,
                severity,
                context: ViolationContext {
                    character,
                    opcode: None,
                    detail,
                },
            }));
        }
    }

    /// `Server_CraftingStart` and `Server_CraftingCancel`.
    pub(super) fn on_crafting(&mut self, id: PlayerId, starts: bool) {
        let started_at = starts.then(|| self.unix_s());
        if let Some(placed) = self.players.get_mut(id) {
            placed.player.professions.set_started_at(started_at);
            self.craft_call(id, craft_status(starts));
        }
    }

    /// `Server_RunCraftingExchange`.
    pub(super) fn on_craft_exchange(&mut self, id: PlayerId, recipe: Option<&ObjectRef>) {
        let content = Arc::clone(&self.session.content);
        let now = Timestamp::from_second(self.unix_s()).unwrap_or(Timestamp::UNIX_EPOCH);
        let is_disabled = self.channel_rule().is_crafting_disabled;
        // The list this server's crafting windows show (G-P8-63, N-4).
        let list = self.session.server.recipe_list();
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        let planned = recipe
            .and_then(asset_path)
            .and_then(|asset| content.professions.offered(&asset, list))
            .ok_or(CraftRefusal::UnknownRecipe)
            .and_then(|recipe| {
                if is_disabled {
                    return Err(CraftRefusal::Disabled);
                }
                if placed.helper_run.is_some() {
                    return Err(CraftRefusal::AssistantRuns);
                }
                if !may_act(placed, self.tick_at) {
                    return Err(CraftRefusal::Busy);
                }
                exchange::plan(placed, recipe, &content, now, || self.rng.next_u32())
            });
        match planned {
            Ok((txn, notice)) => {
                // The start is used up and the cooldown runs from here ([`crate::craft`]).
                if let Some(placed) = self.players.get_mut(id) {
                    let professions = &mut placed.player.professions;
                    professions.set_started_at(None);
                    if let Some((kind, ends_at)) = notice.cooldown {
                        professions.set_cooldown(kind, Some(ends_at));
                    }
                }
                self.start_noticed_txn(id, txn, TxnNotice::Crafted(Box::new(notice)));
            }
            Err(refusal) => {
                tracing::debug!(character_id, ?refusal, "craft refused");
                self.record_profession_refusal(id, refusal.violation(), "craft request");
                if let Some(code) = refusal.code() {
                    self.craft_call(id, craft_result(code, &[], &content));
                }
            }
        }
    }

    /// The Exchange of a craft was committed, after its item and gold records: the cooldown, the
    /// experience given up, the experience gained, the result, in the body's order; then a save.
    pub(super) fn crafted(&mut self, id: PlayerId, notice: &CraftNotice) {
        let content = Arc::clone(&self.session.content);
        if let Some((kind, _)) = notice.cooldown
            && let Some(placed) = self.players.get(id)
        {
            let call = placed.player.profession_cooldown(kind);
            self.craft_call(id, call);
        }
        let lost = notice
            .lost
            .map(|(kind, lost)| (kind, lost.saturating_neg()));
        for (kind, change) in lost.into_iter().chain(notice.gained) {
            self.profession_changed(id, kind, change);
        }
        self.craft_call(id, craft_result(exchange::DONE, &notice.given, &content));
        self.save_progression(id);
    }

    /// The Exchange of a craft was refused: nothing was taken, so its cooldown is taken back.
    pub(super) fn craft_failed(&mut self, id: PlayerId, notice: &CraftNotice) {
        if let Some((kind, _)) = notice.cooldown
            && let Some(placed) = self.players.get_mut(id)
        {
            placed
                .player
                .professions
                .set_cooldown(kind, notice.cooldown_before);
        }
        let content = Arc::clone(&self.session.content);
        if let Some(code) = CraftRefusal::ExchangeFailed.code() {
            self.craft_call(id, craft_result(code, &[], &content));
        }
    }

    /// Changes the experience of `kind` by `change` and tells it. A changed grand master level (the lowest
    /// crafting level, [`grand_master_level`]) changes the title's bonuses: the recalc follows.
    pub(super) fn profession_changed(&mut self, id: PlayerId, kind: CraftSytemType, change: i64) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let grade_before = grand_master_level(&player.professions, &content);
        if player.professions.change_experience(kind, change).is_none() {
            return;
        }
        let call = player.profession_experience(kind, change);
        let grade_moved = grand_master_level(&player.professions, &content) != grade_before;
        self.craft_call(id, call);
        if grade_moved && let Some(stats) = self.refresh_player_stats(id) {
            self.push_progression_stats(id, stats);
        }
    }

    /// `Server_CraftingXPManupulation`: a full GM changes its own experience.
    pub(super) fn on_craft_experience(
        &mut self,
        id: PlayerId,
        params: &social::ServerCraftingXpManupulationParams,
    ) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        if !is_full_gm(player.authority) {
            let character = player.character;
            self.apply_effect(Effect::Violation(Violation {
                kind: ViolationKind::UnauthorizedGm,
                severity: Severity::Medium,
                context: ViolationContext {
                    character: Some(character),
                    opcode: None,
                    detail: "profession experience request of an account that is no full GM",
                },
            }));
            return;
        }
        let kind = params.c_type.unwrap_or(CraftSytemType::None);
        let amount = params.xp_amount.unwrap_or(0);
        tracing::info!(
            character_id = player.character.0,
            profession = ?kind,
            amount,
            operation = params.manupulation_type,
            "profession experience changed by a gm"
        );
        match i64::from(params.manupulation_type.unwrap_or(0)) {
            facts::UDP_CRAFTING_XP_MANIPULATION_SET => {
                if player.professions.set_experience(kind, amount).is_some() {
                    let call = player.profession_experience(kind, 0);
                    self.craft_call(id, call);
                }
            }
            facts::UDP_CRAFTING_XP_MANIPULATION_CHANGE if amount != 0 => {
                self.profession_changed(id, kind, amount);
            }
            _ => {}
        }
    }

    /// `Server_RunDismantle`.
    pub(super) fn on_dismantle(&mut self, id: PlayerId, params: &social::ServerRunDismantleParams) {
        let content = Arc::clone(&self.session.content);
        let now = Timestamp::from_second(self.unix_s()).unwrap_or(Timestamp::UNIX_EPOCH);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let rule = params
            .dismantle_asset
            .as_ref()
            .and_then(asset_path)
            .and_then(|asset| content.professions.dismantle_rule(&asset));
        let planned = if may_act(placed, self.tick_at) {
            dismantle::plan(placed, params, rule, &content, now, || self.rng.next_u32())
        } else {
            Err(DismantleRefusal::Busy)
        };
        match planned {
            Ok((txn, notice)) => {
                self.start_noticed_txn(id, txn, TxnNotice::Dismantled(Box::new(notice)));
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    ?refusal,
                    "dismantling refused"
                );
                self.record_profession_refusal(id, refusal.violation(), "dismantle request");
                self.craft_call(id, dismantle_result(refusal.code(), None));
            }
        }
    }
}

/// The answer of a carried-out dismantling.
pub(crate) fn dismantled(notice: &DismantleNotice) -> ItemCall {
    ItemCall::Craft(Box::new(dismantle_result(
        dismantle::DONE,
        Some(&notice.reward),
    )))
}

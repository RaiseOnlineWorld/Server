//! The mount race in the instance (K390 (3), [`crate::event::mount_race::racing`]): the accepted moves of the
//! members of a room go to its module once a tick, each with the speed the movement check judged it with (the
//! rider's own mount: the race gives none, RE g1-mr), and the ranking goes out as `ClientUpdateRaceRank`.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use rand::RngExt;
use ro_content::event::config::EventConfig;
use ro_protocol::enums::{EGiveItemType, EGoldLossType};
use ro_util::{CharacterId, ItemId};

use super::{Events, Running};
use crate::event::mount_race::RaceStep;
use crate::event::notice::EventCall;
use crate::instance::Instance;
use crate::item::{
    Counterpart, EconomyReason, Exchange, NewItem, Receive, TxnAction, TxnId, TxnLimits, TxnNotice,
    TxnRequest, plan,
};
use crate::unit::PlayerId;
use crate::violation::{Severity, ViolationKind};

impl Events {
    /// An accepted move of `character` from `from` to `to` at `now`, kept for the next pass while a run is here.
    pub(super) fn note_step(
        &mut self,
        character: CharacterId,
        (from, to): (Vec3, Vec3),
        speed_cm_per_s: Option<f32>,
        now: Instant,
    ) {
        if self.runs.is_empty() {
            self.last_step.remove(&character);
            return;
        }
        let began = self.last_step.insert(character, now).unwrap_or(now);
        self.steps.push((
            character,
            RaceStep {
                from,
                to,
                began,
                ended: now,
                speed_cm_per_s,
            },
        ));
    }
}

impl Instance {
    /// Apply phase: player `id` moved by its client from `from` to `to`; a member of a room tells its run.
    pub(in crate::instance) fn note_race_step(&mut self, id: PlayerId, from: Vec3, to: Vec3) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.player.room.is_none() || from == to {
            return;
        }
        let character = placed.player.character;
        // The speed the movement check judges the rider with: its own mount, its sets' bonus, its buffs.
        let effective = placed.player.unit.speed.effective();
        let speed = effective.unwired.is_none().then_some(effective.cm_per_s);
        let now = self.tick_at;
        self.events.note_step(character, (from, to), speed, now);
    }

    /// The moves of this tick, to every run's module in order.
    pub(super) fn take_race_steps(&mut self, events: &mut Events, now: Instant) {
        let steps = std::mem::take(&mut events.steps);
        if steps.is_empty() {
            return;
        }
        for running in &mut events.runs {
            if !running.run.state().is_running() {
                continue;
            }
            for (character, step) in &steps {
                let Some(module) = &mut running.module else {
                    break;
                };
                let actions = module.on_player_step(&running.run, *character, step);
                self.take_actions(running, actions, now);
            }
        }
    }

    /// `ClientUpdateRaceRank` to every member when the module has a new order.
    pub(super) fn send_race_rank(&mut self, running: &mut Running, now: Instant) {
        let Some(riders) = running
            .module
            .as_mut()
            .and_then(|module| module.race_rank_due(&running.run, now))
        else {
            return;
        };
        self.tell_run(&running.run, &EventCall::race_rank(&riders));
    }

    /// A rider reached the finish sooner than its own mount allows (R-SEC-3).
    pub(super) fn race_too_fast(&mut self, character: CharacterId) {
        let Some(id) = self.by_character.get(&character).copied() else {
            return;
        };
        self.record_client_violation(
            id,
            ViolationKind::SpeedExceeded,
            Severity::High,
            "mount race finish sooner than the own mount allows",
        );
    }

    /// `character` took the check point `gift_box` of its race: one of the check point's items at random, into the
    /// bag in an item transaction of its own. One that does not fit is not given (guessed: a full bag misses the
    /// gift, as a spin of the wheel is refused).
    pub(super) fn race_gift(&mut self, running: &Running, character: CharacterId, gift_box: u16) {
        let EventConfig::MountRace(config) = &running.run.setup().config else {
            return;
        };
        if config.gift_items.is_empty() {
            return;
        }
        let rolled = self.rng.random_range(0..config.gift_items.len());
        let Some(item) = config.gift_items.get(rolled).copied().map(ItemId) else {
            return;
        };
        let Some(id) = self.by_character.get(&character).copied() else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let duration = content.items.get(item).map_or(0, |def| def.item.duration);
        let request = TxnRequest {
            id: TxnId::DRAFT,
            character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(NewItem::plain(item, 1, duration))],
                give: Vec::new(),
                gold_delta: 0,
                reason: EconomyReason::Reward {
                    gain: EGiveItemType::EventReward,
                    gold: EGoldLossType::EventReward,
                },
                counterpart: Counterpart::None,
            }),
        };
        let limits = TxnLimits::for_player(player, cap);
        let txn = match plan(
            &player.inventory,
            player.gold,
            &content.items,
            &limits,
            request,
        ) {
            Ok(txn) => txn,
            Err(error) => {
                tracing::info!(
                    character_id = character.0,
                    gift_box,
                    %error,
                    "a check point gift does not fit; nothing given"
                );
                return;
            }
        };
        let is_started = self.start_noticed_txn(id, txn, TxnNotice::Changed);
        tracing::info!(
            character_id = character.0,
            gift_box,
            item_id = item.0,
            is_started,
            "check point gift"
        );
    }
}

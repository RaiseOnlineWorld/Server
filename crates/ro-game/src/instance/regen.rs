//! Regeneration and posture in the instance (plan Phase 3 Task 29; [`crate::regen`],
//! [`crate::posture`]).
//!
//! - **Compute** ([`Instance::compute_regen`]): every unit whose regeneration clock is due proposes
//!   one [`Effect::Regenerate`]: a player the port of `HPTimeChange` on its unit and inputs, its
//!   stream A's draws replayed by an [`Effect::ReplayStreams`] before it; a monster its observed
//!   tick. A unit that regenerates nothing (dead, full, another stance) still proposes the effect:
//!   the client stamps its tick before it looks at the unit (`fpl` §4.1). The pass runs first in the
//!   compute phase, so these effects are the first of the apply pass and meet the state they were
//!   computed from.
//! - **Apply** ([`Instance::regenerate`]): the clock restarts one interval on, then a living unit's
//!   two calls in the body's order. The HP goes through Task 24's HP change without a source (the
//!   200,000 cap, the undead inversion, the clamp to the effective maximum); the owner gets its own
//!   s2c 0x08/0x00 alone, as captured (no s2c 0x15/0x02, `official-session-mining.md` §7). The MP is
//!   `MSpChange` (`0x14577C690`): clamped to `0 ..= MaxMana`, s2c 0x08/0x01 when it changed. A
//!   monster's HP reaches its observers through its replicated `hp` (Task 20; the captured carrier).
//! - **Posture** ([`Instance::set_posture`]): the change judged again and written by
//!   [`posture::write`]; a sit restarts the regeneration clock and is echoed (s2c 0x18 flag 2).

use std::time::Instant;

use ro_protocol::TcpMessage;
use ro_protocol::enums::PlayerResHpType;

use super::Instance;
use crate::combat::CombatSettings;
use crate::combat::attack::fields_of;
use crate::combat::hp_change::{self, DamageKind};
use crate::effect::Effect;
use crate::posture::{self, Posture};
use crate::random_stream::UnitStreams;
use crate::regen::{self, LowHpOutcome, RegenInputs, RegenOrder, RegenSettings};
use crate::unit::{PlayerId, Unit, UnitRef};

/// Whether `unit`'s regeneration tick is due at `now`.
fn due(unit: &Unit, now: Instant) -> bool {
    unit.next_regen_at.is_some_and(|at| at <= now)
}

impl Instance {
    /// The regeneration settings of the content and the server's snow-war mode.
    pub(super) fn regen_settings(&self) -> RegenSettings {
        RegenSettings::new(
            &self.session.content.mechanics,
            self.session.events.snow_war,
        )
    }

    /// Starts the regeneration clock of `unit` at `now`: its first tick one interval later (a
    /// player's at its entry, a monster's at its spawn). Apply phase (or test support) only.
    pub(super) fn start_regen_clock(&mut self, unit: UnitRef, now: Instant) {
        let settings = self.regen_settings();
        let interval = match unit {
            UnitRef::Player(_) => settings.interval,
            UnitRef::Npc(_) => settings.monster_interval,
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                return;
            }
        };
        if let Some(u) = self.unit_mut(unit) {
            u.next_regen_at = now.checked_add(interval);
        }
    }

    /// Compute phase: the regeneration ticks due at `now` (module documentation).
    pub(super) fn compute_regen(&self, now: Instant, out: &mut Vec<Effect>) {
        let settings = self.regen_settings();
        // The triggers' stamps are Unix seconds, as in the body: 0 can then mean "not under".
        let now_s = i32::try_from(self.unix_s()).unwrap_or(i32::MAX);
        for (id, placed) in &self.players {
            let player = &placed.player;
            let unit = &player.unit;
            if !due(unit, now) {
                continue;
            }
            let me = UnitRef::Player(id);
            let mut inputs = RegenInputs::of_player(player);
            // Phase 4 Task 38c: `Energy Regeneration`, `Awe` and `Pray` (kind 172).
            inputs.mana_rec_percent = inputs.mana_rec_percent.saturating_add(
                crate::buff::entry::mana_regeneration_percent(
                    &unit.buffs,
                    &self.session.content.magic,
                ),
            );
            let mut stream = unit.streams.a;
            let tick =
                regen::tick(unit, &inputs, &mut stream, now_s, &settings).unwrap_or_else(|error| {
                    tracing::warn!(
                        character_id = player.character.0,
                        %error,
                        "regeneration tick outside the body's domain: nothing regenerated"
                    );
                    None
                });
            if stream != unit.streams.a {
                out.push(Effect::ReplayStreams {
                    unit: me,
                    before: unit.streams,
                    after: UnitStreams {
                        a: stream,
                        b: unit.streams.b,
                    },
                });
            }
            let (hp, mp, order) = tick.map_or((0, 0, RegenOrder::ManaFirst), |tick| {
                if !tick.triggers.is_empty() {
                    out.push(Effect::LowHpTriggers {
                        player: id,
                        outcome: tick.triggers,
                    });
                }
                (tick.hp, tick.mp, tick.order)
            });
            out.push(Effect::Regenerate {
                unit: me,
                hp,
                mp,
                order,
            });
        }
        for (key, npc) in self.npcs.iter() {
            if !due(&npc.unit, now) {
                continue;
            }
            let hp = regen::monster_tick(&npc.unit, &settings).unwrap_or_else(|error| {
                tracing::warn!(npc_id = npc.template.0, %error, "monster regeneration outside i32");
                0
            });
            out.push(Effect::Regenerate {
                unit: UnitRef::Npc(key),
                hp,
                mp: 0,
                order: RegenOrder::HealthFirst,
            });
        }
    }

    /// Apply of [`Effect::Regenerate`] (module documentation).
    pub(super) fn regenerate(&mut self, unit: UnitRef, hp: i32, mp: i32, order: RegenOrder) {
        self.start_regen_clock(unit, self.tick_at);
        if !self.alive(unit) {
            return;
        }
        match order {
            RegenOrder::HealthFirst => {
                self.regen_health(unit, hp);
                self.regen_mana(unit, mp);
            }
            RegenOrder::ManaFirst => {
                self.regen_mana(unit, mp);
                self.regen_health(unit, hp);
            }
        }
    }

    /// Keeps the low-HP stamps of `unit` over an HP change that has an attacker, the unit itself
    /// included (`HpChange` `0x1457A61B0`, [`crate::regen::LowHpStamps`]); nothing for an NPC.
    pub(super) fn stamp_low_hp(&mut self, unit: UnitRef, before: i32, after: i32) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let now_s = i32::try_from(self.unix_s()).unwrap_or(i32::MAX);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let level = u8::try_from(player.level.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX);
        player.unit.combat.low_hp.on_hp_change(
            (u8::from(player.class), level),
            player.unit.max_health,
            (before, after),
            now_s,
        );
    }

    /// Apply of [`Effect::LowHpTriggers`]: the stamps of the attempts and of the triggers that fired, and
    /// the heal of the 20 % trigger (`HpChange(u, value, attacker = u)`, so the under-N % stamps see it
    /// first). A fired skill is logged only: `ExecuteSkill` on the unit itself was not read (gap list,
    /// G-P3-130); the effect of the one skill any set row names (30028744, direct type 51) is built
    /// since K323 ([`crate::magic::type3::DIRECT_PERCENT_OF_MAXIMUM_HP`]).
    pub(super) fn low_hp_triggered(&mut self, id: PlayerId, outcome: LowHpOutcome) {
        let me = UnitRef::Player(id);
        if !self.alive(me) {
            return;
        }
        if let Some(heal) = outcome.heal {
            self.apply_hp(Some(me), me, heal, DamageKind::Regeneration);
        }
        for skill in [outcome.skill_20, outcome.skill_10]
            .into_iter()
            .flatten()
            .filter(|_| !regen::casts_skill())
        {
            tracing::debug!(
                ?me,
                magic_id = skill,
                "unwired: the skill of a low-hp set-item trigger (G-P3-130)"
            );
        }
        if let Some(unit) = self.unit_mut(me) {
            unit.combat.low_hp.triggered(&outcome);
        }
    }

    /// `HpChange(u, amount)` of a tick: Task 24's HP change without a source; a player's own
    /// s2c 0x08/0x00 when its HP changed; the death of an undead unit the "healing" killed.
    fn regen_health(&mut self, unit: UnitRef, amount: i32) {
        if amount == 0 {
            return;
        }
        let settings = CombatSettings::from_mechanics(&self.session.content.mechanics);
        let Some(fields) = fields_of(&self.view(), unit) else {
            return;
        };
        let Some(mut stream) = self.unit(unit).map(|u| u.streams.a) else {
            return;
        };
        let outcome = match hp_change::apply_damage(
            &fields,
            amount,
            None,
            DamageKind::Regeneration,
            &mut stream,
            &settings,
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                tracing::warn!(?unit, %error, "regenerated hp outside the body's domain: skipped");
                return;
            }
        };
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        u.health = outcome.hp_after;
        u.mana = outcome.mana_after;
        u.streams.a = stream;
        if outcome.notify
            && let UnitRef::Player(id) = unit
        {
            self.send_own_health(id);
        }
        if outcome.dies {
            self.apply_effect(Effect::Kill { unit, killer: None });
        }
    }

    /// `MSpChange(u, amount)` (`0x14577C690`): nothing for 0; the MP clamped to `0 ..= MaxMana`; a
    /// player's own s2c 0x08/0x01 when it changed.
    fn regen_mana(&mut self, unit: UnitRef, amount: i32) {
        if amount == 0 {
            return;
        }
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let before = u.mana;
        let sum = before.saturating_add(amount);
        u.mana = if sum < 0 { 0 } else { sum.min(u.max_mana) };
        if u.mana != before
            && let UnitRef::Player(id) = unit
        {
            match self.players.get(id).map(|p| p.player.mana_update()) {
                Some(Ok(update)) => self.queue_tcp(id, TcpMessage::PartyMemberMpUpdate(update)),
                Some(Err(error)) => tracing::error!(%error, "own mp record could not be written"),
                None => {}
            }
        }
    }

    /// s2c 0x08/0x00 of the player's own HP now.
    fn send_own_health(&mut self, id: PlayerId) {
        match self.players.get(id).map(|p| p.player.health_update()) {
            Some(Ok(update)) => self.queue_tcp(id, TcpMessage::PartyMemberHpUpdate(update)),
            Some(Err(error)) => tracing::error!(%error, "own hp record could not be written"),
            None => {}
        }
    }

    /// End of an apply pass: s2c 0x18 with flag 2 for every sit of the pass whose player still sits. A
    /// sit that a hit, a teleport or a death ended in the same pass is told to nobody: the flag would
    /// play the sit animation, and the replicated stance, which ends it, did not change.
    pub(super) fn tell_sits(&mut self) {
        for id in std::mem::take(&mut self.sat_down) {
            let sits = self
                .players
                .get(id)
                .is_some_and(|p| p.player.activity.posture == PlayerResHpType::PlayerUserSitdown);
            if sits {
                self.echo_state_flag(id, posture::SIT_FLAG);
            }
        }
    }

    /// Apply of [`Effect::SetPosture`]: a sit of a living player that is neither gathering nor mounted and
    /// stands (the request judged again), which restarts its regeneration clock and is echoed as s2c 0x18
    /// flag 2 to the player and its observers; a stand-up of a sitting or gathering player (its echo is the
    /// request's own effect, [`posture::stand_up_request`]). Anything else changes nothing and sends
    /// nothing.
    pub(super) fn set_posture(&mut self, id: PlayerId, wanted: Posture) {
        let restart = self.tick_at.checked_add(self.regen_settings().interval);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        match wanted {
            Posture::Sitting => {
                if let Err(refusal) = posture::check(player) {
                    tracing::debug!(
                        character_id = player.character.0,
                        detail = refusal.detail(),
                        "sit dropped in apply"
                    );
                    return;
                }
                if player.activity.posture == PlayerResHpType::PlayerUserSitdown {
                    return;
                }
                posture::write(player, PlayerResHpType::PlayerUserSitdown);
                player.unit.next_regen_at = restart;
                tracing::debug!(character_id = player.character.0, "sat down");
                // The captured answer of a sit that took place (fix round 1, m-1), told at the end of
                // the apply pass, if it still sits then (Phase 4 Task 23 fix round, review I-2).
                self.sat_down.push(id);
            }
            Posture::Standing => {
                let character = player.character;
                if self.stand_up(id) {
                    tracing::debug!(character_id = character.0, "stood up");
                }
            }
        }
    }

    /// Stands player `id` up (apply phase, [`posture::stand_up`]). Whether its stance changed.
    pub(super) fn stand_up(&mut self, id: PlayerId) -> bool {
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let before = placed.player.activity.posture;
        let stood = posture::stand_up(&mut placed.player);
        self.stance_changed(id, before);
        stood
    }

    /// The recalc after player `id` left the stance `before` (apply phase): a shield counts for nothing in
    /// a gathering stance ([`crate::player::stats::usable_refusal`]), so the values change when one begins
    /// or ends.
    pub(super) fn stance_changed(&mut self, id: PlayerId, before: PlayerResHpType) {
        let gathers = self
            .players
            .get(id)
            .is_some_and(|placed| posture::is_gathering(placed.player.activity.posture));
        if gathers == posture::is_gathering(before) {
            return;
        }
        if let Some(change) = self.refresh_player_stats(id).filter(|change| change.any) {
            self.push_progression_stats(id, change);
        }
    }
}

//! The apply side of buffs (plan Phase 3 Task 28, [`crate::buff`]) and its compute pass: every
//! change of a unit's buff set happens here, in the apply phase (R-ARCH-2).
//!
//! - **Expiry** ([`Instance::compute_buffs`]): the compute pass compares each entry's `ends_at` with
//!   the tick's clock and proposes [`Effect::RemoveBuff`] of that entry; there is no timer object. A
//!   unit without buffs and without a freeze costs one test. The official buff ends came 0.05–0.63 s
//!   after the `Duration` (registered); the pass runs every tick. A landing of the same tick is
//!   computed earlier and applied first, so apply ends only the entry the pass saw, and only when it
//!   is still due (review I-4).
//! - **Apply** ([`Instance::apply_buff`]): the entry, the freeze slot of a stun, the speed slot's
//!   fold, the recalc with the clamp of a lowered maximum in the same tick (Review Focus 5), then the
//!   records: a player's s2c 0x13/0x02 (every captured landing of a buff carries one, `Sprint`'s
//!   included), the HP record of a maximum-HP buff, the s2c 0x23 to the unit and its observers.
//! - **End** ([`Instance::remove_buff`]): the entry's exact amounts go; a player hears s2c 0x13/0x02
//!   when a value moved, s2c 0x11 and, for a speed buff, s2c 0x08/0x03 (the captured order: 0x11,
//!   then 0x08/0x03 in one frame). A speed removal resets the slot and clears the freeze slot like
//!   the client (its movement only): the action lock of a stun is its entry
//!   ([`crate::unit::Unit::is_frozen`], review I-1), and the player's own cancel of a speed buff is
//!   ignored while a slow, a stun or a freeze runs.
//! - **A ride** sets the run speed buff aside ([`Instance::set_speed_aside`],
//!   [`Instance::give_speed_back`]; Phase 4 Task 13).
//! - **Death** removes every buff and the freeze (observed: the dead Priest's five buffs ended in
//!   its death frame, `official-session-mining.md` §9; HDKO keeps saved buffs, which Rise's
//!   observation does not show).
//! - **Saved buffs** are replayed once the client of an entering player is ready and the player
//!   lives ([`crate::buff::saved`], K158), without the landing's heal; then the HP the entry's clamp
//!   took off comes back up to the restored maximum (review I-3). A death before the replay ends
//!   them like the running buffs (review m-A).
//! - **Observers** that start to see a buffed unit get its entries' s2c 0x23 with the time left
//!   ([`BuffObservers`]).
//! - **`TP Block`** (kind 218) on a player: its landing pushes `Client_TeleportBlockStatusRep(true)` on the
//!   player's pawn and its end `(false)` (`Instance::push_teleport_block`, P9-152). The client's buff path
//!   clears the same flag (`m_bBlockTeleportSkillsUsage`) at the kind's end; the RPC is the server's direct
//!   write of it (RE `docs/phase-9/re-p9-152-teleport-block.md`). That the official server sends it with the
//!   buff is `guessed`: no capture holds a call. A teleport punishment (kind 9 or 24) pushes the same flag at
//!   its start and end (K365 (4), `instance/punished.rs`); while one holds, the buff's landing and end push
//!   nothing.

use std::time::Instant;

use ro_content::{MagicEffect, MagicId};
use ro_protocol::rpcs::modular_player_character_c as pawn;

use super::Instance;
use super::visibility::AppearSink;
use crate::buff::plan::{self, Source, Victim};
use crate::buff::speed::FreezeClamp;
use crate::buff::{Buff, BuffChange, BuffEnd, BuffType, records};
use crate::effect::Effect;
use crate::item::wire::ItemCall;
use crate::magic::debuff::BLIND_IMMUNITY;
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Compute: the buffs and freezes that end at `now`, and the saved buffs of a player whose client
    /// is ready.
    pub(super) fn compute_buffs(&self, now: Instant, out: &mut Vec<Effect>) {
        let units = self
            .players
            .iter()
            .map(|(id, p)| (UnitRef::Player(id), &p.player.unit))
            .chain(
                self.npcs
                    .iter()
                    .map(|(key, n)| (UnitRef::Npc(key), &n.unit)),
            );
        for (unit, u) in units {
            if u.buffs.is_empty() && u.speed.freeze.is_none() {
                continue;
            }
            for buff in u.buffs.due(now) {
                out.push(Effect::RemoveBuff {
                    unit,
                    kind: buff.kind,
                    magic: buff.magic,
                    reason: BuffEnd::Expired,
                });
            }
            if u.speed.freeze.is_some_and(|f| f.until <= now) {
                out.push(Effect::EndFreeze { unit });
            }
        }
        for (id, placed) in &self.players {
            if placed.player.restore.is_empty() {
                continue;
            }
            if self.interest.is_some() && !placed.interest.ready {
                continue;
            }
            if matches!(placed.player.unit.life, crate::unit::Life::Dead { .. })
                || placed.player.unit.health <= 0
            {
                // A player that enters dead (Task 26: saved at 0 HP) keeps them until it lives; a
                // death after the entry ends them (`buffs_on_death`).
                continue;
            }
            self.restore_effects(id, now, out);
            out.push(Effect::BuffsRestored { player: id });
        }
    }

    /// The replay of the saved buffs of player `id` (`magst` §4.4, K158): each through its type-4 row
    /// with the time it has left (at most the row's own duration), without validation, cost or
    /// cooldown.
    fn restore_effects(&self, id: PlayerId, now: Instant, out: &mut Vec<Effect>) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let content = &self.session.content;
        let me = UnitRef::Player(id);
        let mut stream = player.unit.streams.a;
        for saved in &player.restore {
            let row = content.magic.get(saved.magic).and_then(|def| {
                [&def.first, &def.second]
                    .into_iter()
                    .find_map(|row| match row {
                        Some(MagicEffect::Buff(row)) => Some(row),
                        _ => None,
                    })
            });
            let Some(row) = row.or_else(|| content.magic.type4_row_of(saved.magic)) else {
                tracing::warn!(
                    character_id = player.character.0,
                    magic_id = saved.magic.0,
                    "saved buff without a type-4 row: dropped"
                );
                continue;
            };
            let source = Source {
                caster: me,
                magic: saved.magic,
                offensive: false,
                status_rate: None,
            };
            let victim = Victim {
                who: me,
                unit: &player.unit,
                fields: None,
            };
            // A stored row never holds more time than its skill lasts: a corrupt or hand-edited
            // end far past the logout is cut to the skill's own duration (final review B m-4).
            let lasts = plan::duration_of(row);
            let left = if saved.left > lasts {
                tracing::warn!(
                    character_id = player.character.0,
                    magic_id = saved.magic.0,
                    left_s = saved.left.as_secs(),
                    lasts_s = lasts.as_secs(),
                    "saved buff with more time left than its skill lasts: cut to the skill's duration"
                );
                lasts
            } else {
                saved.left
            };
            match plan::victim(&source, row, &victim, left, now, &mut stream) {
                Ok(buff) => out.push(Effect::RestoreBuff { player: id, buff }),
                Err(refusal) => tracing::debug!(
                    character_id = player.character.0,
                    magic_id = saved.magic.0,
                    ?refusal,
                    "saved buff not replayed"
                ),
            }
        }
    }

    /// Apply of [`Effect::BuffsRestored`]: the restore list empties, and the HP the entry's clamp took
    /// off comes back up to the restored maximum (review I-3), with the player's HP record when it
    /// moved.
    pub(super) fn buffs_restored(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.restore.clear();
        let give = std::mem::take(&mut player.restore_health);
        let unit = &mut player.unit;
        if give <= 0 || unit.health <= 0 {
            return;
        }
        let health = unit.health.saturating_add(give).min(unit.max_health);
        if health == unit.health {
            return;
        }
        unit.health = health;
        let character = player.character;
        match player.health_update() {
            Ok(msg) => self.queue_tcp(id, ro_protocol::TcpMessage::PartyMemberHpUpdate(msg)),
            Err(error) => tracing::error!(
                character_id = character.0,
                %error,
                "HP record after the saved buffs not written"
            ),
        }
    }

    /// Apply of [`Effect::ApplyBuff`] (module documentation).
    pub(super) fn apply_buff(&mut self, to: UnitRef, buff: Buff) {
        self.land_buff(to, buff, true);
    }

    /// `buff` as it lands on `to` at `now`: a debuff of another caster on a holder of kind 236 keeps the
    /// entry's percent of the time it has left ([`crate::buff::entry::debuff_time_percent`]; K318, guessed).
    /// A replayed saved buff keeps its end (it was shortened when it landed).
    fn shortened(&self, to: UnitRef, mut buff: Buff, now: Instant) -> Buff {
        if !buff.debuff || buff.caster == to {
            return buff;
        }
        let Some(percent) = self.unit(to).and_then(|unit| {
            crate::buff::entry::debuff_time_percent(&unit.buffs, &self.session.content.magic)
        }) else {
            return buff;
        };
        let left = buff.ends_at.saturating_duration_since(now);
        if let Some(ends_at) = crate::deadline::scaled(left, percent)
            .and_then(|shorter| crate::deadline::deadline(now, shorter))
        {
            buff.ends_at = ends_at;
        }
        buff
    }

    /// The landing of `buff` on `to` (module documentation); `heal`: a maximum-HP buff raises the
    /// current HP by its amount and a debuff is shortened by kind 236 ([`Self::shortened`]) (a cast; a replay
    /// of a saved buff does neither, review I-3).
    pub(super) fn land_buff(&mut self, to: UnitRef, buff: Buff, heal: bool) {
        let now = self.tick_at;
        if !self.alive(to) {
            tracing::debug!(?to, magic_id = buff.magic.0, "buff on a dead unit: nothing");
            return;
        }
        // A debuff judged before a duel began or ended in this pass (Phase 7 Task 19).
        if buff.debuff && self.duel_relation(buff.caster, to) == crate::duel::Relation::Apart {
            tracing::debug!(?to, magic_id = buff.magic.0, "debuff across a duel dropped");
            return;
        }
        let buff = if heal {
            self.shortened(to, buff, now)
        } else {
            buff
        };
        let clamp = FreezeClamp::of(&self.session.content.mechanics);
        let Some(u) = self.unit_mut(to) else {
            return;
        };
        if buff.kind == BuffType::BLIND {
            // A second blind of the same pass, judged before the first one landed.
            if u.combat.blind_free_at.is_some_and(|at| at > now) {
                tracing::debug!(
                    ?to,
                    magic_id = buff.magic.0,
                    "blinded again too soon: nothing"
                );
                return;
            }
            u.combat.blind_free_at = Some(crate::deadline::lock_until(now, BLIND_IMMUNITY));
        }
        let replaced = match u.buffs.apply(buff) {
            BuffChange::Applied { replaced, .. } => replaced,
            BuffChange::Refused { kind } | BuffChange::Removed(Buff { kind, .. }) => {
                tracing::debug!(
                    ?to,
                    buff_type = kind.0,
                    "buff of an active kind refused at apply"
                );
                return;
            }
        };
        // A lock that lands during a cast makes the cast fail (patch 17.0.0, row 15; judged at the
        // landing request, `crate::magic::cast` gate 2).
        // A blind interrupts it as well (`Blinding`: "makes the enemies blind for 2 sec and interrupt their
        // skills").
        if (buff.kind.is_lock() || buff.kind == BuffType::BLIND)
            && let Some(cast) = u.combat.open_cast.as_mut()
        {
            cast.locked = true;
        }
        let mut modifiers = u.speed;
        if buff.kind.fills_freeze_slot() {
            let left = buff.ends_at.saturating_duration_since(now);
            modifiers.freeze = Some(clamp.freeze(buff.magic, left, now));
        }
        if buff.kind.sets_speed_factor() {
            crate::buff::speed::follow(&u.buffs, &mut modifiers);
        }
        if modifiers != u.speed {
            self.apply_effect(Effect::SetSpeedModifiers {
                unit: to,
                modifiers,
            });
        }
        let old_max = replaced.map_or(0, |r| r.applied.max_health);
        self.buff_stats(to, buff.applied.max_health.saturating_sub(old_max), true);
        // A maximum-HP buff raises the current HP by its amount (observed: `Chosen`'s four records
        // of +2000, HP after = min(before + 2000, maximum), `official-session-mining.md` §4).
        if heal && buff.applied.max_health > old_max {
            let raise = buff.applied.max_health.saturating_sub(old_max);
            self.apply_heal(buff.caster, to, raise, 0, buff.magic);
        }
        self.announce_buff(to, &buff, now);
        if let UnitRef::Player(id) = to {
            self.party_icon_on(id, buff.magic);
            if buff.kind == BuffType::NO_TELEPORT
                && replaced.is_none()
                && !self.is_teleport_punishment_told(id)
            {
                self.push_teleport_block(id, true);
            }
        }
        self.tell_process_speed(to, buff.kind);
        if buff.kind == BuffType::STUN {
            self.stun_landed(to, buff.magic);
        }
    }

    /// A stun of `magic` landed on `to`: s2c 0x25/0x02 to a stunned player and its observers, after the 0x23
    /// (receivers and order guessed: never captured). A monster's stun is the server's alone: the event
    /// behind the record is a player's (`ModularPlayerCharacter_C`). When the same landing gave the player a
    /// damage over time of `magic` (its s2c 0x25/0x01 still waits in the outbox), the player gets one s2c
    /// 0x25/0x03 in their place, which raises both events (Phase 9, G-P3-87; guessed: never captured); the
    /// observers still get the 0x02.
    fn stun_landed(&mut self, to: UnitRef, magic: MagicId) {
        let UnitRef::Player(stunned) = to else {
            return;
        };
        let Some(actor) = self.actor_of(to) else {
            return;
        };
        let over_time = self.unqueue_tcp(stunned, |msg| {
            matches!(msg, ro_protocol::TcpMessage::MagicType3TimeDamageSelf(r) if r.skill_id == magic.0)
        });
        let msg = crate::magic::records::stunned(actor, magic);
        for receiver in self.it_and_observers(to) {
            let record = if over_time && receiver == stunned {
                crate::magic::records::stunned_over_time(actor, magic)
            } else {
                msg.clone()
            };
            self.queue_tcp(receiver, record);
        }
    }

    /// Apply of [`Effect::RemoveBuff`] (module documentation): the entry of `kind` ends if it is
    /// still the one of skill `magic`, an expiry only if it is still due, and a cancel of a speed buff
    /// only while no slow, stun or freeze runs (review I-1, I-4).
    pub(super) fn remove_buff(
        &mut self,
        unit: UnitRef,
        kind: BuffType,
        magic: MagicId,
        reason: BuffEnd,
    ) {
        let now = self.tick_at;
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let Some(current) = u.buffs.get(kind).copied() else {
            return;
        };
        let stale = current.magic != magic
            || (reason == BuffEnd::Expired && current.ends_at > now)
            || (reason == BuffEnd::Cancelled
                && (current.debuff || (kind.is_speed() && u.buffs.holds_speed_down())));
        if stale {
            tracing::debug!(
                ?unit,
                buff_type = kind.0,
                magic_id = magic.0,
                reason = reason.as_str(),
                "buff end no longer applies: the entry stays"
            );
            return;
        }
        let Some(ended) = u.buffs.remove(kind) else {
            return;
        };
        let mut modifiers = u.speed;
        if kind.sets_speed_factor() {
            crate::buff::speed::follow(&u.buffs, &mut modifiers);
            // A factor of 1.0 clears the client's freeze (native `0x1456B71F0`, `blk3` R3-07).
            if modifiers.slot == crate::movement::SpeedSlot::Neutral {
                modifiers.freeze = None;
            }
        }
        if modifiers != u.speed {
            self.apply_effect(Effect::SetSpeedModifiers { unit, modifiers });
        }
        tracing::debug!(
            ?unit,
            magic_id = ended.magic.0,
            buff_type = kind.0,
            reason = reason.as_str(),
            "buff ended"
        );
        self.buff_stats(unit, ended.applied.max_health.saturating_neg(), false);
        self.tell_process_speed(unit, kind);
        let UnitRef::Player(id) = unit else {
            return;
        };
        if let Some(msg) = records::ended(ended.magic, kind) {
            self.queue_tcp(id, msg);
        }
        // While a teleport punishment holds, the client's block stays (K365 (4)).
        if kind == BuffType::NO_TELEPORT && !self.is_teleport_punishment_told(id) {
            self.push_teleport_block(id, false);
        }
        self.party_icon_off(id, ended.magic);
        if kind.is_speed()
            && let Some(placed) = self.players.get(id)
            && let Ok(character) = u32::try_from(placed.player.character.0)
        {
            let cured = records::speed_cured(character);
            self.tell_party_members(id, &cured);
            self.queue_tcp(id, cured);
        }
    }

    /// `Client_TeleportBlockStatusRep(blocked)` on the pawn of the player `id` (module documentation, P9-152).
    pub(super) fn push_teleport_block(&mut self, id: PlayerId, blocked: bool) {
        let params = pawn::ClientTeleportBlockStatusRepParams { b_status: blocked };
        self.queue_item_call(id, ItemCall::TeleportBlock(params));
    }

    /// The buff of `magic` ended on the player `id`: in a party, its icon leaves the party list of the
    /// player and of the members here (s2c 0x08/0x04, Phase 6 Task 7; the members elsewhere are not told,
    /// `guessed`).
    fn party_icon_off(&mut self, id: PlayerId, magic: MagicId) {
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        if self.party_of(character).is_none() {
            return;
        }
        let Ok(player_id) = u32::try_from(character.0) else {
            return;
        };
        let removed = records::party_member_removed(player_id, magic);
        self.tell_party_members(id, &removed);
        self.queue_tcp(id, removed);
    }

    /// Apply phase: the player `id` mounts, and its run speed buff leaves the set for the ride with s2c
    /// 0x13/0x02 and 0x11 (12 of 12 official mountings with the buff, capture 2026-12-22; no s2c
    /// 0x08/0x03 as at a buff's own end). Only `BuffType` 6 does: the other buffs on that player stayed;
    /// a slow, a stun and `Meditate` were not seen and stay (guessed). A buff of the kind that lands
    /// during the ride works as on foot (guessed).
    pub(super) fn set_speed_aside(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let Some(buff) = player.unit.buffs.remove(BuffType::SPEED) else {
            return;
        };
        crate::buff::speed::follow(&player.unit.buffs, &mut player.unit.speed);
        // From mount to mount: of the buff set aside before and the one that landed in the saddle, the one
        // that ends later is kept.
        player.animals.speed_aside = player
            .animals
            .speed_aside
            .filter(|aside| aside.ends_at > buff.ends_at)
            .or(Some(buff));
        self.buff_stats(UnitRef::Player(id), 0, true);
        if let Some(msg) = records::ended(buff.magic, buff.kind) {
            self.queue_tcp(id, msg);
        }
    }

    /// Apply phase: the player `id` got off, and the run speed buff its ride set aside comes back with
    /// the time it has left, which ran on (s2c 0x13/0x02, then 0x23 to the player and its observers); one
    /// whose time is over, or whose place another took, is gone.
    pub(super) fn give_speed_back(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let buff = self
            .players
            .get_mut(id)
            .and_then(|placed| placed.player.animals.speed_aside.take());
        if let Some(buff) = buff.filter(|buff| buff.ends_at > now) {
            self.land_buff(UnitRef::Player(id), buff, false);
        }
    }

    /// Apply of [`Effect::EndFreeze`]: the freeze slot ends if it is still due (a stun of the same
    /// tick renewed it, review I-4).
    pub(super) fn end_freeze(&mut self, unit: UnitRef) {
        let now = self.tick_at;
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        if u.speed.freeze.is_none_or(|f| f.until > now) {
            return;
        }
        let mut modifiers = u.speed;
        modifiers.freeze = None;
        self.apply_effect(Effect::SetSpeedModifiers { unit, modifiers });
    }

    /// A unit died (Task 26's funnel): its buffs end, each with its s2c 0x11 ([`Self::remove_buff`]), and
    /// the freeze goes; a player's saved buffs still waiting for their replay end unless they are an
    /// item's, and the HP the entry's clamp took off goes (review m-A; decided by K329).
    ///
    /// **K323 (guessed):** a player's item and scroll buffs ([`crate::buff::saved::item_buff`], K158's
    /// rule of what a save keeps) survive the death and run on with their time; only the skill buffs end.
    /// Evidence: the official patch note of 17 Dec 2020 ("Fixed the problem that buffs in the H menu
    /// are deleted when you die"), the death of 2026-12-22 (three scroll buffs, no 0x11) and the death
    /// of 2026-12-12 (five skill buffs, each with 0x11). A run speed item buff the ride set aside is kept
    /// too and comes back when the death ends the ride. A monster's buffs all end.
    ///
    /// **K352 (2)** (user, from official play) settles the behaviour: every buff and debuff that came from
    /// a skill ends (a debuff is never an item buff: `item_buff` leaves out what is cast at an enemy, and a
    /// buff entry marked `debuff` ends whatever its skill); a consumed item's buff runs on, and so does a
    /// pending saved buff of an item. The premium and a server event's bonus run on as well: neither is an
    /// entry of the buff set (`Player::premiums`; the event percents of the settings, e.g.
    /// `crate::loot::settings`), and nothing here touches them. When
    /// the end records are sent still follows a capture (P9-136, P9-193).
    pub(super) fn buffs_on_death(&mut self, unit: UnitRef) {
        let content = std::sync::Arc::clone(&self.session.content);
        let survives = |magic: MagicId| {
            matches!(unit, UnitRef::Player(_))
                && content
                    .magic
                    .get(magic)
                    .is_some_and(|def| crate::buff::saved::item_buff(&def.base))
        };
        if let UnitRef::Player(id) = unit
            && let Some(placed) = self.players.get_mut(id)
        {
            placed
                .player
                .restore
                .retain(|pending| survives(pending.magic));
            placed.player.restore_health = 0;
            let aside = placed.player.animals.speed_aside;
            placed.player.animals.speed_aside = aside.filter(|buff| survives(buff.magic));
        }
        let entries: Vec<(BuffType, MagicId)> = self
            .unit(unit)
            .map(|u| {
                u.buffs
                    .iter()
                    .filter(|b| b.debuff || !survives(b.magic))
                    .map(|b| (b.kind, b.magic))
                    .collect()
            })
            .unwrap_or_default();
        for (kind, magic) in entries {
            self.remove_buff(unit, kind, magic, BuffEnd::Death);
        }
        if let Some(u) = self.unit_mut(unit)
            && u.speed.freeze.is_some()
        {
            let mut modifiers = u.speed;
            modifiers.freeze = None;
            self.apply_effect(Effect::SetSpeedModifiers { unit, modifiers });
        }
    }

    /// The stat side of a buff change on `unit`: a player's recalc (the clamp of a lowered maximum
    /// first) and its pushes, s2c 0x13/0x02 always when `always` or when a value moved; a monster's
    /// maximum HP moved by `max_health_delta` with the clamp.
    fn buff_stats(&mut self, unit: UnitRef, max_health_delta: i32, always: bool) {
        match unit {
            UnitRef::Player(id) => {
                let content = std::sync::Arc::clone(&self.session.content);
                let now_unix_s = self.unix_s();
                let Some(placed) = self.players.get_mut(id) else {
                    return;
                };
                match placed.player.refresh_stats(&content, now_unix_s) {
                    Ok(change) if always || change.any || change.max_health || change.max_mana => {
                        self.push_stats(id, change);
                    }
                    Ok(_) => {}
                    Err(error) => tracing::error!(
                        character_id = placed.player.character.0,
                        %error,
                        "stat recalc after a buff change failed; the old values stay"
                    ),
                }
            }
            UnitRef::Npc(key) => {
                if max_health_delta == 0 {
                    return;
                }
                if let Some(npc) = self.npcs.get_mut(key) {
                    let u = &mut npc.unit;
                    u.max_health = u.max_health.saturating_add(max_health_delta).max(1);
                    u.health = u.health.min(u.max_health);
                }
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {}
        }
    }

    /// s2c 0x23 of `buff` on `unit` with the time it has left at `now`: to the unit (a player) and
    /// every player that sees it.
    fn announce_buff(&mut self, unit: UnitRef, buff: &Buff, now: Instant) {
        let Some(actor) = self.actor_of(unit) else {
            return;
        };
        let left = buff.ends_at.saturating_duration_since(now);
        let left_ms = u64::try_from(left.as_millis()).unwrap_or(u64::MAX);
        let Some(msg) = records::applied(actor, buff, left_ms) else {
            tracing::debug!(
                ?unit,
                buff_type = buff.kind.0,
                "buff type beyond the record's byte"
            );
            return;
        };
        for receiver in self.it_and_observers(unit) {
            self.queue_tcp(receiver, msg.clone());
        }
    }

    /// The receivers of a record about `unit`: itself, if it is a player, then its observers.
    fn it_and_observers(&self, unit: UnitRef) -> Vec<PlayerId> {
        let mut receivers: Vec<PlayerId> = Vec::new();
        if let UnitRef::Player(id) = unit {
            receivers.push(id);
        }
        receivers.extend(
            self.observers_of(unit)
                .into_iter()
                .filter(|viewer| UnitRef::Player(*viewer) != unit),
        );
        receivers
    }
}

/// After an s2c 0x24 (the client's `SpeedPercend` is 1.0 again, Phase 2 Task 23): the buff layer
/// re-applies its speed. The player's slot follows the fold again, and the speed entry's s2c 0x23
/// with the time it has left is returned for the player, to follow the 0x24.
pub(super) fn reapply_speed(
    player: &mut crate::player::Player,
    now: Instant,
) -> Option<ro_protocol::TcpMessage> {
    let unit = &mut player.unit;
    let slot = unit.buffs.speed();
    if slot == crate::movement::SpeedSlot::Neutral {
        return None;
    }
    unit.speed.slot = slot;
    let crate::buff::SpeedChange::Assigned(kind) = unit.buffs.last_speed() else {
        return None;
    };
    let buff = unit.buffs.get(kind)?;
    let left = buff.ends_at.saturating_duration_since(now);
    let actor = (
        player.actor_id,
        ro_protocol::enums::ReplicationType::PlayerRep,
    );
    records::applied(
        actor,
        buff,
        u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
    )
}

/// The buffs of an appearing unit to its new observer (an [`AppearSink`], Task 28): each entry's
/// s2c 0x23 with the time it has left, so an actor entering view shows the rest of its buffs.
#[derive(Debug, Default)]
pub(crate) struct BuffObservers;

impl AppearSink for BuffObservers {
    fn appear(&mut self, viewer: PlayerId, subject: UnitRef, ctx: &mut Instance) {
        let now = ctx.tick_at;
        let Some(actor) = ctx.actor_of(subject) else {
            return;
        };
        let Some(unit) = ctx.unit(subject) else {
            return;
        };
        let msgs: Vec<_> = unit
            .buffs
            .iter()
            .filter(|b| b.ends_at > now)
            .filter_map(|b| {
                let left = b.ends_at.saturating_duration_since(now);
                records::applied(
                    actor,
                    b,
                    u64::try_from(left.as_millis()).unwrap_or(u64::MAX),
                )
            })
            .collect();
        for msg in msgs {
            ctx.queue_tcp(viewer, msg);
        }
    }

    fn disappear(
        &mut self,
        _viewer: PlayerId,
        _subject: UnitRef,
        _reason: super::DisappearReason,
        _ctx: &mut Instance,
    ) {
    }
}

//! The apply side of combat (plan Phase 3 Task 24): the effects the combat compute proposes are
//! written here, in the apply phase only (R-ARCH-2).
//!
//! - [`Effect::BasicSwing`]: the attacker's life judged again (a player killed earlier in the pass
//!   swings no more), the stamp of the interval slot (judged again: a second request of the
//!   same tick lands nothing), the attacker's streams, then the hit's side effects in the body's
//!   order (the one-shot mana burn, the leech, burn and reflect of `fsd` §7.5 are inside
//!   `GetDamage`, before the caller writes the HP), the damage, and s2c 0x06 to the attacker.
//! - [`Effect::Damage`]: the two guards of the damage path (a corpse, a unit under spawn
//!   protection), then the HP change ([`crate::combat::hp_change`]) and what follows it in order:
//!   the wear (Task 22's `equipment::wear_effect`, its s2c 0x34/0x00 before the HP record, `fsd`
//!   §7.6), the damage list and the struck hook of an NPC, the
//!   HP records, the death.
//! - [`Effect::NpcAttack`]: a monster's hit on a player (`guessed (HDKO)` F7) with the monster's
//!   streams. Every swing, a miss included, first sends the monster's s2c 0x26 `ai_play_montage` to
//!   its observers ([`Effect::NpcAnimation`], G-P3-70: montage type 5, an index drawn from the
//!   body's montage stream below its type's melee montage count), as the official session shows it
//!   before each hit taken; a type without a melee montage (or without an AI profile) sends none.
//! - [`Effect::EchoStateFlag`]: s2c 0x18 to the sender and its observers.

use std::time::{Duration, Instant};

use ro_content::MagicId;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{DualWinnerMode, PlayerResHpType, ReplicationType};
use ro_util::ItemSerial;

use super::Instance;
use crate::combat::attack::fields_of;
use crate::combat::hit_roll::HitBand;
use crate::combat::hp_change::{self, DamageKind, HpSource};
use crate::combat::monster_hit::monster_hit;
use crate::combat::records::{self, HpSubject};
use crate::combat::validate::swing_due;
use crate::combat::{CombatSettings, SwingHit};
use crate::duel::Relation;
use crate::effect::Effect;
use crate::equipment::{WearKind, tool_wear_effect, wear_effect};
use crate::npc::{NpcAnimationKind, NpcKey};
use crate::random_stream::UnitStreams;
use crate::unit::{ActorId, Life, PlayerId, UnitRef};

impl Instance {
    /// The combat settings of the content.
    fn combat_settings(&self) -> CombatSettings {
        CombatSettings::from_mechanics(&self.session.content.mechanics)
    }

    /// The actor id and the s2c 0x06 registry of `unit`.
    pub(super) fn actor_of(&self, unit: UnitRef) -> Option<(ActorId, ReplicationType)> {
        match unit {
            UnitRef::Player(id) => self
                .players
                .get(id)
                .map(|p| (p.player.actor_id, ReplicationType::PlayerRep)),
            UnitRef::Npc(key) => self
                .npcs
                .get(key)
                .map(|n| (n.actor_id, ReplicationType::AiRep)),
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                None
            }
        }
    }

    /// The template number of `unit` when it is an NPC (the hit log lines).
    pub(super) fn npc_id_of(&self, unit: UnitRef) -> Option<i32> {
        let UnitRef::Npc(key) = unit else {
            return None;
        };
        self.npcs.get(key).map(|npc| npc.template.0)
    }

    /// The display name of `unit`: a player's character name, a monster's template name.
    pub(super) fn name_of(&self, unit: UnitRef) -> Option<String> {
        match unit {
            UnitRef::Player(id) => self.players.get(id).map(|p| p.player.name.clone()),
            UnitRef::Npc(key) => {
                let npc = self.npcs.get(key)?;
                self.session
                    .content
                    .npcs
                    .template(npc.template)
                    .map(|t| t.name.clone())
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                None
            }
        }
    }

    /// Seeds the client's two streams of `unit` from the instance's injected RNG (Task 24, R-ARCH-8):
    /// at the entry of a player. Apply phase (or test support) only.
    pub(super) fn seed_streams(&mut self, unit: UnitRef) {
        let seed = self.rng.next_u32();
        if let Some(u) = self.unit_mut(unit) {
            u.streams = UnitStreams::seeded(seed);
        }
    }

    /// Apply of [`Effect::BasicSwing`] (module documentation).
    pub(super) fn apply_basic_swing(
        &mut self,
        attacker: PlayerId,
        target: Option<UnitRef>,
        at: Instant,
        interval: Duration,
        hit: Option<SwingHit>,
    ) {
        let tolerance = self.combat_settings().swing_tolerance;
        // A death earlier in this pass (a hit of another player, the reflect of its own landing):
        // the official server handles the requests one after the other, so a corpse's request is
        // refused there; it lands nothing and uses no slot here (final review A I-1).
        if !self.alive(UnitRef::Player(attacker)) {
            tracing::debug!(
                ?attacker,
                "basic swing of a player that died in this pass dropped"
            );
            return;
        }
        let Some(placed) = self.players.get_mut(attacker) else {
            return;
        };
        // A stun or a freeze that landed earlier in this pass (K177, final review A I-1): compute
        // judged the swing on a free unit (Task 24's first gate), the official server would refuse
        // it now; it lands nothing and uses no slot.
        // A blind of the same pass as well (K282).
        if placed.player.unit.is_frozen(at) || placed.player.unit.is_blinded(at) {
            tracing::debug!(
                character_id = placed.player.character.0,
                "basic swing of a player stunned or blinded in this pass dropped"
            );
            return;
        }
        let combat = &mut placed.player.unit.combat;
        if !swing_due(combat.last_basic_hit_at, interval, tolerance, at) {
            tracing::debug!(
                character_id = placed.player.character.0,
                "basic swing dropped: a swing of the same tick was applied first"
            );
            return;
        }
        combat.last_basic_hit_at = Some(at);
        // Whoever strikes no longer fishes.
        self.stop_fishing(attacker);
        let (Some(hit), Some(target)) = (hit, target) else {
            return;
        };
        let Some(placed) = self.players.get_mut(attacker) else {
            return;
        };
        let combat = &mut placed.player.unit.combat;
        combat.target = Some(target);
        let outcome = hit.outcome;
        if let Some(critical) = outcome.side.rune_critical {
            combat.rune_critical_ready_at = Some(critical.ready_at);
            tracing::debug!(
                bonus = critical.bonus,
                "rune critical (RuneCriticalDamageBoostedMele)"
            );
        }
        // The compute's draws, replayed on the streams as they are now: a draw an earlier effect of
        // this pass took on them is kept (review m-6).
        placed.player.unit.streams.replay(hit.before, hit.streams);
        let from = UnitRef::Player(attacker);
        // Task 31: an attack ends every stealth of the attacker.
        self.stealth_on_attack(from);
        // BATCH19: one line per landing basic hit, as the skill hits' (no account or character name).
        tracing::debug!(
            ?from,
            ?target,
            target_npc = ?self.npc_id_of(target),
            band = ?outcome.band,
            damage = outcome.damage,
            refusal = ?outcome.refusal,
            "basic hit"
        );
        let changed = self.land_hit(from, target, &outcome, DamageKind::Basic, None);
        // s2c 0x06 names a hit of the roll: none for a miss whose add-on landed (registered guess:
        // no miss was captured).
        if !changed || !outcome.band.is_none_or(HitBand::lands) {
            return;
        }
        let (Some((attacker_actor, _)), Some((target_actor, registry))) =
            (self.actor_of(from), self.actor_of(target))
        else {
            return;
        };
        // A fixed damage has no band: its event carries `is_random` 0, as a normal hit's.
        let band = outcome.band.unwrap_or(HitBand::Normal);
        let msg = records::attack_event(attacker_actor, target_actor, registry, band);
        self.apply_effect(Effect::SendTcp { unit: from, msg });
    }

    /// The hit `outcome` of `from` on `target` lands (Tasks 24 and 25): the side effects the body
    /// carries in its order (the one-shot mana burn, the leech, burn and reflect of `fsd` §7.5), then
    /// the damage through the HP change. Whether the target's HP changed. A refusal of the body or a
    /// target an earlier effect of this pass killed yields nothing (`fad` §2.1; review m-6).
    pub(super) fn land_hit(
        &mut self,
        from: UnitRef,
        target: UnitRef,
        outcome: &crate::combat::DamageOutcome,
        kind: DamageKind,
        magic: Option<MagicId>,
    ) -> bool {
        if let Some(refusal) = outcome.refusal {
            // The absorb counter and the messages of the refusals are buff state (Task 28): the
            // inputs are neutral in Phase 3, so no refusal but a dead target reaches here.
            tracing::debug!(?refusal, "hit refused by the damage body");
            return false;
        }
        if !self.alive(target) {
            tracing::debug!(?target, "hit on a unit that died in this pass: nothing");
            return false;
        }
        // A duel ended earlier in this pass, or began: the hit was judged before it (Phase 7 Task 19).
        if self.duel_relation(from, target) == Relation::Apart {
            tracing::debug!(?from, ?target, "hit across a duel dropped");
            return false;
        }
        // Before the leech: a hit that does nothing gives nothing.
        if self.swallows(target, from, outcome.damage, kind) {
            return false;
        }
        if let Some(burn) = outcome.side.mana_burn {
            self.move_mana(target, -burn);
        }
        let leech = outcome.side.leech;
        if leech.attacker_heal > 0 {
            // `HpChange(attacker, +v, attacker)` (`0x145778CB0`): the leecher is its own source.
            self.apply_hp(Some(from), from, leech.attacker_heal, kind);
        }
        if leech.attacker_mana > 0 {
            self.move_mana(from, leech.attacker_mana);
        }
        if leech.target_mana != 0 {
            self.move_mana(target, leech.target_mana);
        }
        if leech.reflect > 0 {
            self.apply_damage(target, from, leech.reflect, kind, None);
        }
        // The caller writes whatever `GetDamage` returned (`ApplyDamageServerNative`, `fsd` §7.1):
        // a miss passes 0 through `GetMagicDamage`, so a weapon's elemental add-on lands on a miss
        // (`fad` §2.6; review I-1). A fixed damage (a family type 197 … 202) has no roll.
        let health_before = self.unit(target).map_or(0, |u| u.health);
        let changed =
            outcome.damage > 0 && self.apply_damage(from, target, outcome.damage, kind, magic);
        if changed {
            // What the hit dealt: the HP the target lost, after its own reductions (a priest's passive).
            let health_after = self.unit(target).map_or(0, |u| u.health);
            let dealt = health_before.saturating_sub(health_after).max(0);
            self.hit_dealt(from, target, dealt, kind);
            self.reflect_hit(from, target);
        }
        changed
    }

    /// Whether `unit` is in the instance and alive (a player's life and HP; an NPC not a corpse).
    pub(super) fn alive(&self, unit: UnitRef) -> bool {
        match unit {
            UnitRef::Player(id) => self.players.get(id).is_some_and(|placed| {
                !matches!(placed.player.unit.life, Life::Dead { .. })
                    && placed.player.unit.health > 0
            }),
            UnitRef::Npc(key) => self.npcs.get(key).is_some_and(crate::npc::Npc::is_alive),
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                false
            }
        }
    }

    /// Apply of [`Effect::Damage`]: whether the target's HP changed.
    pub(super) fn apply_damage(
        &mut self,
        from: UnitRef,
        to: UnitRef,
        amount: i32,
        kind: DamageKind,
        magic: Option<MagicId>,
    ) -> bool {
        if amount < 0 {
            tracing::debug!(?from, ?to, amount, "negative damage: nothing applied");
            return false;
        }
        let protected = match to {
            UnitRef::Player(id) => {
                let Some(placed) = self.players.get(id) else {
                    return false;
                };
                if matches!(placed.player.unit.life, Life::Dead { .. })
                    || placed.player.unit.health <= 0
                {
                    tracing::debug!(?from, ?to, "damage on a dead player: nothing applied");
                    return false;
                }
                !placed.player.can_be_attacked()
            }
            UnitRef::Npc(key) => {
                if !self.npcs.get(key).is_some_and(crate::npc::Npc::is_alive) {
                    tracing::debug!(?from, ?to, "damage on a corpse: nothing applied");
                    return false;
                }
                false
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
                return false;
            }
        };
        if protected || self.swallows(to, from, amount, kind) {
            tracing::debug!(?from, ?to, "damage on a protected unit: nothing applied");
            return false;
        }
        if let Some(magic) = magic {
            tracing::trace!(magic_id = magic.0, "skill damage");
        }
        self.apply_hp(Some(from), to, -amount, kind)
    }

    /// The HP change of `change` (negative damage, positive healing) on `to` from `from`, with what
    /// follows it in order; whether the HP changed. Apply phase only.
    pub(super) fn apply_hp(
        &mut self,
        from: Option<UnitRef>,
        to: UnitRef,
        change: i32,
        kind: DamageKind,
    ) -> bool {
        let now = self.tick_at;
        let settings = self.combat_settings();
        // The Snowmen of New Year: skills and damage over time do nothing to them, and every basic hit takes the
        // same.
        let mut change = change;
        if change < 0
            && let UnitRef::Npc(key) = to
            && let Some(rule) = self.basic_attack_rule(key)
        {
            if kind != DamageKind::Basic {
                tracing::debug!(?from, ?to, "only a basic attack hurts this monster");
                return false;
            }
            if let Some(fixed) = rule.basic_attack_damage {
                change = -i32::from(fixed.get());
            }
        }
        // Phase 7 Task 19: every damage passes here, a damage over time and a reflect included.
        let relation = match from {
            Some(from) if change < 0 => self.duel_relation(from, to),
            _ => Relation::Unbound,
        };
        if relation == Relation::Apart {
            tracing::debug!(?from, ?to, "damage across a duel dropped");
            return false;
        }
        let Some(fields) = fields_of(&self.view(), to) else {
            return false;
        };
        let source = from.map(|f| HpSource {
            is_player: matches!(f, UnitRef::Player(_)),
            is_self: f == to,
        });
        let Some(mut stream) = self.unit(to).map(|u| u.streams.a) else {
            return false;
        };
        let mut outcome =
            match hp_change::apply_damage(&fields, change, source, kind, &mut stream, &settings) {
                Ok(outcome) => outcome,
                Err(error) => {
                    tracing::warn!(?to, %error, "hp change outside the body's domain: skipped");
                    return false;
                }
            };
        let decided = relation == Relation::Opponents && outcome.spare();
        let Some(unit) = self.unit_mut(to) else {
            return false;
        };
        unit.health = outcome.hp_after;
        unit.mana = outcome.mana_after;
        unit.streams.a = stream;
        if outcome.stamp {
            unit.combat.last_damage_taken_at = Some(now);
        }
        if from.is_some() {
            self.stamp_low_hp(to, fields.hp, outcome.hp_after);
        }
        if outcome.stood_up
            && let UnitRef::Player(id) = to
            && let Some(placed) = self.players.get_mut(id)
        {
            // `m_bResHpType` → 0 (`fsd` §7.4 step 6); the unit's posture and movement mode follow
            // (Task 29, `posture::write`). The clients learn it from the replicated stance (Phase 4
            // Task 23, G-P3-76: the official body sets the property and sends no flag).
            crate::posture::write(&mut placed.player, PlayerResHpType::PlayerUserStanding);
            tracing::debug!(?to, "stood up by a hit");
        }
        // The source's stamp is the combat-state touch, which a dead target never reaches (m-3).
        if outcome.touched
            && let Some(from) = from
            && from != to
            && let Some(source) = self.unit_mut(from)
        {
            source.combat.last_damage_dealt_at = Some(now);
        }
        let worn = (outcome.dealt_wear, outcome.taken_wear);
        // The room of an event may leave the equipment whole (K229 (2), plan decision D8).
        if worn != (None, None) && self.event_rules().death.wears_equipment {
            if let (Some(amount), Some(from)) = (worn.0, from) {
                self.wear(from, WearKind::Dealt, amount);
            }
            if let Some(amount) = worn.1 {
                self.wear(to, WearKind::Taken, amount);
            }
        }
        if let (UnitRef::Npc(key), Some(amount), Some(by)) = (to, outcome.ledger, from) {
            self.on_npc_struck(key, by, amount, now);
        }
        // Task 31: damage from another unit wakes a sleeping monster.
        if change < 0 && from.is_some_and(|f| f != to) {
            self.sleep_on_hit(to);
        }
        // Every HP loss ends a stealth (`0x1457786E0` calls `RemoveStealth` for every loss, whatever its
        // source; Phase 4 Task 23 fix round, review M-5), and so does every hit its unit lands, but for a
        // damage over time (`HpChange` `0x1457A61B0`: the source's `RemoveStealth` unless `IsDot`).
        if change < 0 {
            self.stealth_on_damage(to);
            if kind != DamageKind::OverTime
                && let Some(from) = from.filter(|f| *f != to)
            {
                self.stealth_on_attack(from);
            }
        }
        // P9-185: a hit the official rules name stops the struck player's ROW Assistant.
        if change < 0
            && let UnitRef::Player(id) = to
        {
            self.helper_struck(id, from, outcome.hp_after, fields.max_hp);
        }
        if outcome.notify {
            self.hp_records(from, to, outcome.shown, outcome.hp_after);
        }
        // `Resilient` pays with MP: the client hears its own (`MSpChange`).
        if outcome.mana_after != fields.mana
            && let UnitRef::Player(player) = to
        {
            self.apply_effect(Effect::SendOwnMana { player });
        }
        // The damage meter of a party (Phase 6 Task 9): what was applied, and the kill.
        if change < 0 {
            let applied = crate::party::meter::applied(fields.hp, outcome.hp_after);
            self.meter_hit(from, to, applied, outcome.dies);
        }
        if outcome.dies {
            self.apply_effect(Effect::Kill {
                unit: to,
                killer: from.filter(|f| *f != to),
            });
        }
        if decided && let UnitRef::Player(loser) = to {
            self.duel_lost(loser, DualWinnerMode::Hp);
        }
        if change < 0 && !outcome.dies {
            self.low_health_passive(to);
        }
        outcome.hp_after != fields.hp
    }

    /// The HP records of a change on `to` (`shown`, HP after `hp`): about a monster, s2c 0x15/0x02 to
    /// the attacker; about a player, s2c 0x15/0x02 about its own character and its own HP s2c
    /// 0x08/0x00 to it, and s2c 0x15/0x02 about it to a player attacker.
    pub(super) fn hp_records(&mut self, from: Option<UnitRef>, to: UnitRef, shown: i32, hp: i32) {
        let Some((actor, _)) = self.actor_of(to) else {
            return;
        };
        let target_name = self.name_of(to).unwrap_or_default();
        match to {
            UnitRef::Npc(_) => {
                if let Some(attacker @ UnitRef::Player(_)) = from {
                    let msg =
                        records::hp_record(HpSubject::Monster(actor), &target_name, shown, hp);
                    self.apply_effect(Effect::SendTcp {
                        unit: attacker,
                        msg,
                    });
                }
            }
            UnitRef::Player(id) => {
                let other = from.and_then(|f| self.name_of(f));
                let name = other.unwrap_or_else(|| target_name.clone());
                let own = records::hp_record(HpSubject::Own(actor), &name, shown, hp);
                self.apply_effect(Effect::SendTcp { unit: to, msg: own });
                match self.players.get(id).map(|p| p.player.health_update()) {
                    Some(Ok(update)) => self.apply_effect(Effect::SendTcp {
                        unit: to,
                        msg: TcpMessage::PartyMemberHpUpdate(update),
                    }),
                    Some(Err(error)) => {
                        tracing::error!(%error, "own hp record could not be written");
                    }
                    None => {}
                }
                if let Some(attacker @ UnitRef::Player(_)) = from
                    && attacker != to
                {
                    let msg = records::hp_record(HpSubject::Player(actor), &target_name, shown, hp);
                    self.apply_effect(Effect::SendTcp {
                        unit: attacker,
                        msg,
                    });
                }
            }
            UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {}
        }
    }

    /// `MSpChange(unit, delta)` (`0x14577C690`): [`Self::change_mana`], and s2c 0x08/0x01 to a player
    /// whose MP moved.
    pub(super) fn move_mana(&mut self, unit: UnitRef, delta: i32) {
        let mana = |instance: &Self| instance.unit(unit).map(|u| u.mana);
        let before = mana(self);
        self.change_mana(unit, delta);
        if mana(self) != before
            && let UnitRef::Player(player) = unit
        {
            self.apply_effect(Effect::SendOwnMana { player });
        }
    }

    /// A mana change of `delta` on `unit`, clamped to `0 ..= max`. Apply phase only.
    pub(super) fn change_mana(&mut self, unit: UnitRef, delta: i32) {
        if let Some(u) = self.unit_mut(unit) {
            u.mana = u.mana.saturating_add(delta).clamp(0, u.max_mana.max(0));
        }
    }

    /// The wear of one HP change on `unit`'s items (`fsd` §8): Task 22's durability port
    /// (`equipment::wear_effect`, G-P3-62): the weapons of the unit that dealt the damage, the
    /// armour of the player that took it, by the applied amount; its transaction pushes s2c 0x34/0x00
    /// in this apply pass, before the HP record. A monster wears nothing (it has no items).
    pub(super) fn wear(&mut self, unit: UnitRef, kind: WearKind, damage: i32) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(limits) = self.txn_limits(id) else {
            return;
        };
        let effect = self.players.get(id).and_then(|placed| {
            wear_effect(
                &placed.player,
                id,
                &self.content().items,
                &limits,
                kind,
                damage,
            )
        });
        if let Some(effect) = effect {
            self.apply_effect(effect);
        }
    }

    /// The wear of the gathering tool `serial` by one turn, as [`Self::wear`].
    pub(super) fn wear_tool(&mut self, id: PlayerId, serial: ItemSerial, damage: i32) {
        let Some(limits) = self.txn_limits(id) else {
            return;
        };
        let effect = self.players.get(id).and_then(|placed| {
            let items = &self.content().items;
            tool_wear_effect(&placed.player, id, items, &limits, serial, damage)
        });
        if let Some(effect) = effect {
            self.apply_effect(effect);
        }
    }

    /// Apply of [`Effect::NpcAttack`] (module documentation).
    pub(super) fn apply_npc_attack(&mut self, key: NpcKey, target: UnitRef) {
        let now = self.tick_at;
        if !matches!(target, UnitRef::Player(_)) {
            tracing::debug!(npc = ?key, ?target, "npc attack on a non-player: not built in Phase 3");
            return;
        }
        let view = self.view();
        let (Some(monster), Some(victim)) = (
            fields_of(&view, UnitRef::Npc(key)),
            fields_of(&view, target),
        ) else {
            return;
        };
        let target_ok = match target {
            UnitRef::Player(id) => self.players.get(id).is_some_and(|p| {
                p.player.can_be_attacked()
                    && p.player.unit.health > 0
                    && p.player.unit.combat.stealth.is_none()
            }),
            _ => false,
        };
        let settings = self.combat_settings();
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        // G-P3-70: the length of the type's AttackMelee montage list; no profile, no list.
        let montages = self
            .session
            .content
            .ai
            .get(npc.template)
            .map_or(0, |profile| profile.melee_attack_montage_count);
        // A stunned or frozen monster does not swing (Task 28: the freeze slot), nor a blinded one (K282).
        if !npc.is_alive() || !target_ok || npc.unit.is_frozen(now) || npc.unit.is_blinded(now) {
            return;
        }
        let mut streams = npc.unit.streams;
        let result = monster_hit(&monster, &victim, &mut streams, &settings.monster_hit);
        npc.unit.streams = streams;
        npc.unit.combat.last_basic_hit_at = Some(now);
        npc.unit.combat.target = Some(target);
        // G-P3-70: every swing, a miss included, plays its montage for the observers before the
        // hit's own records; a type without a melee montage plays none.
        if let Some(variant) = npc.draw_basic_attack_variant(montages) {
            self.apply_effect(Effect::NpcAnimation {
                npc: key,
                kind: NpcAnimationKind::BasicAttack { variant },
            });
        }
        match result {
            Ok((damage, band)) if band.lands() && damage > 0 => {
                self.apply_damage(UnitRef::Npc(key), target, damage, DamageKind::Basic, None);
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(npc = ?key, %error, "monster hit outside its domain"),
        }
    }

    /// Apply of [`Effect::EchoStateFlag`]: s2c 0x18 with `flag` and the player's actor id, to the
    /// player and its observers.
    pub(super) fn echo_state_flag(&mut self, player: PlayerId, flag: u8) {
        let now = self.tick_at;
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        let actor = placed.player.actor_id;
        let is_repeat = placed.echoed_flag.replace(flag) == Some(flag);
        // The players around know an unchanged flag already: they hear it at a limited pace.
        let is_told = !is_repeat || placed.repeated_flags.admit(now);
        let subject = UnitRef::Player(player);
        let mut receivers = vec![player];
        if is_told {
            receivers.extend(
                self.observers_of(subject)
                    .into_iter()
                    .filter(|viewer| *viewer != player),
            );
        }
        for receiver in receivers {
            self.apply_effect(Effect::SendTcp {
                unit: UnitRef::Player(receiver),
                msg: records::state_flag(actor, flag),
            });
        }
    }
}

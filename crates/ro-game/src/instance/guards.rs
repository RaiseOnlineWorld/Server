//! What a hit or a kill starts on a player by its running buffs and learned passives (Phase 4 Task
//! 38c; [`crate::buff::entry`], [`crate::magic::passive`]). Apply phase only (R-ARCH-2).
//!
//! - **A reflecting shield** (kind 25): the first weapon hit of another player that takes HP goes back
//!   as the shield's damage, and the shield ends. Monsters' hits leave it alone (its text). The damage
//!   it sends back is no weapon hit, so two shields never answer each other.
//! - **Immortal** (kind 180): no damage from players; a monster's hits land (the texts say "doesn't
//!   work on monsters").
//! - **Low HP** (kinds 176 and 177): a loss that leaves the player at 30 % or below (20 % for
//!   `Assasination`) starts its passive, unless one of the kind runs already.
//! - **`Meditate`** (kind 210): no damage at all ("absorbs all types of damages").
//! - **`Last Bastion`** (kind 248): the first hit does nothing and ends the entry; a step of a damage over
//!   time is no hit.
//! - **A hit that one of these three swallows** gives its attacker nothing (leech, drain) and takes nothing
//!   more (MP burn). Its stun and its other debuffs land all the same (`guessed (HDKO)`: a type-4 row lands
//!   on its own, `MagicEngine.cpp:4615-4626`).
//! - **`Vital Surge`** (kind 222): a share of every hit heals the attacker.
//! - **`Mana Judgment`** (kind 253): the first skill hit burns the target's MP and ends the entry.
//! - **A kill** starts `Invincible`, `Warlord's Instinct` and `Who is next`.

use std::sync::Arc;

use ro_content::{MagicDef, MagicType4};

use super::Instance;
use crate::buff::plan::{self, Source, Victim};
use crate::buff::{BuffEnd, BuffType, entry};
use crate::combat::CombatSettings;
use crate::combat::hp_change::DamageKind;
use crate::magic::passive::{self, Event};
use crate::unit::{PlayerId, UnitRef};

/// The percent base.
const PERCENT: i64 = 100;

impl Instance {
    /// Whether `to` takes no damage from `from`: immortal against players.
    pub(super) fn immortal_against(&self, to: UnitRef, from: UnitRef) -> bool {
        matches!((from, to), (UnitRef::Player(_), UnitRef::Player(_)))
            && from != to
            && self
                .unit(to)
                .is_some_and(|u| u.buffs.get(BuffType::IMMORTAL).is_some())
    }

    /// Whether the damage of `from` does nothing to `to`: it meditates, or its `Last Bastion` takes the
    /// hit, which ends that entry (module documentation), or it is a Sevenfold monster whose slot both nations
    /// hold (WP-5.7, F 22130: "the monster stops taking damage"; `event/sevenfold_slots.rs`).
    pub(super) fn takes_no_damage(&mut self, to: UnitRef, from: UnitRef, kind: DamageKind) -> bool {
        if from == to {
            return false;
        }
        if let UnitRef::Npc(npc) = to
            && self.protected_by_its_slot(npc)
        {
            return true;
        }
        let Some(buffs) = self.unit(to).map(|u| &u.buffs) else {
            return false;
        };
        if buffs.get(BuffType::MEDITATE).is_some() {
            return true;
        }
        let Some(magic) = buffs.get(BuffType::ABSORB_HIT).map(|b| b.magic) else {
            return false;
        };
        if kind == DamageKind::OverTime {
            return false;
        }
        self.remove_buff(to, BuffType::ABSORB_HIT, magic, BuffEnd::Spent);
        true
    }

    /// Whether the damage `amount` of `from` does nothing to `to`: it is immortal against `from`, meditates,
    /// or its `Last Bastion` takes the hit.
    pub(super) fn swallows(
        &mut self,
        to: UnitRef,
        from: UnitRef,
        amount: i32,
        kind: DamageKind,
    ) -> bool {
        self.immortal_against(to, from) || (amount > 0 && self.takes_no_damage(to, from, kind))
    }

    /// A hit of `from` that took `damage` HP from `on` (after the target's own reductions) landed: `Vital Surge` heals, and `Mana Judgment`
    /// burns by a skill hit (at most `ManaBurnCap` 2000, its text).
    pub(super) fn hit_dealt(&mut self, from: UnitRef, on: UnitRef, damage: i32, kind: DamageKind) {
        let content = Arc::clone(&self.session.content);
        let Some(buffs) = self.unit(from).map(|u| &u.buffs) else {
            return;
        };
        if buffs.is_empty() {
            return;
        }
        let share = |percent: i32| {
            let part = i64::from(damage.max(0)).saturating_mul(i64::from(percent)) / PERCENT;
            i32::try_from(part).unwrap_or(i32::MAX)
        };
        let healed = share(entry::healing_hits_percent(buffs, &content.magic));
        let burnt = share(entry::mana_burn_percent(buffs, &content.magic));
        let judgment = buffs.get(BuffType::MANA_BURN_HIT).map(|b| b.magic);
        if healed > 0 {
            self.apply_hp(Some(from), from, healed, kind);
        }
        if let Some(magic) = judgment.filter(|_| kind == DamageKind::Skill) {
            let cap = CombatSettings::from_mechanics(&content.mechanics).mana_burn_cap;
            self.remove_buff(from, BuffType::MANA_BURN_HIT, magic, BuffEnd::Spent);
            self.move_mana(on, burnt.min(cap).saturating_neg());
        }
    }

    /// The weapon hit of `from` on `on` landed: a reflecting shield that still stands sends it back.
    pub(super) fn reflect_hit(&mut self, from: UnitRef, on: UnitRef) {
        if !matches!((from, on), (UnitRef::Player(_), UnitRef::Player(_))) || from == on {
            return;
        }
        let content = Arc::clone(&self.session.content);
        let Some(unit) = self.unit(on) else {
            return;
        };
        let Some(shield) = unit.buffs.get(BuffType::REFLECT_HIT).map(|b| b.magic) else {
            return;
        };
        let Some(amount) = entry::reflected(&unit.buffs, &content.magic) else {
            return;
        };
        self.remove_buff(on, BuffType::REFLECT_HIT, shield, BuffEnd::Spent);
        self.apply_damage(on, from, amount, DamageKind::Skill, Some(shield));
    }

    /// `unit` lost HP and lives: its passives of low HP start ([`passive::started`]).
    pub(super) fn low_health_passive(&mut self, unit: UnitRef) {
        let Some(u) = self.unit(unit).filter(|u| u.health > 0) else {
            return;
        };
        let event = Event::HealthLost {
            health: u.health,
            max_health: u.max_health,
        };
        self.start_passives(unit, event);
    }

    /// `killer` killed another unit: its passives of a kill start.
    pub(super) fn kill_passive(&mut self, killer: UnitRef) {
        self.start_passives(killer, Event::Kill);
    }

    /// Puts the rows of `unit`'s learned passives that `event` starts on it. One of a kind that runs
    /// already, or that started less than its `ReCastTime` ago, starts nothing.
    fn start_passives(&mut self, unit: UnitRef, event: Event) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let Some(player) = self.players.get(id).map(|placed| &placed.player) else {
            return;
        };
        for (def, row) in passive::started(player, event, &content) {
            self.start_passive(id, def, row);
        }
    }

    /// Starts one passive of player `id` ([`Self::start_passives`]).
    fn start_passive(&mut self, id: PlayerId, def: &MagicDef, row: &MagicType4) {
        let unit = UnitRef::Player(id);
        let magic = def.base.magic_id;
        let now = self.tick_at;
        let Some(player) = self.players.get(id).map(|placed| &placed.player) else {
            return;
        };
        if player.unit.buffs.get(BuffType(row.buff_type)).is_some()
            || player.unit.combat.cooldowns.until(magic, now).is_some()
        {
            return;
        }
        let source = Source {
            caster: unit,
            magic,
            offensive: false,
            status_rate: None,
        };
        let victim = Victim {
            who: unit,
            unit: &player.unit,
            fields: None,
        };
        // Nothing is rolled for a buff on oneself: the stream stays as it is.
        let mut stream = player.unit.streams.a;
        let duration = plan::duration_of(row);
        let Ok(buff) = plan::victim(&source, row, &victim, duration, now, &mut stream) else {
            return;
        };
        if !def.base.cooldown.is_zero()
            && let Some(u) = self.unit_mut(unit)
        {
            let until = crate::deadline::lock_until(now, def.base.cooldown);
            u.combat.cooldowns.stamp(magic, until);
        }
        self.apply_buff(unit, buff);
    }
}

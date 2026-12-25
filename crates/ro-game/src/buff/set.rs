//! The active buffs of a unit (plan Phase 3 Task 28; study S22, `magst` §4.1, §4.2): one entry per
//! [`BuffType`], each holding the exact amounts it wrote into the inputs, so that a removal subtracts
//! exactly what the entry added and an equipment change in between cannot corrupt the stats
//! (`Unit.h:845-917`, `:1427-1475`; HDKO's −770 HP bug). Changed only in apply (R-ARCH-2).

use std::collections::BTreeMap;
use std::time::Instant;

use ro_content::MagicId;

use super::BuffType;
use super::speed::{SpeedChange, fold};
use crate::movement::SpeedSlot;
use crate::player::Stats;
use crate::unit::UnitRef;

/// The amounts one entry wrote into the inputs the ported bodies read (`fad` §0.3; [`super::fields`]).
/// A percent column that has a percent input is stored as the delta of that input; one that has none
/// (the maximum HP percent) was turned into an absolute amount when the buff was applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AppliedAmounts {
    /// `m_b{Str,Sta,Dex,Int,Cha}StatsSkillBonus` (observed: `Strength of the Beast` STR +30).
    pub stats: Stats,
    /// The maximum HP added: a player's flat HP slot of the recalc (`fad` HP body), a monster's
    /// maximum HP (observed: `Chosen` +2000).
    pub max_health: i32,
    /// The flat defence: a player's `m_BonusDefance` (observed: `Shelter` +300), a monster's
    /// `m_sACAmount`.
    pub defence: i32,
    /// The delta of `m_sACPercent` (neutral 100; observed: `Torture` 70 on a monster).
    pub defence_percent: i32,
    /// The delta of `m_sACPercentSecondary` (neutral 0; observed: `Undying` +20).
    pub defence_percent_secondary: i32,
    /// The delta of `OPEN(+0x14DC)`, the final percent of the attack (neutral 100; observed:
    /// `Aarvad's Myth` 150 on the displayed attack). The client's type-4 handler keeps the attack
    /// buff's percent in this byte of `MMO_Native_Player` (P9-168,
    /// `docs/phase-9/re-p9-168-169-type4-buff-fields.md`); its name is still open.
    pub attack_percent: i32,
    /// `m_bAddWeaponDamage` (`guessed (HDKO)`: the basic attack scroll).
    pub weapon_damage: i32,
    /// `m_sAddArmourAc` (`guessed (HDKO)`: the basic defence scroll).
    pub armour_defence: i32,
    /// The delta of `m_bPctArmourAc` (neutral 100; `guessed (HDKO)`).
    pub armour_defence_percent: i32,
    /// The six resistances added (fire, cold, lightning, magic, disease, poison; `guessed (HDKO)`).
    pub resistances: [i32; 6],
    /// The delta of `m_byDaggerRAmount` and `m_byBowRAmount` (neutral 100; `guessed (HDKO)`).
    pub weapon_kind_percent: i32,
    /// The percent added to the experience of a monster's kill ([`super::gains`]; no input of the recalc).
    pub experience_percent: i32,
    /// The battle points added to a rewarded kill of a player ([`super::gains`]).
    pub battle_points: i32,
    /// The percent added to the gold of a loot box entry ([`super::gains`]).
    pub gold_percent: i32,
    /// The maximum MP added: the flat MP slot of the recalc (`guessed`; `Skipjack`).
    pub max_mana: i32,
    /// `Frenzy`'s attack percent, whose gain stops at [`Self::attack_gain_cap`] (`guessed`).
    pub capped_attack_percent: i32,
    /// The most attack [`Self::capped_attack_percent`] adds; 0 with it 0.
    pub attack_gain_cap: i32,
    /// The delta of the magic power of the guessed magic damage (neutral 100; `guessed (HDKO)`:
    /// `sMagicAmount`).
    pub magic_power: i32,
    /// The percent added to each of the six resistances (neutral 0; `guessed`).
    pub resistance_percent: [i32; 6],
    /// The skill row of the weapon-kind block (`m_sSkillDaggerR` …), by `WeaponColumn`.
    pub weapon_defence: [i32; 7],
    /// The percent taken from the own row of the weapon-kind block (`OPEN(+0x14F4)`; `guessed`).
    pub weapon_defence_reduction: i32,
    /// The defence against a staff ([`crate::combat::CombatFields::staff_defence`]; `guessed`).
    pub staff_defence: i32,
    /// The attack percent against every monster (`+0x29B2 + 252`; `guessed`).
    pub attack_against_monsters: i32,
    /// The defence percent against every monster (`+0x2AB1 + 252`; `guessed`).
    pub defence_against_monsters: i32,
    /// Above 0: `m_bBlockMagic` is set.
    pub block_magic: i32,
    /// The percent a profession's food or scroll adds to its profession's speed, experience or success
    /// ([`super::profession`]; no input of the recalc).
    pub profession_percent: i32,
}

impl AppliedAmounts {
    /// `self + other`, saturating per input (R-RUST-3).
    pub fn plus(&self, other: &Self) -> Self {
        let s = &self.stats;
        let o = &other.stats;
        let mut resistances = self.resistances;
        for (r, add) in resistances.iter_mut().zip(other.resistances) {
            *r = r.saturating_add(add);
        }
        let mut resistance_percent = self.resistance_percent;
        for (r, add) in resistance_percent.iter_mut().zip(other.resistance_percent) {
            *r = r.saturating_add(add);
        }
        let mut weapon_defence = self.weapon_defence;
        for (r, add) in weapon_defence.iter_mut().zip(other.weapon_defence) {
            *r = r.saturating_add(add);
        }
        Self {
            stats: Stats {
                strength: s.strength.saturating_add(o.strength),
                stamina: s.stamina.saturating_add(o.stamina),
                dexterity: s.dexterity.saturating_add(o.dexterity),
                intelligence: s.intelligence.saturating_add(o.intelligence),
                charisma: s.charisma.saturating_add(o.charisma),
            },
            max_health: self.max_health.saturating_add(other.max_health),
            defence: self.defence.saturating_add(other.defence),
            defence_percent: self.defence_percent.saturating_add(other.defence_percent),
            defence_percent_secondary: self
                .defence_percent_secondary
                .saturating_add(other.defence_percent_secondary),
            attack_percent: self.attack_percent.saturating_add(other.attack_percent),
            weapon_damage: self.weapon_damage.saturating_add(other.weapon_damage),
            armour_defence: self.armour_defence.saturating_add(other.armour_defence),
            armour_defence_percent: self
                .armour_defence_percent
                .saturating_add(other.armour_defence_percent),
            resistances,
            weapon_kind_percent: self
                .weapon_kind_percent
                .saturating_add(other.weapon_kind_percent),
            experience_percent: self
                .experience_percent
                .saturating_add(other.experience_percent),
            battle_points: self.battle_points.saturating_add(other.battle_points),
            gold_percent: self.gold_percent.saturating_add(other.gold_percent),
            max_mana: self.max_mana.saturating_add(other.max_mana),
            capped_attack_percent: self
                .capped_attack_percent
                .saturating_add(other.capped_attack_percent),
            attack_gain_cap: self.attack_gain_cap.saturating_add(other.attack_gain_cap),
            magic_power: self.magic_power.saturating_add(other.magic_power),
            resistance_percent,
            weapon_defence,
            weapon_defence_reduction: self
                .weapon_defence_reduction
                .saturating_add(other.weapon_defence_reduction),
            staff_defence: self.staff_defence.saturating_add(other.staff_defence),
            attack_against_monsters: self
                .attack_against_monsters
                .saturating_add(other.attack_against_monsters),
            defence_against_monsters: self
                .defence_against_monsters
                .saturating_add(other.defence_against_monsters),
            block_magic: self.block_magic.saturating_add(other.block_magic),
            profession_percent: self
                .profession_percent
                .saturating_add(other.profession_percent),
        }
    }

    /// Whether the entry wrote nothing.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The sum of every entry's [`AppliedAmounts`]: the inputs the recalc and the damage bodies read
/// ([`super::fields::write`]).
pub type BuffTerms = AppliedAmounts;

/// One active buff or debuff (study S22).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buff {
    /// The skill.
    pub magic: MagicId,
    /// Its `BuffType`: the key of the set.
    pub kind: BuffType,
    /// When it ends (the tick's clock).
    pub ends_at: Instant,
    /// Who cast it.
    pub caster: UnitRef,
    /// The exact amounts it wrote.
    pub applied: AppliedAmounts,
    /// A debuff (a second one of the kind refreshes it) or a buff (a second one is refused).
    pub debuff: bool,
    /// The row's `Speed` (`movement_speed_percent`, 100 = unchanged): s2c 0x23's `speed`, and the
    /// slot value of a speed kind.
    pub speed_percent: i32,
}

/// Why a buff ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffEnd {
    /// Its time ran out.
    Expired,
    /// Its unit died (`guessed (HDKO)`; observed: every buff of the dead Priest ended in the death
    /// frame, `official-session-mining.md` §9).
    Death,
    /// A debuff of the same kind replaced it.
    Replaced,
    /// The player cancelled it (c2s 0x22).
    Cancelled,
    /// A cure removed it (Task 31, type-5 kind 7): a negative entry.
    Cured,
    /// A hit woke the sleeping monster (Task 31, type-7 sleep: Rise's rule).
    Woken,
    /// It did what it was there for: a shield sent its hit back, a skill took its cooldown's place
    /// (Phase 4 Task 38c).
    Spent,
    /// The player's job changed: the old job's own skills end (Phase 4 Task 34, `guessed`).
    JobChanged,
}

impl BuffEnd {
    /// The log value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expired => "expired",
            Self::Death => "death",
            Self::Replaced => "replaced",
            Self::Cancelled => "cancelled",
            Self::Cured => "cured",
            Self::Woken => "woken",
            Self::Spent => "spent",
            Self::JobChanged => "job_changed",
        }
    }
}

/// What [`BuffSet::apply`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffChange {
    /// The entry is in the set; `replaced` is the debuff of the same kind it refreshed.
    Applied {
        /// The kind.
        kind: BuffType,
        /// The entry it replaced.
        replaced: Option<Buff>,
    },
    /// A buff of a kind already active (or a speed-up while a slow runs): refused, the old entry
    /// keeps running (`guessed (HDKO)`: `ME:3560-3569`, `ME:6298-6303`).
    Refused {
        /// The kind.
        kind: BuffType,
    },
    /// The entry ended.
    Removed(Buff),
}

/// The active buffs of a unit (module documentation). Small and ordered by kind, so iteration is
/// deterministic (spec 9.5).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BuffSet {
    entries: BTreeMap<BuffType, Buff>,
    /// The last change of a speed kind: what [`fold`] reads (study S23).
    last_speed: SpeedChange,
}

impl BuffSet {
    /// The entry of `kind`.
    pub fn get(&self, kind: BuffType) -> Option<&Buff> {
        self.entries.get(&kind)
    }

    /// Whether the unit has no buff: the expiry pass skips it at once.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The entries, by kind.
    pub fn iter(&self) -> impl Iterator<Item = &Buff> {
        self.entries.values()
    }

    /// Whether `buff` would be refused now: a buff (not a debuff) of a kind already active, or a
    /// speed-up while a slow runs (`guessed (HDKO)`: `ME:3560-3569`); the reverse, a slow on a
    /// sped-up unit, is allowed.
    pub fn refuses(&self, kind: BuffType, debuff: bool) -> bool {
        if debuff {
            return false;
        }
        // A speed-up whose speed another speed kind took away and gave back to nobody (the client's one
        // factor goes to 1.0 when a slow ends, RE-15) may be cast again: a `Dash` of 10 minutes would
        // otherwise stand without its speed until the player cancels it (guessed, Phase 4 Task 38c).
        let idle = kind == BuffType::SPEED && self.last_speed == SpeedChange::Reset;
        (self.entries.contains_key(&kind) && !idle)
            || (kind == BuffType::SPEED && self.entries.contains_key(&BuffType::SLOW))
    }

    /// Adds `buff` (module documentation): a buff of an active kind is refused and the old entry
    /// keeps running; a debuff of an active kind replaces it (a refresh).
    pub fn apply(&mut self, buff: Buff) -> BuffChange {
        let kind = buff.kind;
        if self.refuses(kind, buff.debuff) {
            return BuffChange::Refused { kind };
        }
        let replaced = self.entries.insert(kind, buff);
        if kind.sets_speed_factor() {
            self.last_speed = SpeedChange::Assigned(kind);
        }
        BuffChange::Applied { kind, replaced }
    }

    /// Removes the entry of `kind`, if any. A speed kind's removal resets the slot (the verified
    /// client rule, `gap1` G-P3-14).
    pub fn remove(&mut self, kind: BuffType) -> Option<Buff> {
        let removed = self.entries.remove(&kind)?;
        if kind.sets_speed_factor() {
            self.last_speed = SpeedChange::Reset;
        }
        Some(removed)
    }

    /// The entries that end at `now` (compute reads them; apply removes them).
    pub fn due(&self, now: Instant) -> impl Iterator<Item = &Buff> + '_ {
        self.entries.values().filter(move |b| b.ends_at <= now)
    }

    /// Whether a slow, a stun or a freeze runs: then the player's own cancel of a speed buff is
    /// ignored, so that it frees from none of them (review I-1; registered).
    pub fn holds_speed_down(&self) -> bool {
        self.entries
            .keys()
            .any(|kind| *kind == BuffType::SLOW || kind.is_lock())
    }

    /// Removes every entry that ended at `now`.
    pub fn expire(&mut self, now: Instant) -> Vec<BuffChange> {
        let due: Vec<BuffType> = self.due(now).map(|b| b.kind).collect();
        due.into_iter()
            .filter_map(|kind| self.remove(kind).map(BuffChange::Removed))
            .collect()
    }

    /// The sum of the entries' amounts: the inputs the bodies read.
    pub fn terms(&self) -> BuffTerms {
        self.entries
            .values()
            .fold(AppliedAmounts::default(), |sum, b| sum.plus(&b.applied))
    }

    /// The movement layer's speed slot ([`fold`] of the set and its last speed change).
    pub fn speed(&self) -> SpeedSlot {
        fold(self, self.last_speed)
    }

    /// The last speed change.
    pub fn last_speed(&self) -> SpeedChange {
        self.last_speed
    }
}

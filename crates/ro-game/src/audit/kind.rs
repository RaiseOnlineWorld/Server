//! The kinds of effect parts and their ids. The id is what a coverage marker of a test names
//! (`// covers-skill: heal`), what the matrix groups by, and what the source table
//! (`data/skill-matrix/sources.toml`) is keyed by.

use std::fmt;

/// A kind of effect part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PartKind {
    /// A weapon hit of type 1 on one target.
    MeleeHit,
    /// A weapon hit of type 1 on every enemy around the target.
    MeleeArea,
    /// An arrow or thrown weapon (type 2).
    ArrowHit,
    /// The six arrow-area skills: a type-3 row dealt through the type-2 leg.
    ArrowArea,
    /// Magic damage at once.
    Damage,
    /// HP restored at once.
    Heal,
    /// MP restored at once.
    Mana,
    /// MP taken at once.
    ManaBurn,
    /// Damage over time.
    DamageOverTime,
    /// HP restored over time.
    HealOverTime,
    /// MP restored over time.
    ManaOverTime,
    /// HP and MP restored over time.
    RestoreOverTime,
    /// The part of a drain that heals the caster.
    Drain,
    /// The caster's own HP given up.
    Sacrifice,
    /// A type-3 row whose direct type has no model: the number.
    DirectType(i32),
    /// A buff or debuff: its `BuffType`.
    Buff(i32),
    /// The same buff on a monster, where it differs from the one on a player.
    BuffOnMonster(i32),
    /// The stun row a skill does not name.
    HiddenStun,
    /// Another type-4 row a skill does not name: its `BuffType`.
    UnnamedBuff(i32),
    /// Negative effects removed.
    Cure,
    /// A dead friend revived.
    Resurrect,
    /// The dead caster revived.
    SelfRevive,
    /// Another type-5 kind.
    CureKind(i32),
    /// A transformation.
    Transform,
    /// The monster attacks the caster.
    Taunt,
    /// The monster sleeps.
    Sleep,
    /// Another type-7 control.
    ControlKind(i32),
    /// A warp: its `warp_type`.
    Warp(i32),
    /// Invisibility: its `state_change`.
    Stealth(i32),
    /// Invisible enemies seen.
    Detection,
    /// An actor placed on the ground (trap, aura, shield).
    PlacedActor,
    /// A mount.
    Mount,
    /// A pet.
    Pet,
    /// An emote.
    Emote,
    /// A dash.
    Dash,
    /// Monsters summoned.
    MonsterSummon,
    /// Another type-18 action: the number.
    Action(i32),
    /// What a charge trigger executes.
    ChargeTrigger,
    /// The members of the caster's party beside the caster.
    PartyMembers,
    /// A passive that lowers the damage taken.
    PassiveDamageTaken,
    /// A passive that raises a value of the recalc.
    PassiveStats,
    /// A passive nothing reads.
    Passive,
    /// An effect type without a row.
    MissingRow(u8),
}

impl fmt::Display for PartKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::DirectType(n) => return write!(f, "direct-type-{n}"),
            Self::Buff(n) => return write!(f, "buff-{n}"),
            Self::BuffOnMonster(n) => return write!(f, "buff-{n}-monster"),
            Self::UnnamedBuff(n) => return write!(f, "unnamed-buff-{n}"),
            Self::CureKind(n) => return write!(f, "cure-kind-{n}"),
            Self::ControlKind(n) => return write!(f, "control-kind-{n}"),
            Self::Warp(n) => return write!(f, "warp-{n}"),
            Self::Stealth(n) => return write!(f, "stealth-{n}"),
            Self::Action(n) => return write!(f, "action-{n}"),
            Self::MissingRow(n) => return write!(f, "missing-row-type-{n}"),
            Self::MeleeHit => "melee-hit",
            Self::MeleeArea => "melee-area",
            Self::ArrowHit => "arrow-hit",
            Self::ArrowArea => "arrow-area",
            Self::Damage => "damage",
            Self::Heal => "heal",
            Self::Mana => "mana",
            Self::ManaBurn => "mana-burn",
            Self::DamageOverTime => "damage-over-time",
            Self::HealOverTime => "heal-over-time",
            Self::ManaOverTime => "mana-over-time",
            Self::RestoreOverTime => "restore-over-time",
            Self::Drain => "drain",
            Self::Sacrifice => "sacrifice",
            Self::HiddenStun => "hidden-stun",
            Self::Cure => "cure",
            Self::Resurrect => "resurrect",
            Self::SelfRevive => "self-revive",
            Self::Transform => "transform",
            Self::Taunt => "taunt",
            Self::Sleep => "sleep",
            Self::Detection => "detection",
            Self::PlacedActor => "placed-actor",
            Self::Mount => "mount",
            Self::Pet => "pet",
            Self::Emote => "emote",
            Self::Dash => "dash",
            Self::MonsterSummon => "monster-summon",
            Self::ChargeTrigger => "charge-trigger",
            Self::PartyMembers => "party-members",
            Self::PassiveDamageTaken => "passive-damage-taken",
            Self::PassiveStats => "passive-stats",
            Self::Passive => "passive",
        };
        f.write_str(name)
    }
}

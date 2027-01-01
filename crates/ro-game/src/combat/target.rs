//! The target rules of an attack (plan Phase 3 Task 24, Q1, K111): alive (`isDead`), not under
//! spawn protection (a blinking player is neither attacker nor target), not the attacker itself,
//! and hostile by faction and the zone's PvP rule. The instance resolves the target in the same
//! instance and in the attacker's view before it asks ([`super::attack::on_request`]).
//!
//! **Q1's class reduction is the body's class terms** (`GetDamage`'s `÷ 2`, the target-class columns
//! of a type-1 or type-2 row, the per-class bonus percents and `m_bAttackPassive<class>Amount`):
//! no separate class percent is applied here (`content.class_reduce` holds only the shield rate,
//! Task 22).

use ro_content::ZoneDefinition;

use super::stats::CombatFields;
use crate::duel::{Relation, relation};
use crate::event::side::may_fight;
use crate::unit::{Faction, Life, Unit, UnitRef};

/// The zone's PvP rule (`content.zone_definition`, Phase 2 `ZoneTable`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ZoneRules {
    /// `is_attack_same_nation`: players of one nation may fight.
    pub attack_same_nation: bool,
    /// `is_attack_other_nation`: players of the two nations may fight.
    pub attack_other_nation: bool,
}

impl ZoneRules {
    /// The rules of `zone`.
    pub fn of(zone: &ZoneDefinition) -> Self {
        Self {
            attack_same_nation: zone.is_attack_same_nation,
            attack_other_nation: zone.is_attack_other_nation,
        }
    }
}

/// One side of an attack as the gates read it.
#[derive(Debug, Clone, Copy)]
pub struct Combatant<'a> {
    /// Which unit of the instance it is (review m-7: the self test compares these).
    pub who: UnitRef,
    /// The unit core: position, life, faction, combat state.
    pub unit: &'a Unit,
    /// The fields the damage bodies read.
    pub fields: &'a CombatFields,
    /// `can_attack()` of a player (false while it blinks, K111); true for an NPC.
    pub can_attack: bool,
    /// `can_be_attacked()` of a player (false while it blinks, K111); true for an NPC.
    pub can_be_attacked: bool,
    /// The unit sits.
    pub sitting: bool,
}

/// Why a target is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetRefusal {
    /// The target is dead or a corpse.
    Dead,
    /// The target is under spawn protection (K111).
    Protected,
    /// The attacker named itself.
    Itself,
    /// The target is not hostile: the same side, or players the zone's PvP rule keeps apart.
    Friendly,
    /// The target is not in the instance or not in the attacker's view.
    Gone,
    /// The target is stealthed and the attacker detects no stealth (Task 31, type 9).
    Hidden,
}

impl TargetRefusal {
    /// The log value of the refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dead => "target_dead",
            Self::Protected => "target_protected",
            Self::Itself => "target_itself",
            Self::Friendly => "target_friendly",
            Self::Gone => "target_gone",
            Self::Hidden => "target_hidden",
        }
    }
}

/// Whether `attacker` may attack `target` under `rules`.
///
/// # Errors
/// The refusal.
pub fn validate(
    attacker: &Combatant<'_>,
    target: &Combatant<'_>,
    rules: &ZoneRules,
) -> Result<(), TargetRefusal> {
    if attacker.who == target.who {
        return Err(TargetRefusal::Itself);
    }
    if matches!(target.unit.life, Life::Dead { .. }) || target.fields.is_dead() {
        return Err(TargetRefusal::Dead);
    }
    if !target.can_be_attacked {
        return Err(TargetRefusal::Protected);
    }
    // A duel comes before the zone's rule (Phase 7 Task 19): its two are enemies anywhere, and nobody
    // else fights them (K304 (2)).
    match relation((attacker.who, attacker.unit), (target.who, target.unit)) {
        Relation::Opponents => return Ok(()),
        Relation::Apart => return Err(TargetRefusal::Friendly),
        Relation::Unbound => {}
    }
    // Then the sides of an event's room (Phase 7 Task 6): the nations do not matter there.
    if let (UnitRef::Player(_), UnitRef::Player(_)) = (attacker.who, target.who) {
        let sides = (
            attacker.unit.combat.event_side,
            target.unit.combat.event_side,
        );
        match may_fight(sides.0, sides.1) {
            Some(true) => return Ok(()),
            Some(false) => return Err(TargetRefusal::Friendly),
            None => {}
        }
    }
    if hostile(
        attacker.fields,
        attacker.unit.faction,
        target.fields,
        target.unit.faction,
        rules,
    ) {
        Ok(())
    } else {
        Err(TargetRefusal::Friendly)
    }
}

/// Whether `attacker` may pick `target` as its single target (Task 31): [`validate`], and a stealthed
/// target only when the attacker detects it. An area takes every unit [`validate`] accepts, a
/// stealthed one included, whose stealth the damage then ends (fix round 1 I-3, `guessed (HDKO)`:
/// HDKO's `ResolveVictims`, `MagicEngine.cpp:1530-1556`, has no stealth filter, and the client drops
/// its own stealth on damage).
///
/// # Errors
/// The refusal.
pub fn select(
    attacker: &Combatant<'_>,
    target: &Combatant<'_>,
    rules: &ZoneRules,
) -> Result<(), TargetRefusal> {
    validate(attacker, target, rules)?;
    if target.unit.hidden_from(attacker.unit) {
        return Err(TargetRefusal::Hidden);
    }
    Ok(())
}

/// Whether `a` (of faction `fa`) and `t` (of `ft`) are enemies: a player and a monster always
/// (every spawned NPC of Phase 3 is a monster of [`Faction::MONSTER`]), except a player and a guard tower
/// of the player's own nation (Phase 11 BATCH21-M: a tower protects its nation, RE 4f415f05c; that a
/// player cannot hit a tower of the own nation either is `guessed`); two players by the zone's rule for
/// their nations; two monsters never.
fn hostile(
    a: &CombatFields,
    fa: Faction,
    t: &CombatFields,
    ft: Faction,
    rules: &ZoneRules,
) -> bool {
    match (a.is_player(), t.is_player()) {
        (true, true) => {
            if fa == ft {
                rules.attack_same_nation
            } else {
                rules.attack_other_nation
            }
        }
        (true, false) => !guards(ft, fa),
        (false, true) => !guards(fa, ft),
        (false, false) => false,
    }
}

/// Whether an NPC of faction `npc` guards a player of faction `player`: an NPC of a nation (a guard tower; every
/// other NPC is of [`Faction::MONSTER`]) and the player of that nation.
fn guards(npc: Faction, player: Faction) -> bool {
    npc != Faction::MONSTER && npc == player
}

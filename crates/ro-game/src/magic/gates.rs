//! The gates of the cast validation that read the caster's player and the target
//! ([`super::cast::validate`], `magst` §2.2): the area skill rule (1), the weapon (7), the active buff
//! (8, Task 28), the relationship router (10) and the HP of a sacrifice (12, Task 25b). Whether the skill
//! is active (3) is [`super::active`].

use std::time::Instant;

use glam::Vec3;
use ro_content::{MagicDef, MagicId, MagicTable, SkillRuleList};
use ro_protocol::enums::SkillMoral;

use super::cast::{CastRefusal, CastTarget, Caster, Resolved, TYPE_ARROW, TYPE_MELEE, is_area};
use super::type3;
use crate::buff::BuffType;
use crate::combat::CombatFields;
use crate::combat::stats::ClassCategory;
use crate::combat::target::{self, Combatant, TargetRefusal};
use crate::instance::InstanceView;
use crate::player::Player;
use crate::unit::{Life, Unit, UnitRef};

/// `item_group` of a dagger, a bow and a staff (`magic.md` 2a, guessed: `EItemClass / 10`).
const WEAPON_GROUPS: [i32; 3] = [1, 7, 11];
/// `Kind / 10` is the weapon group of a worn item (`EItemClass / 10`).
const KIND_GROUP_DIVISOR: u8 = 10;
/// `Blink` of the mount race: the default skill of `L_MountRace` (`content.event_default_skill`, key
/// ('L_MountRace', 0); `docs/protocol/skills/items-other.md`), a 20 m forward warp. K329 exempts it from
/// the mount rule ([`mounted`]).
const MOUNT_RACE_BLINK: MagicId = MagicId(29_960_744);

/// Gate 1 (K140 U-3; `content.map_region_skill_rule`, G-P3-34): inside a special skill area of the
/// instance's level, a skill on the blocked list of the caster's class is refused, and a non-empty
/// enabled list restricts the casts to its skills. The caster's place decides, when the cast opens and
/// when it lands; where the target stands does not matter.
pub(super) fn area_rule(
    view: &InstanceView<'_>,
    owner: &Player,
    magic: &MagicDef,
    position: Vec3,
) -> Result<(), CastRefusal> {
    let content = view.content();
    // The level the instance runs, an event or rotation level too (Phase 4 audit C-7).
    let Some(level_path) = view.level_path() else {
        return Ok(());
    };
    let Some(class) = character_class(u8::from(owner.class)) else {
        return Ok(());
    };
    for area in content.skill_areas.areas_in(level_path) {
        if !area.contains(position) {
            continue;
        }
        if area.is_blocked(class, magic.base.magic_id) {
            return Err(CastRefusal::AreaRule);
        }
        let enabled = area.skills(SkillRuleList::Enabled, class);
        if !enabled.is_empty() && !enabled.contains(&magic.base.magic_id) {
            return Err(CastRefusal::AreaRule);
        }
    }
    Ok(())
}

/// Gate 1b (PN 10.0.6 item 11): where the castle war runs, a skill of its `refused_skills` is refused, and one of its
/// `refused_on_war_objects` cast at a gate of the castle or its monument (`event::castle_war::combat`). The refusal is
/// the area rule's (`guessed`).
pub(super) fn castle_war_rule(
    view: &InstanceView<'_>,
    magic: &MagicDef,
    target: CastTarget,
) -> Result<(), CastRefusal> {
    use crate::event::castle_war::combat;

    let Some(zone) = view.zone() else {
        return Ok(());
    };
    let is_running = zone
        .castle_war
        .as_ref()
        .is_some_and(|war| war.runs_on(zone.zone, &zone.level_path));
    if !is_running {
        return Ok(());
    }
    let Some(config) = combat::config_on(view.content(), &zone.level_path) else {
        return Ok(());
    };
    let at_war_object = match target {
        CastTarget::Unit(UnitRef::Npc(key)) => is_war_object(view, key),
        _ => false,
    };
    if combat::refuses(config, magic.base.magic_id, at_war_object) {
        Err(CastRefusal::AreaRule)
    } else {
        Ok(())
    }
}

/// Gate 1d (P11-101): where Titan's Arena's fight runs, a skill of its `refused_skills` is refused (official forum
/// thread 20957: Bloodlust; PN 10.0.6: the Stealth Potion; `event::titan_combat`). The refusal is the area rule's
/// (`guessed`).
pub(super) fn titan_arena_rule(
    view: &InstanceView<'_>,
    magic: &MagicDef,
) -> Result<(), CastRefusal> {
    if view.five_clan_refuses(magic.base.magic_id) {
        Err(CastRefusal::AreaRule)
    } else {
        Ok(())
    }
}

/// Whether the NPC `key` is a gate of the castle (its door state, CW-DOOR) or the castle's monument (its spawner's
/// class).
fn is_war_object(view: &InstanceView<'_>, key: crate::npc::NpcKey) -> bool {
    let Some(npc) = view.npc(key) else {
        return false;
    };
    npc.net.gate.is_some()
        || view
            .spawns()
            .point_of(&npc.spawn.point)
            .is_some_and(|point| point.class == ro_content::SpawnerClass::CastleWarCrystal)
}

/// The rule lists' class (`CharacterClass`) of a `PlayerClass` byte.
pub(crate) fn character_class(class: u8) -> Option<ro_content::CharacterClass> {
    use ro_content::CharacterClass;
    match ClassCategory::of(class) {
        ClassCategory::Warrior => Some(CharacterClass::Warrior),
        ClassCategory::Rogue => Some(CharacterClass::Rogue),
        ClassCategory::Mage => Some(CharacterClass::Mage),
        ClassCategory::Priest => Some(CharacterClass::Priest),
        ClassCategory::Other => None,
    }
}

/// Whether `magic` is the use of an item (a potion, a scroll, a food): no class and an item used up. A class
/// skill that uses up arrows has a class.
pub(crate) fn is_item_use(magic: &MagicDef) -> bool {
    magic.base.class.is_none() && magic.base.required_item.is_some()
}

/// Gate 7: a skill of `item_group` 1, 7 or 11 needs a worn weapon of that group (`Kind / 10`) in a
/// weapon slot; every other value passes (0 and 9 are open, registered).
pub(super) fn weapon(fields: &CombatFields, item_group: i32) -> Result<(), CastRefusal> {
    if !WEAPON_GROUPS.contains(&item_group) {
        return Ok(());
    }
    let worn = [&fields.equipment.right, &fields.equipment.left];
    let has = worn
        .iter()
        .any(|w| w.item_num != 0 && i32::from(w.row.kind / KIND_GROUP_DIVISOR) == item_group);
    if has {
        Ok(())
    } else {
        Err(CastRefusal::WeaponMissing)
    }
}

/// Gate 3, the entries that forbid skills: `Meditate` every one ("Cannot use any skill on meditation
/// mode"); a silenced caster uses no weapon skill (`Kaleb's Silence`:
/// "not let him to use any melee skill for 5 seconds. Doesn't affect spells"; `Type1` 1, an arrow is no
/// melee skill, guessed), and one that cannot teleport no skill that teleports it ([`teleports_caster`];
/// `TP Block`: "Blocks players in the selected area from teleporting"; that this holds for every such skill
/// is guessed). A blinded caster uses no skill until the blind ends (K281), refused as a stunned one (no
/// official reply is known: guessed), and judged again at the landing's apply like the others; the use of
/// an item (a potion, a scroll) still goes through (K282).
pub(crate) fn debuffed(
    unit: &Unit,
    magic: &MagicDef,
    table: &MagicTable,
    now: Instant,
) -> Result<(), CastRefusal> {
    if unit.buffs.get(BuffType::MEDITATE).is_some() {
        return Err(CastRefusal::CannotAct);
    }
    if unit.is_blinded(now) && !is_item_use(magic) {
        return Err(CastRefusal::CannotAct);
    }
    if magic.base.first_effect_type == TYPE_MELEE && unit.holds_buff(BuffType::SILENCE, now) {
        return Err(CastRefusal::Silenced);
    }
    if teleports_caster(magic, table) && unit.holds_buff(BuffType::NO_TELEPORT, now) {
        return Err(CastRefusal::NoTeleport);
    }
    Ok(())
}

/// Gate 3 (K323, the user 2026-12-25: "Hiç skill yok"): a rider casts no skill. The client does not gate
/// it (its skill-slot gate reads no `IsMount`, RE 4518cbf8e), so the server refuses. A mount or pet
/// skill passes, so that the rider gets off, changes its mount and calls or dismisses its pet (K221's
/// entries). The use of an item that is no attack passes too (a potion, a scroll), while a thrown or
/// offensive item is an attack and is refused, and so is an emote (K329, the user 2026-12-25: "Şimdiki
/// gibi"). The mount race's Blink ([`MOUNT_RACE_BLINK`]) passes, should the race ever be opened (K329):
/// the race is ridden.
pub(crate) fn mounted(owner: &Player, magic: &MagicDef) -> Result<(), CastRefusal> {
    if crate::animal::ride::ridden(owner).is_none() {
        return Ok(());
    }
    let race_blink = magic.base.magic_id == MOUNT_RACE_BLINK;
    if is_animal(magic) || is_harmless_item(magic) || race_blink {
        Ok(())
    } else {
        Err(CastRefusal::Mounted)
    }
}

/// Whether `magic` calls or dismisses a mount or a pet (type 18, K221's entries).
fn is_animal(magic: &MagicDef) -> bool {
    use super::type18::{ACTION_MOUNT, ACTION_PET};
    matches!(
        &magic.first,
        Some(ro_content::MagicEffect::Actor(row))
            if [ACTION_MOUNT, ACTION_PET].contains(&row.action_type)
    )
}

/// Whether `magic` is the use of an item that is no attack (a potion, a scroll; K329).
fn is_harmless_item(magic: &MagicDef) -> bool {
    is_item_use(magic) && !super::cast::is_offensive(magic.base.target)
}

/// Gate 3 (Phase 8 Task 19, [`crate::punished_action`]): the punishments of a player that stop a cast, asked
/// in memory (K171). Kind 5 (`AttackAndSkillPunishment`) stops every skill but a mount's, a pet's and the use
/// of an item that is no attack, as a rider's (K364 (1), the user 2026-12-26; which item use is harmless is
/// `guessed`: one whose target is no enemy, [`is_harmless_item`]). Kind 9 (`TeleportPunishment`) stops a
/// skill that teleports the caster ([`teleports_caster`]: a warp, a dash, a portal; as `TP Block`), a
/// scroll's included. Kind 24 contains both.
pub(crate) fn punished(
    who: UnitRef,
    magic: &MagicDef,
    table: &MagicTable,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    use crate::punished_action::PunishedAction;
    let UnitRef::Player(id) = who else {
        return Ok(());
    };
    let no_combat = is_animal(magic) || is_harmless_item(magic);
    if !no_combat && view.forbids_action(id, PunishedAction::AttackOrSkill) {
        return Err(CastRefusal::Punished(PunishedAction::AttackOrSkill));
    }
    if teleports_caster(magic, table) {
        // The Summoning Scroll moves the others, and Titan's Arena allows it (F20957 rule 9).
        let forbidden = if super::type8::is_party_summon(magic) {
            view.forbids_party_summon(id)
        } else {
            view.forbids_action(id, PunishedAction::Teleport)
        };
        if forbidden {
            return Err(CastRefusal::Punished(PunishedAction::Teleport));
        }
    }
    Ok(())
}

/// Whether `magic` moves its caster through a server teleport (s2c 0x05, P9-308): a warp (type 8), a dash
/// (type 18 action 5) or a portal (a gate actor, [`super::type18::Placement::Gate`]). `TP Block` stops each
/// (guessed, registered: every server teleport of a player).
pub(crate) fn teleports_caster(magic: &MagicDef, table: &MagicTable) -> bool {
    use super::type18::{Action, Placement, placement};
    match &magic.first {
        Some(ro_content::MagicEffect::Warp(_)) => true,
        Some(ro_content::MagicEffect::Actor(row)) => match Action::of(row) {
            Ok(Action::Dash) => true,
            Ok(Action::PlacedActor) => placement(magic, row, table) == Ok(Placement::Gate),
            _ => false,
        },
        _ => false,
    }
}

/// Gate 10c (P9-308): a swap (`warp_type` 26) whose single target cannot teleport (`TP Block`) is
/// refused before anything is charged, as the caster's own block is (gate 3); the landing's apply judges
/// every unit it places again. So is a warp that moves its single target player (a swap, a member's swap
/// or summon) while a teleport punishment (kind 9) holds that player (Phase 8 Task 19); the caster is told
/// nothing of another's punishment.
pub(super) fn target_teleport(
    magic: &MagicDef,
    resolved: Resolved,
    view: &InstanceView<'_>,
    now: Instant,
) -> Result<(), CastRefusal> {
    use super::type8::Warp;
    let (Some(ro_content::MagicEffect::Warp(row)), Resolved::Single(target)) =
        (&magic.first, resolved)
    else {
        return Ok(());
    };
    let warp = Warp::of(row, magic.base.target);
    let swap = warp == Ok(Warp::Swap);
    let moves_target = matches!(warp, Ok(Warp::Swap | Warp::SwapMember | Warp::BringMember));
    let blocked = view
        .unit(target)
        .is_some_and(|u| u.holds_buff(BuffType::NO_TELEPORT, now));
    let punished = matches!(target, UnitRef::Player(id)
        if view.forbids_action(id, crate::punished_action::PunishedAction::Teleport));
    if (swap && blocked) || (moves_target && punished) {
        Err(CastRefusal::NoTeleport)
    } else {
        Ok(())
    }
}

/// Gate 7b: `Camouflage` is no archer's (official forum guide 18366 and patch notes; its `item_group` 9
/// asks for nothing): a class skill that hides until the next attack needs hands without a bow.
pub(super) fn stealth_weapon(
    owner: &Player,
    magic: &MagicDef,
    content: &ro_content::Content,
) -> Result<(), CastRefusal> {
    let hides = matches!(
        &magic.first,
        Some(ro_content::MagicEffect::Stealth(row))
            if row.state_change == super::type9::STATE_UNTIL_ATTACKING
    );
    if hides
        && magic.base.class.is_some()
        && crate::combat::stats::wields_bow(owner, &content.items)
    {
        Err(CastRefusal::WeaponMissing)
    } else {
        Ok(())
    }
}

/// Gate 8 (Task 28): a buff (not a debuff) of a `BuffType` the single target already holds, or a
/// speed-up on a slowed target, is refused before any charge; the old buff keeps running
/// (`guessed (HDKO)`, `ME:3560-3569`). An area cast is judged per victim at the landing.
pub(super) fn active_buff(
    caster: &Caster<'_>,
    magic: &MagicDef,
    resolved: Resolved,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let Resolved::Single(target) = resolved else {
        return Ok(());
    };
    let unit = if target == caster.who {
        Some(caster.unit)
    } else {
        view.unit(target)
    };
    let Some(unit) = unit else {
        return Ok(());
    };
    let refused = [&magic.first, &magic.second]
        .into_iter()
        .any(|row| match row {
            Some(ro_content::MagicEffect::Buff(row)) => unit.buffs.refuses(
                crate::buff::BuffType(row.buff_type),
                crate::buff::is_debuff(row),
            ),
            _ => false,
        });
    if refused {
        Err(CastRefusal::BuffActive)
    } else {
        Ok(())
    }
}

/// Gate 8b (K168): a consumable's heal over time ([`super::potion::is_consumable_heal_over_time`])
/// is refused before any charge while one already runs on its single target; the apply-time judge
/// checks it again (a landing of the same tick).
pub(super) fn heal_over_time(
    caster: &Caster<'_>,
    magic: &MagicDef,
    resolved: Resolved,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let Resolved::Single(target) = resolved else {
        return Ok(());
    };
    if !super::potion::is_consumable_heal_over_time(magic) {
        return Ok(());
    }
    let unit = if target == caster.who {
        Some(caster.unit)
    } else {
        view.unit(target)
    };
    match unit {
        Some(unit)
            if super::potion::heal_over_time_active(
                &unit.combat.over_time,
                &view.content().magic,
            ) =>
        {
            Err(CastRefusal::HealOverTimeActive)
        }
        _ => Ok(()),
    }
}

/// Gate 9b (Task 31, review m-2): a skill whose first effect places an actor (type 18 action 1) is
/// refused before any charge while the caster holds [`super::type18::PLACED_ACTOR_MAX_LIVE_PER_CASTER`]
/// live ones; the landing and its apply judge the cap again (a placement of the same tick).
pub(super) fn live_cap(
    caster: &Caster<'_>,
    magic: &MagicDef,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let places = matches!(
        &magic.first,
        Some(ro_content::MagicEffect::Actor(row))
            if super::type18::Action::of(row) == Ok(super::type18::Action::PlacedActor)
    );
    if places && !view.skill_actors().has_room(caster.who) {
        Err(CastRefusal::LiveCap)
    } else {
        Ok(())
    }
}

/// Gate 9c: a warp to the resurrection point (`Escape`) that the town return's own rules refuse is
/// refused here, before anything is charged (Phase 4 Task 38c); the landing judges it again.
pub(super) fn town_warp(
    caster: &Caster<'_>,
    magic: &MagicDef,
    view: &InstanceView<'_>,
    now: std::time::Instant,
) -> Result<(), CastRefusal> {
    let Some(ro_content::MagicEffect::Warp(row)) = &magic.first else {
        return Ok(());
    };
    // `Recall` (Phase 6 Task 7b) sends the party to the caster's point under the caster's own rules.
    if !matches!(
        super::type8::Warp::of(row, magic.base.target),
        Ok(super::type8::Warp::ResurrectionPoint | super::type8::Warp::RecallParty)
    ) {
        return Ok(());
    }
    match super::type8::town_points(caster, view, now) {
        Ok(_) => Ok(()),
        Err(super::landing::EffectRefusal::TownWindow) => Err(CastRefusal::TownWindow),
        Err(_) => Err(CastRefusal::NoTownPoint),
    }
}

/// Gate 14b (K306): a skill that puts its caster somewhere it chooses (a forward or backward warp,
/// a dash, a portal's exit) is refused before anything is charged when that place has no ground for
/// the caster ([`super::type8::grounded_step`]); the landing computes it again.
pub(super) fn destination(
    caster: &Caster<'_>,
    magic: &MagicDef,
    resolved: Resolved,
    point: Option<Vec3>,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    use super::type8::Warp;
    use super::type18::Action;
    let found = match &magic.first {
        Some(ro_content::MagicEffect::Warp(row)) => match Warp::of(row, magic.base.target) {
            Ok(warp @ (Warp::Forward | Warp::StepBack)) => {
                super::type8::step_end(view, caster, warp, row, point).map(|_| ())
            }
            _ => Ok(()),
        },
        Some(ro_content::MagicEffect::Actor(row)) if Action::of(row) == Ok(Action::Dash) => {
            super::type18::dash_end(view, caster, magic, resolved, point).map(|_| ())
        }
        Some(ro_content::MagicEffect::Actor(row)) if is_portal(magic, row, view) => {
            match resolved {
                Resolved::Area(aimed) => {
                    super::type18::portal_exit(view, caster, magic, aimed).map(|_| ())
                }
                Resolved::Single(_) | Resolved::Party | Resolved::Aimless => Ok(()),
            }
        }
        _ => Ok(()),
    };
    match found {
        Err(super::landing::EffectRefusal::NoDestination) => Err(CastRefusal::NoDestination),
        // Every other refusal is another gate's, or the landing's.
        _ => Ok(()),
    }
}

/// Whether `magic`, whose first row is the type-18 `row`, places a gate (`Teleporting Portal`,
/// [`super::type18::Placement::Gate`]).
fn is_portal(magic: &MagicDef, row: &ro_content::MagicType18, view: &InstanceView<'_>) -> bool {
    super::type18::Action::of(row) == Ok(super::type18::Action::PlacedActor)
        && super::type18::placement(magic, row, &view.content().magic)
            == Ok(super::type18::Placement::Gate)
}

/// Whom a single-target `Moral` reaches ([`single_rule`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleRule {
    /// The caster itself.
    Caster,
    /// The party: one member of the caster's party, or the whole party (Phase 6 Task 7b).
    Party,
    /// A living player of the caster's side, the caster included.
    FriendOrSelf,
    /// A living player of the caster's side but the caster.
    OtherFriend,
    /// An enemy.
    Enemy,
    /// An enemy player, no monster (`Empathy`, Phase 4 Task 38c).
    EnemyPlayer,
    /// A dead player of the caster's side.
    Corpse,
    /// The caster outside a party.
    Solo,
    /// Any living unit.
    Anyone,
}

/// The rule of a `Moral` that is no area ([`is_area`]); `None` for one this server does not build.
/// [`relationship`] applies it and the skill matrix reads it ([`crate::audit`], K224).
pub fn single_rule(moral: SkillMoral) -> Option<SingleRule> {
    match moral {
        SkillMoral::MoralSelf => Some(SingleRule::Caster),
        SkillMoral::MoralParty | SkillMoral::MoralPartyAll => Some(SingleRule::Party),
        SkillMoral::MoralFriendWithme => Some(SingleRule::FriendOrSelf),
        SkillMoral::MoralFriendExceptme => Some(SingleRule::OtherFriend),
        SkillMoral::MoralEnemy => Some(SingleRule::Enemy),
        SkillMoral::MoralCorpseFriend => Some(SingleRule::Corpse),
        SkillMoral::MoralForceSoloonly => Some(SingleRule::Solo),
        SkillMoral::MoralAll => Some(SingleRule::Anyone),
        SkillMoral::MoralAnimal1 => Some(SingleRule::EnemyPlayer),
        _ => None,
    }
}

/// Gate 10: the relationship router (`magst` §2.2 row 14). Self and the friend morals test the side of
/// a player, the party morals the caster's party (Phase 6 Task 7b, [`party_member`]); the enemy moral is Task 24's target rule
/// (which skips a stealthed unit the caster does not detect, Task 31); the corpse of a friend (Task
/// 31: `Resurrect`, `Revive`) wants a dead player of the caster's side; the solo moral
/// (`Concentration`) is the caster; an area moral becomes a ground cast. Morals not built refuse.
///
/// Task 25b: an arrow released without a target (c2s 0x21/0x02) resolves to no target; an area
/// "around the target" (`MORAL_AREA_ENEMY_TARGET_BASED`, the eight type-1 strikes) needs an enemy
/// target (Task 24's rule, registered guess) and is centred on it.
pub(super) fn relationship(
    caster: &Caster<'_>,
    magic: &MagicDef,
    target: CastTarget,
    view: &InstanceView<'_>,
) -> Result<Resolved, CastRefusal> {
    let moral = magic.base.target;
    if target == CastTarget::Aimless {
        return if magic.base.first_effect_type == TYPE_ARROW {
            Ok(Resolved::Aimless)
        } else {
            Err(CastRefusal::WrongTarget(TargetRefusal::Gone))
        };
    }
    if moral == SkillMoral::MoralAreaEnemyTargetBased {
        match target {
            CastTarget::Unit(unit) => {
                enemy(caster, unit, view)?;
                let center = view
                    .unit(unit)
                    .map(|u| u.position)
                    .ok_or(CastRefusal::WrongTarget(TargetRefusal::Gone))?;
                return Ok(Resolved::Area(center));
            }
            CastTarget::Caster | CastTarget::Unknown => {
                return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
            }
            CastTarget::Ground(_) | CastTarget::Aimless => {}
        }
    }
    // A dash (`Slide`) goes toward an enemy and forward without one ([`super::type18`]).
    if super::type18::is_dash(magic) {
        return Ok(Resolved::Single(match target {
            CastTarget::Unit(unit) if enemy(caster, unit, view).is_ok() => unit,
            _ => caster.who,
        }));
    }
    if is_area(moral) {
        return Ok(Resolved::Area(match target {
            CastTarget::Ground(point) => point,
            CastTarget::Unit(unit) => view.unit(unit).map_or(caster.unit.position, |u| u.position),
            CastTarget::Caster | CastTarget::Unknown | CastTarget::Aimless => caster.unit.position,
        }));
    }
    let unit = match target {
        CastTarget::Caster | CastTarget::Ground(_) => caster.who,
        CastTarget::Unit(unit) => unit,
        CastTarget::Unknown | CastTarget::Aimless => {
            return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
        }
    };
    let rule = single_rule(moral).ok_or(CastRefusal::MoralNotBuilt)?;
    match rule {
        SingleRule::Caster => Ok(Resolved::Single(caster.who)),
        // The whole party: its members are taken at the landing (Phase 6 Task 7b).
        SingleRule::Party if moral == SkillMoral::MoralPartyAll => {
            if super::party::needs_others(magic)
                && super::party::others(caster, None, view).is_empty()
            {
                return Err(CastRefusal::NoPartyMember);
            }
            Ok(Resolved::Party)
        }
        // Phase 6 Task 7b ([`super::party`]): one member of the caster's party, the caster itself where
        // the skill is not about another member.
        SingleRule::Party => party_member(caster, magic, unit, view),
        rule @ (SingleRule::FriendOrSelf | SingleRule::OtherFriend) => {
            if unit == caster.who {
                return if rule == SingleRule::FriendOrSelf {
                    Ok(Resolved::Single(unit))
                } else {
                    Err(CastRefusal::WrongTarget(TargetRefusal::Itself))
                };
            }
            friend(caster, unit, view)?;
            Ok(Resolved::Single(unit))
        }
        SingleRule::Enemy => {
            enemy(caster, unit, view)?;
            Ok(Resolved::Single(unit))
        }
        // `Empathy` alone has this moral ("Removes HP buffs from an enemy. Doesn't work on monsters"):
        // an enemy player (Phase 4 Task 38c, guessed from the text).
        SingleRule::EnemyPlayer => {
            enemy(caster, unit, view)?;
            if !matches!(unit, UnitRef::Player(_)) {
                return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
            }
            Ok(Resolved::Single(unit))
        }
        // Task 31: `Resurrect`, `Revive` (a dead friend); `Concentration` ("doesn't work in party":
        // parties are Phase 6, so the caster).
        SingleRule::Corpse => {
            corpse_friend(caster, unit, view)?;
            Ok(Resolved::Single(unit))
        }
        SingleRule::Solo => Ok(Resolved::Single(caster.who)),
        SingleRule::Anyone => {
            let target = view.unit(unit);
            if target.is_some_and(|other| !helps(caster, unit, other)) {
                return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
            }
            let alive =
                target.is_some_and(|u| !matches!(u.life, Life::Dead { .. }) && u.health > 0);
            if alive {
                Ok(Resolved::Single(unit))
            } else {
                Err(CastRefusal::WrongTarget(TargetRefusal::Dead))
            }
        }
    }
}

/// `Moral` 4 (Phase 6 Task 7b): the caster itself, unless the skill is about another member; else a living
/// member of the caster's party in this instance, and one "nearby" for the party warps that say so.
fn party_member(
    caster: &Caster<'_>,
    magic: &MagicDef,
    unit: UnitRef,
    view: &InstanceView<'_>,
) -> Result<Resolved, CastRefusal> {
    if unit == caster.who {
        return if super::party::needs_member(magic) {
            Err(CastRefusal::NoPartyMember)
        } else {
            Ok(Resolved::Single(caster.who))
        };
    }
    if !super::party::holds(caster, unit, view) {
        return Err(CastRefusal::NotInParty);
    }
    let Some(other) = view.unit(unit) else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
    };
    if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Dead));
    }
    if super::party::member_reach_cm(magic)
        .is_some_and(|reach| caster.unit.position.distance(other.position) > reach)
    {
        return Err(CastRefusal::OutOfRange);
    }
    Ok(Resolved::Single(unit))
}

/// The corpse of a friend (Task 31, `Moral` 25): a dead player of the caster's side, not the caster;
/// a living one refuses (a resurrection skips the living, `magst` §3.5).
fn corpse_friend(
    caster: &Caster<'_>,
    unit: UnitRef,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    if unit == caster.who {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Itself));
    }
    let UnitRef::Player(id) = unit else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
    };
    let Some(placed) = view.player(id) else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
    };
    let other = &placed.player.unit;
    if other.faction != caster.unit.faction || !helps(caster, unit, other) {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
    }
    if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
        Ok(())
    } else {
        Err(CastRefusal::TargetAlive)
    }
}

/// A friend: a living player of the caster's side.
pub(super) fn friend(
    caster: &Caster<'_>,
    unit: UnitRef,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let UnitRef::Player(id) = unit else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
    };
    let Some(placed) = view.player(id) else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
    };
    let other = &placed.player.unit;
    if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Dead));
    }
    if other.faction != caster.unit.faction || !helps(caster, unit, other) {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Friendly));
    }
    Ok(())
}

/// Whether a duel lets `caster` help the unit `other` (`who`): nobody helps a duellist, and a duellist
/// helps nobody but itself (Phase 7 Task 19).
fn helps(caster: &Caster<'_>, who: UnitRef, other: &crate::unit::Unit) -> bool {
    crate::duel::may_help((caster.who, caster.unit), (who, other))
}

/// An enemy: Task 24's target rule (alive, not protected, not the caster, hostile by the zone's
/// rule), and a target that blinks refuses the cast (gate 6).
pub(super) fn enemy(
    caster: &Caster<'_>,
    unit: UnitRef,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let Some(fields) = crate::combat::attack::fields_of(view, unit) else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
    };
    let Some(other) = view.unit(unit) else {
        return Err(CastRefusal::WrongTarget(TargetRefusal::Gone));
    };
    let can_be_attacked = match unit {
        UnitRef::Player(id) => view.player(id).is_some_and(|p| p.player.can_be_attacked()),
        _ => true,
    };
    let rules = view.zone_rules();
    let attacker = Combatant {
        who: caster.who,
        unit: caster.unit,
        fields: caster.fields,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let victim = Combatant {
        who: unit,
        unit: other,
        fields: &fields,
        can_attack: true,
        can_be_attacked,
        sitting: false,
    };
    // A single target: a stealthed one only when detected (Task 31; an area takes it, I-3).
    match target::select(&attacker, &victim, &rules) {
        Ok(()) => Ok(()),
        Err(TargetRefusal::Protected) => Err(CastRefusal::Blinking),
        Err(refusal) => Err(CastRefusal::WrongTarget(refusal)),
    }
}

/// Gate 10b: a boss is spared by a percent drain ([`type3::spares`]), refused before any charge.
pub(super) fn boss(
    magic: &MagicDef,
    resolved: Resolved,
    view: &InstanceView<'_>,
) -> Result<(), CastRefusal> {
    let (Resolved::Single(target), Some(ro_content::MagicEffect::Vital(row))) =
        (resolved, &magic.first)
    else {
        return Ok(());
    };
    match crate::combat::attack::fields_of(view, target) {
        Some(fields) if type3::spares(row, &fields) => Err(CastRefusal::BossImmune),
        _ => Ok(()),
    }
}

/// Gate 12's HP of a sacrifice (Task 25b, direct type 115, `Blood Sacrifice`: "Sacrifices 80% of max
/// HP"): refused before any charge when the caster's HP is not above what the first effect gives up
/// (registered guess: the sacrifice never kills; Rise's rule is not observed).
pub(super) fn sacrifice(caster: &Caster<'_>, magic: &MagicDef) -> Result<(), CastRefusal> {
    let Some(ro_content::MagicEffect::Vital(row)) = &magic.first else {
        return Ok(());
    };
    match type3::sacrificed_hp(caster.fields.max_hp, row) {
        Some(cost) if i64::from(caster.unit.health) <= i64::from(cost) => {
            Err(CastRefusal::NotEnoughHealth)
        }
        _ => Ok(()),
    }
}

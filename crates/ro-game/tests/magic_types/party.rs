//! Party skills (Phase 6 Task 7b, K224, K281 (2)): a skill of `Moral` 4 (one party member) lands on the
//! member it names and on nobody outside the party; a skill of `Moral` 6 (the whole party) on every member
//! of this instance within its radius, the caster included; the party warps (`Teleport`, `Blink`, `Swap`,
//! `Recall`, `Summoning Scroll`) and `Blood Sacrifice`. Each skill is checked once with a member it reaches
//! and once with one it does not. The rows are the build's columns on the Paladin's free page with the
//! gates that are not the point (class, cast time) taken off.

use std::time::Duration;

use ro_content::{MagicEffect, MagicId, MagicType3, MagicType9, RawDetectionRadius};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::{ReplicationType, SkillMoral};

use crate::common::{KARUS_TOWN, KARUS_TOWN_RADIUS};
use crate::harness::{CASTING, Types, flatten, on_self, targeted};
use crate::mage_priest::{buff_row, free, holds, hurt};
use crate::rows::{self, Skill};

/// Test rows on the Paladin's free page.
const PARTY_BUFF: i32 = 30_900_401;
const PARTY_ALL_BUFF: i32 = 30_900_402;
const PARTY_HEAL: i32 = 30_900_403;
const CURTAIN: i32 = 30_900_404;
const MIRACLE: i32 = 30_900_405;
const TELEPORT: i32 = 30_900_406;
const BLINK: i32 = 30_900_407;
const SWAP: i32 = 30_900_408;
const RECALL: i32 = 30_900_409;
const SUMMONING: i32 = 30_900_410;
const SACRIFICE: i32 = 30_900_411;

/// Where the caster stands, east of the monster (the harness's Paladin).
const CASTER_EAST_CM: f32 = 300.0;
/// 10 m from the caster: within every radius of the party skills.
const NEAR: f32 = CASTER_EAST_CM + 1000.0;
/// 40 m from the caster: beyond them.
const FAR: f32 = CASTER_EAST_CM + 4000.0;

/// The radius of the build's party heals and buffs (`Radius` 3000, read as centimetres).
const PARTY_RADIUS_CM: u32 = 3000;

fn cast_at(t: &mut Types, skill: i32, at: PlayerId) {
    let actor = t.player(at).actor_id.get();
    t.send(targeted(CASTING, skill, actor, ReplicationType::PlayerRep));
}

/// A skill of `moral` on the free page, instant, with `Range` 10,000 (the party warps' own).
pub(crate) fn far_reaching(
    id: i32,
    mana: i32,
    moral: SkillMoral,
    types: (u8, u8),
) -> ro_content::MagicBase {
    rows::base(
        id,
        rows::PALADIN_PAGE,
        0,
        mana,
        0,
        0.0,
        0.0,
        10_000.0,
        moral,
        types,
        100,
    )
}

fn heal_row(id: i32, first: i32, radius_cm: u32) -> MagicEffect {
    MagicEffect::Vital(MagicType3 {
        magic_id: MagicId(id),
        direct_type: 1,
        first_damage: first,
        damage_over_time: 0,
        radius_cm,
        duration_seconds: 0,
        element: 1,
        end_damage: 0,
        setting: ro_content::DamagePercentSetting::default(),
    })
}

fn health(t: &Types, id: PlayerId) -> i32 {
    t.unit(UnitRef::Player(id)).health
}

/// `Faith` (`Moral` 4, "a party member's HP by 1000"): on the member it names, not on the caster in its
/// place, and nothing at a player outside the party.
#[test]
fn a_party_buff_lands_on_the_member_it_names() {
    let skill: Skill = (
        free(PARTY_BUFF, 100, SkillMoral::MoralParty, (4, 0), 100),
        vec![buff_row(PARTY_BUFF, 1, |r| r.maximum_health = 1000)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let member = t.friend(8, NEAR);
    let stranger = t.friend(9, NEAR);
    t.party(&[me, member]);
    let mana = t.me().mana;
    cast_at(&mut t, PARTY_BUFF, stranger);
    assert_eq!(t.me().mana, mana, "outside the party: nothing charged");
    assert!(!holds(&t, UnitRef::Player(stranger), 1));
    cast_at(&mut t, PARTY_BUFF, member);
    assert!(holds(&t, UnitRef::Player(member), 1), "on the member");
    assert!(!holds(&t, UnitRef::Player(me), 1), "not on the caster");
    assert_eq!(t.me().mana, mana - 100);
}

/// A member beyond the skill's `Range` (25) is refused before any charge.
#[test]
fn a_party_buff_beyond_its_range_costs_nothing() {
    let skill: Skill = (
        free(PARTY_BUFF, 100, SkillMoral::MoralParty, (4, 0), 100),
        vec![buff_row(PARTY_BUFF, 1, |r| r.maximum_health = 1000)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let member = t.friend(8, CASTER_EAST_CM + 6000.0);
    t.party(&[me, member]);
    let mana = t.me().mana;
    cast_at(&mut t, PARTY_BUFF, member);
    assert_eq!(t.me().mana, mana);
    assert!(!holds(&t, UnitRef::Player(member), 1));
}

/// `Pray` (`Moral` 6, `Radius` 3000): every member within the radius, the caster included; a member
/// beyond it and a player outside the party get nothing.
#[test]
fn a_party_buff_of_the_whole_party_reaches_the_members_within_its_radius() {
    let skill: Skill = (
        free(PARTY_ALL_BUFF, 100, SkillMoral::MoralPartyAll, (4, 0), 100),
        vec![buff_row(PARTY_ALL_BUFF, 1, |r| {
            r.maximum_health = 1000;
            r.radius_cm = PARTY_RADIUS_CM;
        })],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    let stranger = t.friend(10, NEAR);
    t.party(&[me, near, far]);
    t.cast_self(PARTY_ALL_BUFF);
    for (who, gets) in [(me, true), (near, true), (far, false), (stranger, false)] {
        assert_eq!(holds(&t, UnitRef::Player(who), 1), gets, "{who:?}");
    }
}

/// `Greater Heal` (`Moral` 6, type 3, `Radius` 3000): heals every member within the radius.
#[test]
fn a_party_heal_reaches_the_members_within_its_radius() {
    let skill: Skill = (
        free(PARTY_HEAL, 50, SkillMoral::MoralPartyAll, (3, 0), 100),
        vec![heal_row(PARTY_HEAL, 500, PARTY_RADIUS_CM)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    let stranger = t.friend(10, NEAR);
    t.party(&[me, near, far]);
    let monster = t.monster();
    for who in [me, near, far, stranger] {
        hurt(&mut t, monster, UnitRef::Player(who), 1000);
    }
    let before: Vec<i32> = [me, near, far, stranger]
        .iter()
        .map(|who| health(&t, *who))
        .collect();
    t.cast_self(PARTY_HEAL);
    let after: Vec<i32> = [me, near, far, stranger]
        .iter()
        .map(|who| health(&t, *who))
        .collect();
    assert_eq!(after[0], before[0] + 500, "the caster");
    assert_eq!(after[1], before[1] + 500, "the member near");
    assert_eq!(after[2], before[2], "the member beyond the radius");
    assert_eq!(after[3], before[3], "outside the party");
}

/// Without a party a skill of the whole party lands on the caster alone.
#[test]
fn a_party_heal_without_a_party_heals_the_caster_alone() {
    let skill: Skill = (
        free(PARTY_HEAL, 50, SkillMoral::MoralPartyAll, (3, 0), 100),
        vec![heal_row(PARTY_HEAL, 500, PARTY_RADIUS_CM)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let other = t.friend(8, NEAR);
    let monster = t.monster();
    for who in [me, other] {
        hurt(&mut t, monster, UnitRef::Player(who), 1000);
    }
    let (mine, theirs) = (health(&t, me), health(&t, other));
    t.cast_self(PARTY_HEAL);
    assert_eq!(health(&t, me), mine + 500);
    assert_eq!(health(&t, other), theirs);
}

/// `Invisible Curtain` (type 9 state 5, `Moral` 6, `Radius` 2500 read as centimetres): the members near
/// are invisible, a member far away is not.
#[test]
fn invisible_curtain_hides_the_members_near_the_caster() {
    let skill: Skill = (
        free(CURTAIN, 100, SkillMoral::MoralPartyAll, (9, 0), 100),
        vec![MagicEffect::Stealth(MagicType9 {
            magic_id: MagicId(CURTAIN),
            state_change: 5,
            radius: RawDetectionRadius(2500),
            vision: 100,
            duration_seconds: 30,
        })],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    t.party(&[me, near, far]);
    t.cast_self(CURTAIN);
    for (who, hidden) in [(me, true), (near, true), (far, false)] {
        let is_hidden = t.unit(UnitRef::Player(who)).combat.stealth.is_some();
        assert_eq!(is_hidden, hidden, "{who:?}");
    }
}

/// `Miracle` (type 5 kind 7, `Moral` 6, no radius column: the party heals' 30 m, guessed): the debuffs of
/// the members near go.
#[test]
fn miracle_cures_the_members_near_the_caster() {
    let skill: Skill = (
        free(MIRACLE, 100, SkillMoral::MoralPartyAll, (5, 0), 100),
        vec![MagicEffect::Cure(ro_content::MagicType5 {
            magic_id: MagicId(MIRACLE),
            recover_type: 7,
            experience_recovery_percent: 0,
            required_stone_count: 0,
        })],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    t.party(&[me, near, far]);
    let monster = t.monster();
    let slow = Buff {
        magic: MagicId(1),
        kind: BuffType::SLOW,
        ends_at: t.now() + Duration::from_secs(60),
        caster: monster,
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 50,
    };
    let effects = [near, far]
        .into_iter()
        .map(|who| Effect::ApplyBuff {
            to: UnitRef::Player(who),
            buff: slow,
        })
        .collect();
    t.w.apply(effects);
    assert!(holds(&t, UnitRef::Player(far), BuffType::SLOW.0), "set-up");
    t.cast_self(MIRACLE);
    assert!(!holds(&t, UnitRef::Player(near), BuffType::SLOW.0), "cured");
    assert!(
        holds(&t, UnitRef::Player(far), BuffType::SLOW.0),
        "beyond the reach"
    );
}

/// `Teleport` (warp 12, "Summon a friendly player from any distance to your location"): the member comes
/// to the caster; a player outside the party and the caster itself are no target, and cost nothing.
#[test]
fn teleport_brings_the_member_to_the_caster() {
    let skill: Skill = (
        far_reaching(TELEPORT, 5, SkillMoral::MoralParty, (8, 0)),
        vec![rows::warp(TELEPORT, 12, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let member = t.friend(8, FAR);
    let stranger = t.friend(9, FAR);
    t.party(&[me, member]);
    let mana = t.me().mana;
    let stranger_at = t.unit(UnitRef::Player(stranger)).position;
    cast_at(&mut t, TELEPORT, stranger);
    assert_eq!(t.unit(UnitRef::Player(stranger)).position, stranger_at);
    t.send(on_self(CASTING, TELEPORT));
    assert_eq!(
        t.me().mana,
        mana,
        "neither the stranger nor the caster costs"
    );
    cast_at(&mut t, TELEPORT, member);
    assert_eq!(t.unit(UnitRef::Player(member)).position, t.me().position);
    assert_eq!(t.me().mana, mana - 5);
}

/// `Blink` (warp 25 with the party, `Radius` 25: "Teleports to a nearby party member"): to a member within
/// 25 m; one farther is refused and the caster stays.
#[test]
fn blink_jumps_to_a_member_nearby_only() {
    let skill: Skill = (
        far_reaching(BLINK, 5, SkillMoral::MoralParty, (8, 0)),
        vec![rows::warp(BLINK, 25, 25)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    t.party(&[me, near, far]);
    let from = t.me().position;
    cast_at(&mut t, BLINK, far);
    assert_eq!(t.me().position, from, "40 m is not nearby");
    cast_at(&mut t, BLINK, near);
    assert_eq!(t.me().position, t.unit(UnitRef::Player(near)).position);
}

/// `Swap` (warp 26 with the party, `Radius` 25): the caster and a member within 25 m change places.
#[test]
fn swap_changes_places_with_a_member_nearby_only() {
    let skill: Skill = (
        far_reaching(SWAP, 5, SkillMoral::MoralParty, (8, 0)),
        vec![rows::warp(SWAP, 26, 25)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let near = t.friend(8, NEAR);
    let far = t.friend(9, FAR);
    t.party(&[me, near, far]);
    let (mine, theirs, farther) = (
        t.me().position,
        t.unit(UnitRef::Player(near)).position,
        t.unit(UnitRef::Player(far)).position,
    );
    cast_at(&mut t, SWAP, far);
    assert_eq!(t.unit(UnitRef::Player(far)).position, farther);
    cast_at(&mut t, SWAP, near);
    assert_eq!(t.me().position, theirs);
    assert_eq!(t.unit(UnitRef::Player(near)).position, mine);
}

/// `Recall` (warp 1, `Moral` 6): "Summon all party members from any distance to the gate you've chosen":
/// the members of this instance go to the caster's resurrection point (here the town), the caster stays;
/// without another member it is refused before any charge.
#[test]
fn recall_sends_the_members_to_the_casters_point() {
    let skill: Skill = (
        far_reaching(RECALL, 400, SkillMoral::MoralPartyAll, (8, 0)),
        vec![rows::warp(RECALL, 1, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let member = t.friend(8, FAR);
    let mana = t.me().mana;
    t.send(on_self(CASTING, RECALL));
    assert_eq!(t.me().mana, mana, "alone: nothing charged");
    t.party(&[me, member]);
    let from = t.me().position;
    t.send(on_self(CASTING, RECALL));
    let away = (t.unit(UnitRef::Player(member)).position - KARUS_TOWN)
        .truncate()
        .length();
    assert!(
        away <= KARUS_TOWN_RADIUS,
        "the member is in the town: {away}"
    );
    assert_eq!(t.me().position, from, "the caster stays");
    assert_eq!(t.me().mana, mana - 400);
}

/// P11-111 (mini update F 14968, 2022-09-27: "the ROW Assistant switches off ... for every party member when a Mage
/// casts Recall"): `Recall` stops the assistant of every member it sends, each before its own town return; nothing
/// for the caster or for a player outside the party.
#[test]
fn recall_stops_the_assistant_of_every_member_it_sends() {
    let skill: Skill = (
        far_reaching(RECALL, 400, SkillMoral::MoralPartyAll, (8, 0)),
        vec![rows::warp(RECALL, 1, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let one = t.friend(8, FAR);
    let two = t.friend(9, NEAR);
    let stranger = t.friend(10, NEAR);
    t.party(&[me, one, two]);
    let effects = flatten(&t.judge(&on_self(CASTING, RECALL)));
    let stopped: Vec<PlayerId> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::Recalled { player } => Some(*player),
            _ => None,
        })
        .collect();
    assert_eq!(stopped.len(), 2, "vacuum guard: both members: {effects:?}");
    assert!(stopped.contains(&one) && stopped.contains(&two));
    assert!(!stopped.contains(&me) && !stopped.contains(&stranger));
    for member in [one, two] {
        let stop = effects
            .iter()
            .position(|e| matches!(e, Effect::Recalled { player } if *player == member));
        let sent = effects.iter().position(
            |e| matches!(e, Effect::TownReturn { unit, .. } if *unit == UnitRef::Player(member)),
        );
        assert!(
            stop.is_some() && sent.is_some() && stop < sent,
            "{member:?}"
        );
    }
}

/// `Summoning Scroll` (warp 35, `Moral` 6, "to summon players"): every member of this instance comes to
/// the caster.
#[test]
fn a_summoning_scroll_brings_the_party_to_the_caster() {
    let skill: Skill = (
        far_reaching(SUMMONING, 0, SkillMoral::MoralPartyAll, (8, 0)),
        vec![rows::warp(SUMMONING, 35, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let one = t.friend(8, FAR);
    let two = t.friend(9, NEAR);
    let stranger = t.friend(10, FAR);
    t.party(&[me, one, two]);
    let stranger_at = t.unit(UnitRef::Player(stranger)).position;
    t.send(on_self(CASTING, SUMMONING));
    let here = t.me().position;
    assert_eq!(t.unit(UnitRef::Player(one)).position, here);
    assert_eq!(t.unit(UnitRef::Player(two)).position, here);
    assert_eq!(t.unit(UnitRef::Player(stranger)).position, stranger_at);
}

/// `Blood Sacrifice` (type 3 direct type 115, `Moral` 4: "Sacrifices 80% of max HP and heals the selected
/// party member with the half of it"): the caster gives 80 % of its maximum HP, the member gets half of
/// that; at the caster itself it is refused before any charge.
#[test]
fn blood_sacrifice_heals_the_member_with_half_of_what_the_caster_gives() {
    let row = MagicEffect::Vital(MagicType3 {
        magic_id: MagicId(SACRIFICE),
        direct_type: 115,
        first_damage: 80,
        damage_over_time: 0,
        radius_cm: 0,
        duration_seconds: 0,
        element: 0,
        end_damage: 50,
        setting: ro_content::DamagePercentSetting::default(),
    });
    let skill: Skill = (
        free(SACRIFICE, 320, SkillMoral::MoralParty, (3, 0), 100),
        vec![row],
    );
    let mut t = Types::new(vec![skill], None);
    let me = t.p;
    let member = t.friend(8, NEAR);
    t.party(&[me, member]);
    let mana = t.me().mana;
    let hp = t.me().health;
    t.send(on_self(CASTING, SACRIFICE));
    assert_eq!((t.me().mana, t.me().health), (mana, hp), "not at itself");
    let monster = t.monster();
    let max = t.me().max_health;
    // Half of its HP gone (a Paladin of level 82 as the caster): room for the 40 % the sacrifice gives.
    hurt(&mut t, monster, UnitRef::Player(member), max / 2);
    let theirs = health(&t, member);
    cast_at(&mut t, SACRIFICE, member);
    let given = max * 80 / 100;
    assert_eq!(t.me().health, hp - given);
    assert_eq!(health(&t, member), theirs + given / 2);
}

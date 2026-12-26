//! Skills of the Mage and the Priest against their texts (Phase 4 Task 38c, K224, K241): a party skill
//! at a player outside the party and `Escape` in combat cost nothing, the drains, the MP regeneration, the
//! reflecting shields, the passives of low HP and of a kill, `Fresh Mind`, `Missing Recovery`,
//! `Empathy` and the stun of `Seal of Magic`. The rows are those of build 2026-12-04; the gates that are
//! not the point (class, cast time) are taken off where the test says nothing of them.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect, MagicId, MagicType3};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::{ReplicationType, SkillMoral};

use crate::common::{KARUS_TOWN, KARUS_TOWN_RADIUS, ORC_CAMP, ORC_CAMP_RADIUS};
use crate::cure::type4;
use crate::harness::{CASTING, Types, capture_logs, on_self, targeted};
use crate::rows::{self, Skill};
use crate::world::attack_request;

const FAITH: i32 = 30_156_582;
const ESCAPE: i32 = 30_162_272;
const FIRE_RELEASE: i32 = 30_162_693;
const BURNING_RAY: i32 = 30_162_733;
const AWE: i32 = 30_156_636;
const REFLECTING_BLAZE: i32 = 30_162_736;
const UNDYING: i32 = 30_156_927;
const INVINCIBLE: i32 = 30_156_916;
const FRESH_MIND: i32 = 30_154_811;
const MISSING_RECOVERY: i32 = 30_156_882;
const EMPATHY: i32 = 30_156_936;
const SEAL_OF_MAGIC: i32 = 30_154_922;
/// A heal of the Paladin's free page with a cooldown (test row).
const HEAL: i32 = 30_900_300;

/// An instant skill of the caster's own free page, open to every level (a skill without a class is no
/// player's, K221).
pub(crate) fn free(
    id: i32,
    mana: i32,
    moral: SkillMoral,
    types: (u8, u8),
    success: i32,
) -> MagicBase {
    let page = rows::PALADIN_PAGE;
    rows::base(id, page, 0, mana, 0, 0.0, 0.0, 25.0, moral, types, success)
}

/// A type-4 row of build 2026-12-04 with the columns `edit` sets.
pub(crate) fn buff_row(
    id: i32,
    kind: i32,
    edit: impl FnOnce(&mut ro_content::MagicType4),
) -> MagicEffect {
    let MagicEffect::Buff(mut row) = type4(id, kind, 100) else {
        unreachable!()
    };
    edit(&mut row);
    MagicEffect::Buff(row)
}

/// A type-3 row.
pub(crate) fn vital(id: i32, direct: i32, first: i32, over_time: i32, seconds: u32) -> MagicEffect {
    MagicEffect::Vital(MagicType3 {
        magic_id: MagicId(id),
        direct_type: direct,
        first_damage: first,
        damage_over_time: over_time,
        radius_cm: 0,
        duration_seconds: seconds,
        element: 1,
        end_damage: 0,
        setting: ro_content::DamagePercentSetting::default(),
    })
}

/// Puts the entry `kind` of skill `magic` on `to`.
pub(crate) fn put(t: &mut Types, to: UnitRef, magic: i32, kind: i32) {
    let buff = Buff {
        magic: MagicId(magic),
        kind: BuffType(kind),
        ends_at: t.now() + Duration::from_secs(600),
        caster: to,
        applied: AppliedAmounts::default(),
        debuff: false,
        speed_percent: 100,
    };
    t.w.apply(vec![Effect::ApplyBuff { to, buff }]);
    assert!(holds(t, to, kind), "set-up");
}

pub(crate) fn holds(t: &Types, unit: UnitRef, kind: i32) -> bool {
    t.unit(unit).buffs.get(BuffType(kind)).is_some()
}

pub(crate) fn hurt(t: &mut Types, from: UnitRef, to: UnitRef, amount: i32) {
    t.w.apply(vec![Effect::Damage {
        from,
        to,
        amount,
        kind: DamageKind::Skill,
        magic: None,
    }]);
}

fn cast_at_player(t: &mut Types, skill: i32, at: PlayerId) {
    let actor = t.player(at).actor_id.get();
    t.send(targeted(CASTING, skill, actor, ReplicationType::PlayerRep));
}

/// `Faith` ("a party member's HP by 1000"): at a player outside the caster's party it is refused and costs
/// nothing; it does not land on the caster in the target's place (a member: `party.rs`).
#[test]
fn a_party_buff_at_a_player_outside_the_party_is_refused_before_any_charge() {
    let skill: Skill = (
        free(FAITH, 145, SkillMoral::MoralParty, (4, 0), 50),
        vec![buff_row(FAITH, 1, |r| r.maximum_health = 1000)],
    );
    let mut t = Types::new(vec![skill], None);
    let me = UnitRef::Player(t.p);
    let friend = t.friend(8, 400.0);
    let mana = t.me().mana;
    cast_at_player(&mut t, FAITH, friend);
    assert_eq!(t.me().mana, mana, "nothing charged");
    assert!(!holds(&t, me, 1), "not on the caster");
    assert!(!holds(&t, UnitRef::Player(friend), 1));
    // Vacuum guard: at the caster it lands and costs.
    t.cast_self(FAITH);
    assert!(holds(&t, me, 1));
    assert_eq!(t.me().mana, mana - 145);
}

/// `Escape` within the window of the last damage is refused before its MP is taken.
#[test]
fn escape_in_combat_costs_nothing() {
    let skill: Skill = (
        free(ESCAPE, 30, SkillMoral::MoralSelf, (8, 0), 30),
        vec![rows::warp(ESCAPE, 1, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let (me, monster) = (UnitRef::Player(t.p), t.monster());
    hurt(&mut t, monster, me, 100);
    let mana = t.me().mana;
    let (logs, _guard) = capture_logs();
    t.send(on_self(CASTING, ESCAPE));
    assert!(t.me().mana >= mana, "nothing charged");
    assert!(
        logs.text().contains("refusal=\"town_window\""),
        "refused for the window: {}",
        logs.text()
    );
}

/// P9-150: the caster's own hit on a monster that has not hit it does not refuse `Escape` (the town
/// return's window runs from damage taken only; official 17.0.1 session of 2026-12-25): it lands in
/// town and costs its MP.
#[test]
fn escape_right_after_hitting_a_monster_lands() {
    let skill: Skill = (
        free(ESCAPE, 30, SkillMoral::MoralSelf, (8, 0), 30),
        vec![rows::warp(ESCAPE, 1, 50_008)],
    );
    let mut t = Types::new(vec![skill], None);
    let (me, monster) = (UnitRef::Player(t.p), t.monster());
    let monster_before = t.w.monster().unit.health;
    hurt(&mut t, me, monster, 100);
    // Vacuum guards: the hit landed and stamped the caster's dealt clock; nothing hit the caster.
    assert!(t.w.monster().unit.health < monster_before, "the hit landed");
    assert!(t.me().combat.last_damage_dealt_at.is_some());
    assert_eq!(t.me().combat.last_damage_taken_at, None);
    let mana = t.me().mana;
    t.send(on_self(CASTING, ESCAPE));
    assert_eq!(t.me().mana, mana - 30, "charged");
    let away = (t.me().position - KARUS_TOWN).truncate().length();
    assert!(away <= KARUS_TOWN_RADIUS + 1.0, "{away} cm from the town");
}

/// `Escape` goes to the chosen resurrection point (K242 (4)), and to the town when none is chosen.
#[test]
fn escape_goes_to_the_chosen_point_or_the_town() {
    let skill: Skill = (
        free(ESCAPE, 30, SkillMoral::MoralSelf, (8, 0), 30),
        vec![rows::warp(ESCAPE, 1, 50_008)],
    );
    for (gate, point, radius) in [
        (None, KARUS_TOWN, KARUS_TOWN_RADIUS),
        (Some("OrcCamp"), ORC_CAMP, ORC_CAMP_RADIUS),
    ] {
        let mut t = Types::new(vec![skill.clone()], None);
        let p = t.p;
        t.player_mut(p).resurrection_gate_name = gate.map(str::to_owned);
        t.send(on_self(CASTING, ESCAPE));
        let away = (t.me().position - point).truncate().length();
        assert!(away <= radius + 1.0, "{gate:?}: {away} cm from its point");
    }
}

/// The level an event runs in Dorion (test values): another map than the zone's default level.
const EVENT_LEVEL: &str = "/Game/Maps/Dorion/L_Dorion_Event_Test";
/// The Karus town point of [`EVENT_LEVEL`] (test values), far from every town of the default level.
const EVENT_TOWN: glam::Vec3 = glam::Vec3::new(50_000.0, 60_000.0, 100.0);
const EVENT_TOWN_RADIUS: f32 = 100.0;

/// The zone net of Dorion running `level_path`, as World sets it up (`ro_game::zone::world_actors`).
fn running(level_path: &str) -> ro_game::zone::world_actors::ZoneSetup {
    ro_game::zone::world_actors::ZoneSetup {
        zone: ro_util::ZoneId(crate::common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: level_path.to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        level_actors: Vec::new(),
        npc_actor_ids: ro_game::instance::ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: ro_protocol::udp::SocialGameStateCRep::default(),
        game_state_fields: ro_protocol::rep::FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: ro_net_ue::NetGuidCache::new(),
    }
}

/// Phase 4 audit C-7 (T24): `Escape` goes to the town of the level the instance runs, not to the one of its
/// zone's default level, which is another map once an event or rotation level runs.
#[test]
fn escape_goes_to_the_town_of_the_level_the_instance_runs() {
    let skill: Skill = (
        free(ESCAPE, 30, SkillMoral::MoralSelf, (8, 0), 30),
        vec![rows::warp(ESCAPE, 1, 50_008)],
    );
    let mut t = Types::with_content(vec![skill], None, |builder| {
        builder
            .zone_level(ro_content::ZoneLevel {
                zone_id: ro_util::ZoneId(crate::common::DORION),
                level_path: EVENT_LEVEL.to_owned(),
                map_name: None,
                level_selection: ro_content::LevelSelection::Event,
                is_default: false,
                landing_level_number: None,
                row_status: ro_content::ValueStatus::Guessed,
            })
            .start_point(ro_content::StartPoint {
                level_path: EVENT_LEVEL.to_owned(),
                actor_name: "EventTown_Test".to_owned(),
                location_cm: EVENT_TOWN,
                rotation_pitch_deg: 0.0,
                rotation_yaw_deg: 0.0,
                rotation_roll_deg: 0.0,
                town_nation: ro_content::Nation::Karus,
                random_radius_cm: EVENT_TOWN_RADIUS,
                nation: ro_content::Nation::Karus,
                minimum_level: 1,
                maximum_level: 85,
                level_number: crate::common::DORION,
                gate_name: String::new(),
                player_level_cap: 0,
            })
    });
    t.w.instance.set_zone(running(EVENT_LEVEL)).unwrap();
    t.send(on_self(CASTING, ESCAPE));
    let away = (t.me().position - EVENT_TOWN).truncate().length();
    assert!(
        away <= EVENT_TOWN_RADIUS + 1.0,
        "{away} cm from the event level's town"
    );
    // vacuum guard: the default level's town is elsewhere.
    assert!((KARUS_TOWN - EVENT_TOWN).truncate().length() > 10_000.0);
}

/// "HP Drain works on players only" (`Fire Release`); `Burning Ray` drains from every enemy.
#[test]
fn fire_release_drains_hp_from_players_only() {
    let drain = |id| -> Skill {
        (
            free(id, 0, SkillMoral::MoralEnemy, (3, 0), 0),
            vec![vital(id, 8, -977, 0, 0)],
        )
    };
    let mut t = Types::new(vec![drain(FIRE_RELEASE), drain(BURNING_RAY)], None);
    let enemy = t.enemy(9, 500.0);
    let weak = |t: &mut Types| {
        let p = t.p;
        t.player_mut(p).unit.health = 1000;
    };

    weak(&mut t);
    let before = t.w.monster().unit.health;
    t.cast_monster(FIRE_RELEASE);
    assert!(t.w.monster().unit.health < before, "the monster is hurt");
    assert_eq!(t.me().health, 1000, "nothing drained from a monster");

    let before = t.player(enemy).unit.health;
    cast_at_player(&mut t, FIRE_RELEASE, enemy);
    assert!(t.player(enemy).unit.health < before, "the player is hurt");
    assert!(t.me().health > 1000, "drained from a player");

    weak(&mut t);
    t.cast_monster(BURNING_RAY);
    assert!(t.me().health > 1000, "another drain takes from a monster");
}

/// "Increases 100% mana regeneration" (`Awe`): twice the MP of a tick.
// covers-skill: buff-172
#[test]
fn awe_doubles_the_mana_of_a_tick() {
    let skill: Skill = (
        free(AWE, 0, SkillMoral::MoralSelf, (4, 0), 80),
        vec![buff_row(AWE, 172, |r| r.maximum_mana = 100)],
    );
    let mut t = Types::new(vec![skill], None);
    let p = t.p;
    let gain = |t: &mut Types| {
        t.player_mut(p).unit.mana = 1000;
        t.w.run(Duration::from_secs(5));
        t.me().mana - 1000
    };
    let plain = gain(&mut t);
    assert!(plain > 0, "vacuum guard: a tick came");
    put(&mut t, UnitRef::Player(p), AWE, 172);
    assert_eq!(gain(&mut t), plain * 2);
}

/// "reflecting the first physical damage taken back to the enemy as 1200 damage. Doesn't work on
/// monsters."
// covers-skill: buff-25
#[test]
fn a_reflecting_shield_sends_the_first_hit_of_a_player_back() {
    let mut base = free(REFLECTING_BLAZE, 0, SkillMoral::MoralSelf, (4, 0), 100);
    base.category = Some(ro_content::SkillPointCategory::SkillPointCat1);
    let skill: Skill = (base, vec![buff_row(REFLECTING_BLAZE, 25, |_| {})]);
    let mut t = Types::new(vec![skill], None);
    let me = UnitRef::Player(t.p);
    let enemy = t.enemy(9, 400.0);
    let monster = t.monster();
    put(&mut t, me, REFLECTING_BLAZE, 25);

    t.w.apply(vec![Effect::NpcAttack {
        npc: t.w.npc,
        target: me,
    }]);
    assert!(holds(&t, me, 25), "a monster's hit leaves the shield");
    assert_eq!(t.unit(monster).health, crate::harness::MONSTER_HP);

    let mine = t.player(t.p).actor_id.get();
    // The master passive (points 80) would lower what the enemy takes.
    t.player_mut(enemy).skill_points = [0; 11];
    let (before, full) = (t.me().health, t.player(enemy).unit.health);
    for _ in 0..40 {
        t.w.send(9, attack_request(ReplicationType::PlayerRep, mine));
        t.w.run(Duration::from_millis(2500));
        if t.me().health < before {
            break;
        }
    }
    assert!(t.me().health < before, "vacuum guard: a hit landed");
    assert_eq!(full - t.player(enemy).unit.health, 1200, "sent back once");
    assert!(!holds(&t, me, 25), "spent");
}

/// "Increases your Physical Defense by 20% when your HP is 30% or below" (`Undying`).
#[test]
fn undying_starts_at_thirty_percent() {
    let base = rows::base(
        UNDYING,
        1128,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (0, 0),
        100,
    );
    let row = buff_row(UNDYING, 176, |r| {
        r.defense_percent = 20;
        r.duration_seconds = 10;
    });
    let mut t = Types::new(vec![(base, vec![row])], None);
    let (me, monster, p) = (UnitRef::Player(t.p), t.monster(), t.p);
    t.player_mut(p).unit.health = 3000;
    hurt(&mut t, monster, me, 100);
    assert!(!holds(&t, me, 176), "above 30 %");
    t.player_mut(p).unit.health = 1300;
    hurt(&mut t, monster, me, 300);
    let low = t.me().health;
    assert!(low > 0 && low * 100 <= t.me().max_health * 30, "set-up");
    assert!(holds(&t, me, 176), "at 30 % or below");
    assert_eq!(
        t.me().buffs.terms().defence_percent_secondary,
        20,
        "the observed +20 %"
    );
    t.w.run(Duration::from_millis(10_200));
    assert!(!holds(&t, me, 176), "for its 10 s");
}

/// "After a kill, you're immortal for 5 seconds. Doesn't work on monsters."
// covers-skill: buff-180
#[test]
fn invincible_starts_with_a_kill_and_holds_players_off() {
    let base = rows::base(
        INVINCIBLE,
        1128,
        10,
        0,
        0,
        0.0,
        0.0,
        0.0,
        SkillMoral::MoralSelf,
        (0, 0),
        100,
    );
    let row = buff_row(INVINCIBLE, 180, |r| r.duration_seconds = 5);
    let mut t = Types::new(vec![(base, vec![row])], None);
    let (me, monster) = (UnitRef::Player(t.p), t.monster());
    let enemy = UnitRef::Player(t.enemy(9, 400.0));
    t.w.apply(vec![Effect::Kill {
        unit: monster,
        killer: Some(me),
    }]);
    assert!(holds(&t, me, 180), "started by the kill");
    let full = t.me().health;
    hurt(&mut t, enemy, me, 500);
    assert_eq!(t.me().health, full, "no damage from a player");
    hurt(&mut t, monster, me, 500);
    let left = t.me().health;
    assert!(left < full, "a monster's damage lands");
    t.w.run(Duration::from_millis(5200));
    let now = t.me().health;
    hurt(&mut t, enemy, me, 500);
    assert!(t.me().health < now, "over after 5 s");
}

/// "Enables to use a skill twice" (`Fresh Mind`): the next skill gets no cooldown, the one after it does.
// covers-skill: buff-23
#[test]
fn fresh_mind_lets_one_skill_be_used_twice() {
    let fresh: Skill = (
        free(FRESH_MIND, 0, SkillMoral::MoralSelf, (4, 0), 100),
        vec![buff_row(FRESH_MIND, 23, |_| {})],
    );
    let heal: Skill = (
        rows::base(
            HEAL,
            1120,
            1,
            0,
            0,
            0.0,
            60.0,
            0.0,
            SkillMoral::MoralSelf,
            (3, 0),
            80,
        ),
        vec![vital(HEAL, 1, 100, 0, 0)],
    );
    let mut t = Types::new(vec![fresh, heal], None);
    let (me, p) = (UnitRef::Player(t.p), t.p);
    t.player_mut(p).unit.health = 1000;
    t.cast_self(FRESH_MIND);
    assert!(holds(&t, me, 23));
    t.cast_self(HEAL);
    assert_eq!(t.me().health, 1100);
    assert!(!holds(&t, me, 23), "spent by the skill");
    t.cast_self(HEAL);
    assert_eq!(t.me().health, 1200, "a second time at once");
    t.cast_self(HEAL);
    assert_eq!(t.me().health, 1200, "then its cooldown runs");
}

/// "Reduces the healing and energy gain" (`Missing Recovery`): 70 % of the HP and, by its row, 90 % of the
/// MP (K241: the row counts, the text says 30 % less for both).
// covers-skill: buff-217
#[test]
fn missing_recovery_takes_a_share_of_a_heal() {
    let curse: Skill = (
        free(MISSING_RECOVERY, 0, SkillMoral::MoralAreaEnemy, (4, 0), 50),
        vec![buff_row(MISSING_RECOVERY, 217, |r| {
            r.maximum_health_percent = 70;
            r.maximum_mana_percent = 90;
        })],
    );
    let mut t = Types::new(vec![curse], None);
    let (me, p) = (UnitRef::Player(t.p), t.p);
    put(&mut t, me, MISSING_RECOVERY, 217);
    t.player_mut(p).unit.health = 1000;
    t.player_mut(p).unit.mana = 1000;
    t.w.apply(vec![Effect::Heal {
        from: me,
        to: me,
        hp: 1000,
        mp: 1000,
        magic: MagicId(HEAL),
    }]);
    assert_eq!((t.me().health, t.me().mana), (1700, 1900));
}

/// "Removes HP buffs from an enemy. Doesn't work on monsters" (`Empathy`, `Moral` 19).
#[test]
fn empathy_ends_the_hp_buff_of_an_enemy_player() {
    let empathy: Skill = (
        free(EMPATHY, 55, SkillMoral::MoralAnimal1, (4, 0), 50),
        vec![buff_row(EMPATHY, 1, |r| {
            r.maximum_health_percent = 99;
            r.duration_seconds = 1;
        })],
    );
    let faith: Skill = (
        free(FAITH, 145, SkillMoral::MoralParty, (4, 0), 50),
        vec![buff_row(FAITH, 1, |r| r.maximum_health = 1000)],
    );
    let mut t = Types::new(vec![empathy, faith], None);
    let enemy = t.enemy(9, 500.0);
    let friend = t.friend(8, 400.0);
    let (enemy_unit, friend_unit) = (UnitRef::Player(enemy), UnitRef::Player(friend));
    put(&mut t, enemy_unit, FAITH, 1);
    put(&mut t, friend_unit, FAITH, 1);
    let mana = t.me().mana;

    cast_at_player(&mut t, EMPATHY, friend);
    t.cast_monster(EMPATHY);
    assert_eq!(t.me().mana, mana, "refused at a friend and at a monster");
    let of = |t: &Types, unit| t.unit(unit).buffs.get(BuffType(1)).map(|b| b.magic);
    assert_eq!(of(&t, friend_unit), Some(MagicId(FAITH)));

    cast_at_player(&mut t, EMPATHY, enemy);
    assert_ne!(of(&t, enemy_unit), Some(MagicId(FAITH)), "the buff is gone");
    t.w.run(Duration::from_millis(1200));
    assert_eq!(of(&t, enemy_unit), None, "and nothing stays");
}

/// `Seal of Magic` has damage over time alone; its stun row counts all the same.
#[test]
fn seal_of_magic_stuns_by_its_damage_over_time() {
    let seal: Skill = (
        free(SEAL_OF_MAGIC, 0, SkillMoral::MoralEnemy, (3, 0), 100),
        vec![
            vital(SEAL_OF_MAGIC, 1, 0, -19_600, 20),
            buff_row(SEAL_OF_MAGIC, 47, |r| r.duration_seconds = 3),
        ],
    );
    let mut t = Types::new(vec![seal], None);
    let monster = t.monster();
    t.cast_monster(SEAL_OF_MAGIC);
    assert_eq!(t.unit(monster).combat.over_time.len(), 1, "set-up");
    assert!(holds(&t, monster, 47), "stunned");
}

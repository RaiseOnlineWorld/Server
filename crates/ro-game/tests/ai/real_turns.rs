//! Two monsters' scripted turns on their real rows (audit of the play rows 11-25, rows 20 and 21; Phase 4):
//! the Lizard Dragon 20002 of Protean Kingdom with its real profile and skills, and the stun of the Centaur
//! Chieftain 20001 landing through the monster's turn, after which the victim's next cast is refused.
//!
//! The rows are hand copies of build 2026-12-17 (client 17.0.0): `data/database/monster-info.jsonl` row
//! `20002` / `20001` (`AgreeHpTurns[0]`, the stage the AI runs until Phase 7; the later stages repeat the
//! same list) and `dump_ram_MAGIC`, `dump_ram_MAGIC_TYPE3`, `dump_ram_MAGIC_TYPE4`. The profiles' other
//! values (aggro 5 m, give-up beyond 50 m, slot distance 70 m, group radius 20 m, consideration 35 m, the
//! speeds 300 / 700 / 600 / 600, the skill waits 1 to 20 s) equal [`beast`]'s; the melee distance (15 m and
//! 2 m) and the montage counts (4 and 2) are the rows' own. One deviation: the rows wander
//! (`RandomLocation`, 15 m); the bodies here stand (`Stationary`), so the distances of the tests are exact
//! (`main.rs`). `MonsterTurnWaitPercent` is set to 100 (K243).

use super::*;
use ro_content::{
    AgreeNumbers, AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack, MagicBase, MagicEffect, MagicId,
    MechanicKey,
};
use ro_game::ai::ShownSkill;
use ro_game::buff::BuffType;
use ro_game::effect::Effect;
use ro_game::magic::monster::MonsterAim;
use ro_protocol::enums::{
    EMagicEtcTypes, MagicOpcodeBluePrint, MagicSendType, SkillFailedType, SkillMoral,
};
use ro_protocol::tcp::SkillCast;

use crate::rows;

/// The Lizard Dragon of Protean Kingdom (and Death Valley).
const LIZARD: NpcId = NpcId(20_002);
/// `Fire_Ball_Fly_Lizard` ("Fireball"): `Moral` 7, `Type1` 3, `Range` 100, `Etc` 1; 6185 fire, 1000 over 20 s.
const FIREBALL: i32 = 29_951_136;
/// `Lizard_Yere_Vurma_FX` ("Ground Slam"): `Moral` 10, radius 1000; 4070 fire, 1000 over 20 s.
const GROUND_SLAM: i32 = 29_951_137;
/// `Ates_Puskurme_FX_2` ("Flame Thrower"): `Moral` 10, radius 1000; 5070 fire, 1000 over 20 s.
const FLAME_THROWER: i32 = 29_951_138;

/// The Centaur Chieftain (Death Valley).
const CENTAUR: NpcId = NpcId(20_001);
/// `Centaur_Owner_Alan_Stun` ("Stunning Strike"): `Moral` 10, `Type1` 3, `Msp` 10, `Etc` 1; 4235 lightning,
/// 1000 over 3 s, and the type-4 row `BuffType` 47 for 3 s that its `Type1`/`Type2` do not name.
const STUNNING_STRIKE: i32 = 29_951_151;

/// A self buff of the victim's class (Warlord, free page 1060, 1 point): test row; any skill of the victim
/// serves, the stun's gate does not read the skill.
const SELF_BUFF: i32 = 30_900_151;

/// The fireball row's waits (`RangeAgreeMinWaitSeconds` 3, `RangeAgreeMaxWaitSeconds` 5).
const FIRE_WAIT_MIN: Duration = Duration::from_secs(3);
const FIRE_WAIT_MAX: Duration = Duration::from_secs(5);
/// The fireball row's reach (`RangeAgreeDistance` 2000).
const FIRE_REACH_CM: f32 = 2000.0;
/// The flame thrower's waits (`RandomMinWaitSeconds` 40, `RandomMaxWaitSeconds` 120).
const FLAME_WAIT_MIN: Duration = Duration::from_secs(40);
/// The radius of the two areas around the dragon (`TringerRadius` and `MAGIC_TYPE3.Radius` 1000).
const AREA_RADIUS_CM: f32 = 1000.0;

/// The longest time between two landings of a row that waits at most `wait`: the row becomes due `wait` after
/// its start, the next think comes at most one think interval ([`SCAN`]) later, and the tick quantization
/// adds at most one tick at either end.
fn longest_gap(wait: Duration) -> Duration {
    wait + SCAN + TICK + TICK
}

/// A monster skill of page 1 (no class), as the rows hold it.
fn monster_skill(
    id: i32,
    mana: i32,
    cast_time: f32,
    cooldown_s: f32,
    moral: SkillMoral,
    monster_etc: bool,
) -> MagicBase {
    let mut base = rows::base(
        id,
        1,
        0,
        mana,
        1,
        cast_time,
        cooldown_s,
        100.0,
        moral,
        (3, 0),
        100,
        9,
    );
    if monster_etc {
        base.special_type = EMagicEtcTypes::Monster;
    }
    base
}

/// A stage-0 row of `npc_agree_mode`.
fn agree(
    mode_index: i16,
    trigger: AgreeTringerInfo,
    mode: AiAgreeModeAtack,
    magic: i32,
    montage: &str,
    numbers: AgreeNumbers,
) -> AgreeTurn {
    AgreeTurn {
        turn_index: 0,
        mode_index,
        trigger,
        mode,
        magic: Some(MagicId(magic)),
        maximum_trigger_count: 100,
        spawns: Vec::new(),
        animation: Some(montage.into()),
        mark: ro_content::GroundMark::default(),
        numbers,
    }
}

/// The Lizard Dragon's four rows of stage 0, in row order.
fn dragon_turns() -> Vec<AgreeTurn> {
    const ANIM: &str = "/Game/Monster/Monsters/LizardDragon/Anim/";
    let fireball_montage = format!(
        "{ANIM}alper_03_gdragon_anim_export_Anim_attack5_Montage.alper_03_gdragon_anim_export_Anim_attack5_Montage"
    );
    vec![
        agree(
            0,
            AgreeTringerInfo::RandomTimeTringer,
            AiAgreeModeAtack::CenterRegionSkill,
            FLAME_THROWER,
            &format!("{ANIM}Yere_Ates_Puskurme.Yere_Ates_Puskurme"),
            AgreeNumbers {
                random_waits_s: (40.0, 120.0),
                places: 1,
                radius_cm: 1000.0,
                ..AgreeNumbers::default()
            },
        ),
        agree(
            1,
            AgreeTringerInfo::HpTringer,
            AiAgreeModeAtack::CenterRegionSkill,
            GROUND_SLAM,
            &format!("{ANIM}Yere_Vurma_Anim_Montage.Yere_Vurma_Anim_Montage"),
            AgreeNumbers {
                health_high: 0.5,
                health_low: 0.1,
                health_waits_s: (25.0, 50.0),
                places: 1,
                radius_cm: 1000.0,
                ..AgreeNumbers::default()
            },
        ),
        // `DeBuffAgreeMode` true: held (R-PROTO-1), as the real-snapshot test counts it.
        agree(
            2,
            AgreeTringerInfo::TimeTringer,
            AiAgreeModeAtack::FlaySkill,
            FIREBALL,
            &fireball_montage,
            AgreeNumbers {
                debuff_mode: true,
                wait_s: 5.0,
                reach_cm: 3000.0,
                range_waits_s: (3.0, 5.0),
                places: 1,
                radius_cm: 3000.0,
                ..AgreeNumbers::default()
            },
        ),
        agree(
            3,
            AgreeTringerInfo::TimeTringer,
            AiAgreeModeAtack::FlaySkill,
            FIREBALL,
            &fireball_montage,
            AgreeNumbers {
                reach_cm: 2000.0,
                range_waits_s: (3.0, 5.0),
                places: 1,
                radius_cm: 3000.0,
                ..AgreeNumbers::default()
            },
        ),
    ]
}

/// A profile of `turns` on [`beast`]'s values with the row's melee distance and montage count.
fn real_profile(turns: Vec<AgreeTurn>, melee_distance_cm: f32, montages: u8) -> AiProfile {
    let casts: Vec<_> = turns.iter().filter_map(|t| t.cast().ok()).collect();
    AiProfile {
        melee_distance_cm,
        melee_attack_montage_count: montages,
        turns,
        casts,
        ..beast()
    }
}

/// The dragon's three skills.
fn dragon_skills(builder: ContentBuilder) -> ContentBuilder {
    builder
        .magic_def(
            monster_skill(FIREBALL, 0, 20.0, 2.5, SkillMoral::MoralEnemy, true),
            vec![rows::vital(FIREBALL, 1, -6185, -1000, 0, 20, 1)],
        )
        .magic_def(
            monster_skill(
                GROUND_SLAM,
                0,
                13.0,
                18.3,
                SkillMoral::MoralAreaEnemy,
                false,
            ),
            vec![rows::vital(GROUND_SLAM, 1, -4070, -1000, 1000, 20, 1)],
        )
        .magic_def(
            monster_skill(
                FLAME_THROWER,
                0,
                13.0,
                18.3,
                SkillMoral::MoralAreaEnemy,
                false,
            ),
            vec![rows::vital(FLAME_THROWER, 1, -5070, -1000, 1000, 20, 1)],
        )
}

/// A world of one Lizard Dragon, RNG seed `seed`, spawned: the world and its key.
fn dragon_world(seed: u64) -> (World, NpcKey) {
    let profile = real_profile(dragon_turns(), 1500.0, 4);
    let magics: Vec<i32> = profile.casts.iter().map(|c| c.magic.0).collect();
    // Vacuum guard: the casts the real-snapshot test pins (`phase3_npc_magic_real`), the debuff row held.
    assert_eq!(magics, [FLAME_THROWER, GROUND_SLAM, FIREBALL]);
    let builder = dragon_skills(content(
        vec![point(0, LIZARD, 1, 0.0)],
        vec![(LIZARD, profile)],
    ))
    .mechanic_value(MechanicKey::MonsterTurnWaitPercent, "100");
    let mut w = World::new(builder, seed);
    w.tick_at(FIRST_DELAY);
    let npc = w.the_npc();
    (w, npc)
}

/// A player `c` at `at` with health enough for minutes of the dragon's fire.
fn sturdy_player(w: &mut World, c: i64, at: Vec3) -> PlayerId {
    let p = w.add_player(c, at);
    let unit = &mut w.instance.player_mut(p).unwrap().unit;
    unit.max_health = 100_000_000;
    unit.health = 100_000_000;
    p
}

/// What a monster's turns did.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Seen {
    /// A cast started: the skill, and the place of an area.
    Shown(i32, Option<Vec3>),
    /// A cast landed: the skill and its aim.
    Landed(i32, MonsterAim),
}

/// Ticks for `duration`, calling `each` before every tick, and lists what the turns did with the time of the
/// tick that applied it.
fn watch(
    w: &mut World,
    duration: Duration,
    mut each: impl FnMut(&mut World),
) -> Vec<(Duration, Seen)> {
    let end = w.elapsed() + duration;
    let mut out = Vec::new();
    while w.elapsed() < end {
        each(w);
        let at = w.elapsed() + TICK;
        for effect in w.peek() {
            match effect {
                Effect::NpcSkillShown {
                    shown: ShownSkill { magic, area, .. },
                    ..
                } => out.push((at, Seen::Shown(magic.0, area))),
                Effect::NpcTurnCast { cast, .. } => {
                    out.push((at, Seen::Landed(cast.magic.0, cast.aim)));
                }
                _ => {}
            }
        }
        w.step();
    }
    out
}

/// Ticks until a cast of `magic` lands, at most `limit`: the time of its tick.
fn first_landing(w: &mut World, magic: i32, limit: Duration) -> Option<Duration> {
    let end = w.elapsed() + limit;
    while w.elapsed() < end {
        let at = w.elapsed() + TICK;
        let lands = w
            .peek()
            .iter()
            .any(|e| matches!(e, Effect::NpcTurnCast { cast, .. } if cast.magic == MagicId(magic)));
        w.step();
        if lands {
            return Some(at);
        }
    }
    None
}

/// The times of the landings of `magic` in `list`.
fn landings(list: &[(Duration, Seen)], magic: i32) -> Vec<(Duration, MonsterAim)> {
    list.iter()
        .filter_map(|(at, seen)| match *seen {
            Seen::Landed(m, aim) if m == magic => Some((*at, aim)),
            _ => None,
        })
        .collect()
}

/// The times of the starts of `magic` in `list`.
fn shows(list: &[(Duration, Seen)], magic: i32) -> Vec<Duration> {
    list.iter()
        .filter_map(|(at, seen)| match *seen {
            Seen::Shown(m, _) if m == magic => Some(*at),
            _ => None,
        })
        .collect()
}

/// Audit row 20, test 6: the dragon's fireball row (`TimeTringer`, `RangeAgreeDistance` 2000, waits 3 to 5 s)
/// throws at a player 15 m away every 3 to 5 s: at least 1 + ⌊30 s / longest gap⌋ = 6 landings in 30 s
/// after the first, each gap within the row's waits (plus one think interval and the tick quantization). At
/// 25 m, the dragon held in place, the row stays due and throws nothing; back at 15 m it throws again. Neither
/// area around itself (10 m) reaches 15 m.
///
/// `guessed`: the row has neither `TringerWaitSeconds` nor a random pair, so its waits are the range pair
/// (`time_waits`, a registered guess), read as seconds at `MonsterTurnWaitPercent` 100 (K243, guessed). The
/// play row's "every 3 to 5 s within 20 m" (`docs/phase-4/monster-skills.md`) rests on both.
#[test]
fn the_lizard_dragon_throws_its_fireball_every_3_to_5_s_within_20_m() {
    for seed in [21, 22, 23] {
        let (mut w, npc) = dragon_world(seed);
        let at = w.npc(npc).unit.position;
        let p = sturdy_player(&mut w, 1, east(at, 300.0));
        assert!(
            w.run_until(secs(2), |w| w.target(npc) == Some(UnitRef::Player(p))),
            "{seed}: vacuum guard: it takes the player on at 3 m"
        );
        let dragon = w.npc(npc).unit.position;
        w.move_player(p, east(dragon, 1500.0));
        let health = |w: &World| w.instance.player(p).unwrap().player.unit.health;
        let full = health(&w);

        let first = first_landing(&mut w, FIREBALL, longest_gap(FIRE_WAIT_MAX) + secs(1))
            .unwrap_or_else(|| panic!("{seed}: a first fireball"));
        let list = watch(&mut w, secs(30), |_| {});
        let mut times = vec![first];
        for (time, aim) in landings(&list, FIREBALL) {
            assert_eq!(aim, MonsterAim::Unit(UnitRef::Player(p)), "{seed}");
            if time <= first + secs(30) {
                times.push(time);
            }
        }
        let max_gap = longest_gap(FIRE_WAIT_MAX);
        let fewest = 1 + usize::try_from(secs(30).as_millis() / max_gap.as_millis()).unwrap();
        assert_eq!(fewest, 6, "the bound of the audit's row");
        assert!(times.len() >= fewest, "{seed}: {times:?}");
        for pair in times.windows(2) {
            let gap = pair[1] - pair[0];
            assert!(
                gap + TICK >= FIRE_WAIT_MIN && gap <= max_gap,
                "{seed}: {gap:?} between two fireballs ({times:?})"
            );
        }
        for magic in [FLAME_THROWER, GROUND_SLAM] {
            assert!(shows(&list, magic).is_empty(), "{seed}: {magic} at 15 m");
        }
        assert!(health(&w) < full, "{seed}: the fireballs hurt");

        // 25 m: beyond the row's reach. The dragon would follow; it is held where it stands.
        assert!(
            w.run_until(secs(1), |w| w.npc(npc).memory.turns.casting.is_none()),
            "{seed}: no throw in flight (MonsterThrowDelayMs 450)"
        );
        let held = w.npc(npc).unit.position;
        w.move_player(p, east(held, 2500.0));
        let far = watch(&mut w, secs(30), |w| w.place_npc(npc, held));
        assert!(far.is_empty(), "{seed}: nothing at 25 m: {far:?}");
        assert!(
            horizontal(held, w.instance.player(p).unwrap().player.unit.position) > FIRE_REACH_CM,
            "{seed}"
        );
        assert_eq!(
            w.target(npc),
            Some(UnitRef::Player(p)),
            "{seed}: vacuum guard: it still holds the player"
        );
        let fireball_due = w.npc(npc).memory.turns.clocks[2].due_at;
        assert!(
            fireball_due.is_some_and(|due| due <= w.clock.now()),
            "{seed}: vacuum guard: the row is due and waits for the reach"
        );
        w.move_player(p, east(held, 1500.0));
        assert!(
            first_landing(&mut w, FIREBALL, max_gap).is_some(),
            "{seed}: within 20 m again, it throws"
        );
    }
}

/// Audit row 20, test 6: the two areas around the dragon come by time and by health, not by nearness (the
/// audit's note against the play row). A player 3 m away for 130 s sees the flame thrower (`RandomTimeTringer`,
/// 40 to 120 s from the start of the fight) at least once, never before 40 s, and never the ground slam while
/// the dragon's health is full; the ground slam (`HPTringer`, 10 to 50 %) starts at the first think after the
/// health enters its share.
#[test]
fn the_lizard_dragons_areas_come_by_time_and_by_health() {
    for seed in [21, 22, 23] {
        let (mut w, npc) = dragon_world(seed);
        let at = w.npc(npc).unit.position;
        let stood = east(at, 300.0);
        let p = sturdy_player(&mut w, 1, stood);
        assert!(
            w.run_until(secs(2), |w| w.target(npc) == Some(UnitRef::Player(p))),
            "{seed}: vacuum guard: the fight starts"
        );
        let fight = w.elapsed();
        let list = watch(&mut w, secs(130), |_| {});
        let flames = shows(&list, FLAME_THROWER);
        assert!(!flames.is_empty(), "{seed}: a flame thrower in 130 s");
        assert!(
            flames[0] + TICK >= fight + FLAME_WAIT_MIN,
            "{seed}: not before its first wait: {:?}",
            flames[0] - fight
        );
        let landed = landings(&list, FLAME_THROWER);
        assert!(!landed.is_empty(), "{seed}: {list:?}");
        for (_, aim) in &landed {
            let MonsterAim::Place { center, .. } = *aim else {
                panic!("{seed}: {aim:?}");
            };
            assert!(horizontal(center, stood) <= AREA_RADIUS_CM, "{seed}");
        }
        assert!(
            shows(&list, GROUND_SLAM).is_empty(),
            "{seed}: no ground slam at full health"
        );
        assert_eq!(w.npc(npc).unit.health, MAX_HEALTH, "{seed}: vacuum guard");

        // A moment with nothing in flight and the flame thrower not due: the next start is the slam's.
        assert!(
            w.run_until(secs(130), |w| {
                let turns = &w.npc(npc).memory.turns;
                turns.casting.is_none()
                    && turns.clocks[0]
                        .due_at
                        .is_some_and(|due| due > w.clock.now() + SCAN + TICK)
            }),
            "{seed}"
        );
        w.npc_mut(npc).unit.health = MAX_HEALTH * 4 / 10;
        let slam = watch(&mut w, SCAN + TICK, |_| {});
        assert_eq!(
            shows(&slam, GROUND_SLAM).len(),
            1,
            "{seed}: at 40 % at once: {slam:?}"
        );
    }
}

/// The Centaur Chieftain's first row of stage 0 (`HPTringer` 10 to 30 %, waits 20 to 40 s,
/// `CenterRegionSkill`, radius 1000). Its other four rows are left out, so the stun has one source.
fn centaur_turns() -> Vec<AgreeTurn> {
    vec![agree(
        0,
        AgreeTringerInfo::HpTringer,
        AiAgreeModeAtack::CenterRegionSkill,
        STUNNING_STRIKE,
        "/Game/Monster/Monsters/CentaurChieftain/Anim/atack4_Montage.atack4_Montage",
        AgreeNumbers {
            health_high: 0.3,
            health_low: 0.1,
            health_waits_s: (20.0, 40.0),
            places: 1,
            radius_cm: 1000.0,
            ..AgreeNumbers::default()
        },
    )]
}

/// The stun skill with its hidden type-4 row, and the victim's own skill.
fn centaur_skills(builder: ContentBuilder) -> ContentBuilder {
    let MagicEffect::Buff(mut stun) = rows::buff(STUNNING_STRIKE, 47, 100, 3) else {
        unreachable!()
    };
    stun.avoid_rate = 100;
    builder
        .magic_def(
            monster_skill(
                STUNNING_STRIKE,
                10,
                20.0,
                2.5,
                SkillMoral::MoralAreaEnemy,
                true,
            ),
            vec![
                rows::vital(STUNNING_STRIKE, 1, -4235, -1000, 0, 3, 3),
                MagicEffect::Buff(stun),
            ],
        )
        .magic_def(
            rows::base(
                SELF_BUFF,
                1060,
                1,
                0,
                0,
                0.0,
                0.0,
                0.0,
                SkillMoral::MoralSelf,
                (4, 0),
                100,
                9,
            ),
            vec![rows::buff(SELF_BUFF, 6, 100, 10)],
        )
}

/// The answer to the victim's c2s 0x19 of [`SELF_BUFF`] now (the handler's compute, read-only).
fn cast_answer(w: &World, p: PlayerId) -> Option<Option<SkillFailedType>> {
    let cast = SkillCast {
        phase: MagicOpcodeBluePrint::MagicCasting,
        cast_mode: MagicSendType::TargetLocation,
        skill_id: u32::try_from(SELF_BUFF).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(0.0),
        target_pos_y: Some(0.0),
        target_pos_z: Some(0.0),
    };
    let view = w.instance.view();
    let placed = w.instance.player(p).unwrap();
    let effects = ro_game::magic::on_cast(&view, p, placed, &cast, w.clock.now());
    result_of(&effects)
}

/// Why the cast chain refuses the victim's [`SELF_BUFF`] now, with its HP and life: the diagnostic of a
/// failed assertion (the s2c 0x20 only says `UnknowFailed`).
fn why_refused(w: &World, p: PlayerId) -> String {
    let view = w.instance.view();
    let player = &w.instance.player(p).unwrap().player;
    let content = view.content();
    let fields = ro_game::combat::stats::player_fields(player, &content.items);
    let caster = ro_game::magic::Caster {
        who: UnitRef::Player(p),
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let def = content.magic.get(MagicId(SELF_BUFF)).unwrap();
    let verdict = ro_game::magic::validate(
        &caster,
        def,
        ro_game::magic::CastTarget::Caster,
        ro_game::magic::CastStage::Land,
        &view,
        w.clock.now(),
    );
    format!(
        "refusal {:?}, health {} of {}, life {:?}, buffs {:?}",
        verdict.err(),
        player.unit.health,
        player.unit.max_health,
        player.unit.life,
        player.unit.buffs.iter().map(|b| b.kind).collect::<Vec<_>>()
    )
}

/// A ring of 16,000 HP (`MaxHealthCap`): the stun's recalc sets the victim's maximum from its gear, so the
/// sturdy victim keeps the HP to outlive the skill's 4,235 damage and its 3 s over time.
const RING: i32 = 902_000_016;

fn ring() -> ro_content::ItemDef {
    crate::item_rows::def(RING, |d| {
        d.item.slot = 12;
        d.item.maximum_health_bonus = 16_000;
    })
}

/// The refusal of the s2c 0x20 among `effects`, a landing's included.
fn result_of(effects: &[Effect]) -> Option<Option<SkillFailedType>> {
    effects.iter().find_map(|e| match e {
        Effect::CastResult { refusal, .. } => Some(*refusal),
        Effect::CastLanding(landing) => result_of(&landing.effects),
        _ => None,
    })
}

/// Audit row 21, test 7: a stun that a real skill lands through the monster's turn (`Stunning Strike` of the
/// Centaur Chieftain: its health row fires as the health enters 10 to 30 %, the area lands, the hidden
/// `BuffType` 47 row of 3 s rides on the damage, `riders.rs`), not an injected buff. In the tick it holds,
/// the victim's next cast is refused (`UnknowFailed`, the freeze gate); once it ended with its clamp, the
/// same cast is accepted. What the client shows for a stunned **monster** is an open question (audit row
/// 21: only 0x23 is sent); no test.
#[test]
fn a_stun_of_the_centaur_chieftains_turn_refuses_the_victims_next_cast() {
    let profile = real_profile(centaur_turns(), 200.0, 2);
    assert_eq!(profile.casts.len(), 1, "vacuum guard: the row casts");
    let builder = centaur_skills(content(
        vec![point(0, CENTAUR, 1, 0.0)],
        vec![(CENTAUR, profile)],
    ))
    .mechanic_value(MechanicKey::MonsterTurnWaitPercent, "100")
    .item_def(ring());
    let mut w = World::spawned(builder);
    let npc = w.the_npc();
    let at = w.npc(npc).unit.position;
    let p = sturdy_player(&mut w, 1, east(at, 300.0));
    let worn = crate::item_rows::instance(7_000_012, &ring(), 100);
    w.instance
        .player_mut(p)
        .unwrap()
        .inventory
        .place(crate::item_rows::equip_at(12), worn, false)
        .unwrap();
    assert!(
        w.run_until(secs(2), |w| w.target(npc) == Some(UnitRef::Player(p))),
        "vacuum guard: the fight starts"
    );
    assert_eq!(
        cast_answer(&w, p),
        Some(None),
        "vacuum guard: it may cast: {}",
        why_refused(&w, p)
    );
    w.npc_mut(npc).unit.health = MAX_HEALTH / 5;

    let frozen = |w: &World| {
        w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .is_frozen(w.clock.now())
    };
    let mut turn_landed = false;
    let end = w.elapsed() + secs(3);
    while w.elapsed() < end && !frozen(&w) {
        turn_landed |= w.peek().iter().any(|e| {
            matches!(e, Effect::NpcTurnCast { cast, .. } if cast.magic == MagicId(STUNNING_STRIKE))
        });
        w.step();
    }
    assert!(turn_landed, "the turn landed the skill");
    assert!(frozen(&w), "the stun holds");
    let unit = &w.instance.player(p).unwrap().player.unit;
    let freeze = unit.speed.freeze.expect("the freeze slot");
    assert_eq!(freeze.magic, MagicId(STUNNING_STRIKE));
    assert_eq!(freeze.until - w.clock.now(), secs(3), "the row's Duration");
    assert_eq!(
        unit.buffs.get(BuffType::STUN).map(|b| b.caster),
        Some(UnitRef::Npc(npc)),
        "the monster's stun"
    );
    assert_eq!(
        cast_answer(&w, p),
        Some(Some(SkillFailedType::UnknowFailed)),
        "the next cast in the stun's tick"
    );

    w.run(secs(3));
    assert!(!frozen(&w), "ended with its clamp");
    assert_eq!(
        cast_answer(&w, p),
        Some(None),
        "accepted again: {}",
        why_refused(&w, p)
    );
}

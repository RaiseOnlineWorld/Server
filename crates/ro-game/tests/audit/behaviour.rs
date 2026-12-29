//! What no pure function tells, bound to a running instance: each test compares the audit's answer with
//! what happens.

use std::time::Duration;

use ro_content::{
    AggroTrigger, AgreeNumbers, AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack, AiProfile,
    EnumBehaviorType, EnumScanType, MagicEffect, MagicId, MagicType4, NpcStat, PlayerClass,
    RawAiDelay, RawAttackDelay, SkillWait, Stat, SwingSkill, ValueStatus,
};
use ro_game::audit::{BuffHolder, Caster, PartKind, Support, audit, buff, monster_skills};
use ro_game::buff::plan::{self, Source, Victim};
use ro_game::effect::Effect;
use ro_game::random_stream::FRandomStream;
use ro_game::unit::UnitRef;
use ro_protocol::enums::SkillMoral;

use crate::harness::Cast;
use crate::parts::{base, content};
use crate::rows;
use crate::world::{MONSTER, World};

const ID: i32 = 30_900_200;

fn row(kind: i32, edit: impl FnOnce(&mut MagicType4)) -> MagicType4 {
    let MagicEffect::Buff(mut row) = rows::buff(ID, kind, 100, 60) else {
        panic!("a type-4 row");
    };
    edit(&mut row);
    row
}

/// A world whose monster holds `row`, if one is given.
fn monster_with(row: Option<&MagicType4>) -> Cast {
    let skill = (
        base(ID, 0, 0, SkillMoral::MoralEnemy, (4, 0)),
        row.map(|r| vec![MagicEffect::Buff(*r)]).unwrap_or_default(),
    );
    let mut c = Cast::new(vec![skill], 10_000);
    let to = UnitRef::Npc(c.w.npc);
    if let Some(row) = row {
        let source = Source {
            caster: UnitRef::Player(c.p),
            magic: MagicId(ID),
            offensive: true,
            status_rate: None,
        };
        let victim = Victim {
            who: to,
            unit: c.w.unit(to),
            fields: None,
        };
        let buff = plan::victim(
            &source,
            row,
            &victim,
            plan::duration_of(row),
            c.w.clock_now(),
            &mut FRandomStream::with_seed(1),
        )
        .unwrap();
        c.w.apply(vec![Effect::ApplyBuff { to, buff }]);
        assert!(!c.w.unit(to).buffs.is_empty(), "the buff is on the monster");
    }
    c
}

/// How far the monster of `c` walks in 100 ms at 1000 cm/s.
fn walked(mut c: Cast) -> f32 {
    let npc = c.w.npc;
    let to = c.w.monster().unit.position + glam::Vec3::new(100_000.0, 0.0, 0.0);
    let walk = || Effect::NpcMove {
        npc,
        to,
        speed_cm_s: 1_000,
    };
    c.w.apply(vec![walk()]);
    let from = c.w.monster().unit.position;
    c.wait(Duration::from_millis(100));
    c.w.apply(vec![walk()]);
    c.w.monster().unit.position.distance(from)
}

#[test]
fn a_slow_changes_a_monsters_step_exactly_when_the_audit_says_so() {
    let slow = row(40, |r| r.movement_speed_percent = 50);
    let free = walked(monster_with(None));
    assert!(free > 10.0, "the free monster walks: {free} cm");
    let slowed = walked(monster_with(Some(&slow)));
    let built = buff(&slow, BuffHolder::Monster).support == Support::Built;
    assert_eq!(slowed < free * 0.9, built, "{slowed} cm against {free} cm");
}

/// K318: a slow on a monster takes its percent of the monster's step (`ai::step_speed`, the speed slot of
/// its buffs; that a slow takes its whole percent from a monster is `guessed`, `ai::chase`). `Freezing Ray`
/// (30154890: `BuffType` 40, `Speed` 46, 12 s) and `Maim` (30149871: 40, `Speed` 65, 10 s): a behaviour of
/// 700 cm/s steps at 322 and 455 cm/s.
// covers-skill: buff-40
#[test]
fn a_slow_on_a_monster_takes_its_percent_of_the_step() {
    for (speed, step) in [(46, 322), (65, 455)] {
        let slow = row(40, |r| r.movement_speed_percent = speed);
        let c = monster_with(Some(&slow));
        let modifiers = c.w.monster().unit.speed;
        assert_eq!(
            ro_game::ai::step_speed(700, &modifiers),
            step,
            "Speed {speed}"
        );
    }
    let free = monster_with(None);
    let modifiers = free.w.monster().unit.speed;
    assert_eq!(
        ro_game::ai::step_speed(700, &modifiers),
        700,
        "vacuum guard"
    );
}

/// K318: a speed row of type 6 below 100 slows a monster the same way: `Freezing Bolt` (29960746:
/// `BuffType` 6, `Speed` 60, 3 s), "Freezes the target for 3 seconds", steps at 60 % (420 of 700 cm/s).
// covers-skill: buff-6
#[test]
fn a_type_6_slow_on_a_monster_takes_its_percent_of_the_step() {
    let bolt = row(6, |r| {
        r.movement_speed_percent = 60;
        r.duration_seconds = 3;
    });
    let c = monster_with(Some(&bolt));
    let modifiers = c.w.monster().unit.speed;
    assert_eq!(ro_game::ai::step_speed(700, &modifiers), 420);
}

#[test]
fn a_stun_holds_a_monster_as_the_audit_says() {
    let stun = row(47, |_| {});
    assert!(buff(&stun, BuffHolder::Monster).locks);
    assert_eq!(walked(monster_with(Some(&stun))), 0.0);
}

#[test]
fn a_maximum_hp_debuff_reaches_a_monster_as_the_audit_says() {
    let wither = row(1, |r| r.maximum_health_percent = 80);
    let audit = buff(&wither, BuffHolder::Monster);
    assert_eq!(audit.support, Support::Built);
    let c = monster_with(Some(&wither));
    assert_eq!(c.w.monster().unit.max_health, 8_000);
}

/// A percent of what the holder has: the resistances of `BuffType` 181 (`Magic Weakness`, columns 70) on a
/// player and on a monster, and a monster's weapon-kind defences under `Fragility` (252, `SpecialAmount`
/// 50). The engine scales them (`buffs::combat_buffs::a_resistance_curse_lowers_fire_cold_and_lightning_by_its_percent`);
/// a probe holder without any called both inert until the S1 sweep (2026-12-28).
#[test]
fn a_percent_of_what_the_holder_has_is_built() {
    let weakness = row(181, |r| {
        r.resistances.fire = 70;
        r.resistances.cold = 70;
        r.resistances.lightning = 70;
    });
    for holder in [BuffHolder::Player, BuffHolder::Monster] {
        let audit = buff(&weakness, holder);
        assert_eq!(audit.support, Support::Built, "{holder:?}");
        assert!(
            audit
                .changes
                .iter()
                .any(|c| c.name == "fire resistance %" && c.by == -30),
            "{holder:?}: {:?}",
            audit.changes
        );
    }
    let fragility = row(252, |r| r.special_amount = 50);
    assert_eq!(
        buff(&fragility, BuffHolder::Monster).support,
        Support::Built
    );
    // Vacuum guard: a row of the kind whose columns are neutral changes nothing.
    let neutral = row(181, |_| {});
    assert_eq!(buff(&neutral, BuffHolder::Monster).support, Support::Inert);
}

/// The passives an event starts or the critical chance reads learned (`ro_game::magic::passive`, tested by
/// `magic_types::class_passives`) are built: low HP (176, `Undying`), a kill (175, `Warlord's Instinct`)
/// and `Deadly Touch` (178); a passive row neither reads stays inert (S1 sweep 2026-12-28: the audit
/// called all of them inert).
#[test]
fn the_passives_an_event_starts_are_built() {
    let page = i32::from(u8::from(PlayerClass::Warlord)) * 10 + 8;
    for (kind, said) in [
        (176, Some("its row on the player at low HP")),
        (175, Some("its row on the player after a kill")),
        (
            178,
            Some("a chance of a critical skill hit while learned, not with a bow"),
        ),
        // Vacuum guard: `Devotion`'s kind starts on no event.
        (179, None),
    ] {
        let content = content((
            base(ID, page, 1, SkillMoral::MoralSelf, (0, 0)),
            vec![MagicEffect::Buff(row(kind, |r| r.duration_seconds = 10))],
        ));
        let def = content.magic.get(MagicId(ID)).unwrap();
        let audit = audit(&content, def, Caster::Player);
        let part = &audit.parts[0];
        assert_eq!(part.kind, PartKind::Passive, "{kind}");
        match said {
            Some(said) => {
                assert_eq!(part.support, Support::Built, "{kind}");
                assert_eq!(part.detail, said, "{kind}");
            }
            None => assert_eq!(part.support, Support::Inert, "{kind}"),
        }
    }
}

/// The displayed defence of the test's player as a `class` with `points` in category 6.
fn defence(class: PlayerClass, points: i32) -> i32 {
    let mut c = Cast::new(crate::harness::every_skill(), 10_000);
    let content = crate::world::content(10_000).build().unwrap();
    let player = c.player_mut();
    player.class = class;
    player.level = 85;
    player.skill_points = [0; 11];
    player.skill_points[6] = points;
    player.refresh_stats(&content, 0).unwrap();
    player.derived.total_ac
}

#[test]
fn the_warriors_shield_passives_change_the_defence_exactly_when_the_audit_says_so() {
    // `Eternal Shield`: 80 points, "+30% defence".
    let page = i32::from(u8::from(PlayerClass::Warlord)) * 10 + 6;
    let skill = (
        base(ID, page, 80, SkillMoral::MoralSelf, (0, 0)),
        Vec::new(),
    );
    let content = content(skill);
    let audit = audit(
        &content,
        content.magic.get(MagicId(ID)).unwrap(),
        Caster::Player,
    );
    let without = defence(PlayerClass::Warlord, 0);
    let with = defence(PlayerClass::Warlord, 80);
    assert!(without > 0);
    assert_eq!(with != without, audit.is_whole(), "{without} and {with}");
}

#[test]
fn the_passives_of_the_damage_body_are_found_by_their_points() {
    // `Sacred Armor` (5 points, -10%) and `Preservative` (10 points, -15%) of the master page.
    let page = i32::from(u8::from(PlayerClass::Warlord)) * 10 + 8;
    for (points, kept) in [
        (5, "takes 90% of the damage"),
        (10, "takes 85% of the damage"),
    ] {
        let content = content((
            base(ID, page, points, SkillMoral::MoralSelf, (0, 0)),
            Vec::new(),
        ));
        let def = content.magic.get(MagicId(ID)).unwrap();
        let audit = audit(&content, def, Caster::Player);
        assert_eq!(audit.parts[0].kind, PartKind::PassiveDamageTaken);
        assert_eq!(audit.parts[0].detail, kept);
        assert!(audit.is_whole());
    }
}

fn guessed<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

/// A monster that attacks on sight, with the skill in its swings (`in_swing`, every swing) and in a scripted
/// turn (`in_turn`), beside a player for ten seconds: whether the audit says it casts, and whether it did.
fn said_and_cast(in_swing: bool, in_turn: bool) -> (bool, bool) {
    let skill = MagicId(ID);
    let turns: Vec<AgreeTurn> = in_turn
        .then(|| AgreeTurn {
            turn_index: 0,
            mode_index: 0,
            trigger: AgreeTringerInfo::TimeTringer,
            mode: AiAgreeModeAtack::AtakSkill,
            magic: Some(skill),
            maximum_trigger_count: 1,
            spawns: Vec::new(),
            animation: Some("/Game/Monster/Test/Attack.Attack".into()),
            mark: ro_content::GroundMark::default(),
            numbers: AgreeNumbers {
                wait_s: 2.0,
                places: 1,
                radius_cm: 1000.0,
                ..AgreeNumbers::default()
            },
        })
        .into_iter()
        .collect();
    let mut base = base(ID, 0, 0, SkillMoral::MoralEnemy, (3, 0));
    base.cooldown = Duration::from_secs(600);
    let profile = AiProfile {
        aggro: Some(AggroTrigger {
            distance_cm: 500.0,
            actor_tag: "Player".to_owned(),
            scan_type: EnumScanType::Dusman,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }),
        skill_wait: Some(SkillWait {
            melee_min: RawAiDelay(1.0),
            melee_max: RawAiDelay(1.0),
            ranged_min: RawAiDelay(1.0),
            ranged_max: RawAiDelay(1.0),
        }),
        turns: turns.clone(),
        casts: turns.iter().filter_map(|turn| turn.cast().ok()).collect(),
        ..crate::world::standing(1)
    };
    let mut builder = crate::world::content(100_000)
        .npc_stat(NpcStat {
            attack_delay: guessed(RawAttackDelay(1_000.0)),
            ..crate::world::stat(100_000)
        })
        .ai_profile(MONSTER, profile)
        .magic_def(base, vec![rows::vital(ID, 1, -10, 0, 0, 0, 0)]);
    if in_swing {
        builder = builder.swing_skill(
            MONSTER,
            SwingSkill {
                magic: skill,
                chance_percent: 100,
            },
        );
    }
    let mut w = World::new(builder, 1);
    let player = w.add_player(7, 200.0);
    let unit = &mut w.instance.player_mut(player).unwrap().unit;
    unit.max_health = 1_000_000;
    unit.health = 1_000_000;
    w.run(Duration::from_secs(10));
    assert!(w.monster().ai.target().is_some(), "the monster fights");
    let now = w.clock_now();
    // A swing's skill starts its cooldown; a scripted turn starts none, its row counts what it fired
    // (`ro_game::magic::monster::MonsterCastOrigin::Turn`).
    let monster = w.monster();
    let cast = monster.unit.combat.cooldowns.until(skill, now).is_some()
        || monster
            .memory
            .turns
            .clocks
            .iter()
            .any(|clock| clock.fired > 0);
    let said = monster_skills(&w.content, MONSTER).contains(&skill);
    (said, cast)
}

#[test]
fn a_monster_casts_what_the_audit_says() {
    assert_eq!(said_and_cast(true, false), (true, true), "its swings");
    let (said, cast) = said_and_cast(false, true);
    assert_eq!(said, cast, "a scripted turn");
    assert_eq!(said_and_cast(false, false), (false, false), "no skill");
}

/// Every Rust file below `dir`, as its path from `src` with `/`, and its text.
fn sources(dir: &std::path::Path, from: &std::path::Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, from, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.strip_prefix(from).unwrap().to_string_lossy();
            out.push((
                name.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
    }
}

/// Where a kind is named without being read: the types and tables of the buffs, and the rule whom a debuff
/// cannot touch.
const NO_READERS: [&str; 5] = [
    "buff/mod.rs",
    "buff/columns.rs",
    "buff/kinds.rs",
    "buff/plan.rs",
    "magic/debuff.rs",
];

/// An effect that reads the running entry itself writes no amount, so nothing would tell the audit of it:
/// a named `BuffType` that code outside the tables asks for must not be called inert.
#[test]
fn a_kind_the_engine_reads_is_not_called_inert() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &src, &mut files);
    let kinds = &files.iter().find(|(f, _)| f == "buff/mod.rs").unwrap().1;
    let numbers: Vec<(&str, i32)> = kinds
        .lines()
        .filter_map(|l| {
            let rest = l.trim().strip_prefix("pub const ")?;
            let (name, value) = rest.split_once(": Self = Self(")?;
            Some((name, value.trim_end_matches(");").parse().ok()?))
        })
        .collect();
    assert!(numbers.len() > 15, "vacuum guard: {numbers:?}");
    let code = |text: &str| -> String {
        text.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let mut wrong = Vec::new();
    let mut readers = 0;
    for (file, text) in &files {
        if file.starts_with("audit/") || NO_READERS.contains(&file.as_str()) {
            continue;
        }
        let text = code(text);
        readers += text.matches("BuffType::STUN").count();
        for (name, number) in &numbers {
            // A longer name that starts the same is another kind.
            let read = text
                .split(&format!("BuffType::{name}"))
                .skip(1)
                .any(|after| {
                    !after.starts_with(|c: char| {
                        c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit()
                    })
                });
            if !read || *number < 0 {
                continue;
            }
            // A row with a value in every column a kind could read.
            let row = row(*number, |r| {
                r.attack = 120;
                r.magic_attack = 120;
                r.defense = 10;
                r.defense_percent = 120;
                r.maximum_health = 10;
                r.maximum_mana = 10;
                r.special_amount = 10;
                r.movement_speed_percent = 50;
            });
            if buff(&row, BuffHolder::Player).support != Support::Built {
                wrong.push(format!("{file} reads BuffType::{name} ({number})"));
            }
        }
    }
    assert!(readers > 0, "vacuum guard: the stun has a reader");
    assert!(
        wrong.is_empty(),
        "the audit calls these kinds inert; name them in audit/buffs.rs `acts_elsewhere`: {wrong:#?}"
    );
}

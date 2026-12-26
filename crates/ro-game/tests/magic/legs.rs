//! The draws of a skill hit, the legs that are not built and the open-cast timeout's log (Task 25
//! fix round 1; review I-4, I-6, m-4, m-8). The arrows, the type-1 area and the sacrifices are built
//! since Task 25b (`arrows.rs`, `areas.rs`).

use std::time::Duration;

use ro_content::MagicId;
use ro_game::combat::CombatSettings;
use ro_game::combat::attack::fields_of;
use ro_game::combat::stats::player_fields;
use ro_game::effect::Effect;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::random_stream::{FRandomStream, UnitStreams};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{SkillFailedType, SkillMoral};

use crate::harness::{
    CASTING, Cast, capture_logs, every_skill, flatten, on_self, result_of, targeted,
};
use crate::rows::{self, HEALING_SPRING, HEALTH_POTION_ITEM, SUPERIOR_IMPACT};
use crate::world::TICK;

/// The streams a landing among `effects` replays: the compute's start and end.
fn replay_of(effects: &[Effect]) -> (UnitStreams, UnitStreams) {
    flatten(effects)
        .into_iter()
        .find_map(|e| match e {
            Effect::ReplayStreams { before, after, .. } => Some((before, after)),
            _ => None,
        })
        .expect("the landing replays its draws")
}

/// The steps from `from` to `to`.
fn steps_between(from: FRandomStream, to: FRandomStream) -> u32 {
    let mut probe = from;
    for steps in 0..=64 {
        if probe == to {
            return steps;
        }
        probe.step();
    }
    panic!("more than 64 steps");
}

/// The port's `Superior Impact` hit from the caster on the monster as they are now, drawn from
/// `streams`, at the next tick's time.
fn port_hit(c: &Cast, streams: &mut UnitStreams) -> i32 {
    let view = c.w.instance.view();
    let content = view.content();
    let def = content.magic.get(MagicId(SUPERIOR_IMPACT)).unwrap();
    let rows = skill_rows(def, &content.magic);
    let settings = CombatSettings::from_mechanics(&content.mechanics);
    let player = &c.w.instance.player(c.p).unwrap().player;
    let mut caster = player_fields(player, &content.items);
    caster.rune_critical_ready_at = player.unit.combat.rune_critical_ready_at;
    let target = fields_of(&view, UnitRef::Npc(c.w.npc)).unwrap();
    let now = c.w.clock_now() + TICK;
    hit(&caster, &target, &rows, streams, &settings, now)
        .unwrap()
        .damage
}

/// A skill hit's draws are replayed once on the caster's streams (K141 porting rule 5): after a
/// `Superior Impact` landing the streams are the compute's, stepped by exactly the hit's draws, and
/// two hits in two ticks deal the seeded vector's first and second values.
#[test]
fn a_skill_hit_replays_its_draws_once() {
    const HP: i32 = 1_000_000;
    let mut c = Cast::new(every_skill(), HP);
    let monster = c.w.monster_actor();
    let cast = targeted(CASTING, SUPERIOR_IMPACT, monster);
    let (before, after) = replay_of(&c.judge(&cast));
    assert_eq!(before, c.unit().streams, "the compute starts from them");
    assert!(
        steps_between(before.a, after.a) > 0,
        "vacuum guard: the hit draws"
    );
    // The seeded vector: the port's hits one after the other from the caster's streams.
    let mut vector = c.unit().streams;
    let first = port_hit(&c, &mut vector);
    assert_eq!(vector, after, "the landing draws the hit's draws only");
    c.send(cast.clone());
    let hp = c.w.monster().unit.health;
    assert_eq!(HP - hp, first, "the first value");
    assert_eq!(
        c.unit().streams,
        after,
        "stepped by exactly the hit's draws"
    );
    c.wait(Duration::from_millis(500));
    let second = port_hit(&c, &mut vector);
    c.send(cast);
    assert_eq!(hp - c.w.monster().unit.health, second, "the second value");
    assert_eq!(c.unit().streams, vector);
}

/// A first effect of a type-3 direct type that is not built (201, `Explosive Bolt`'s explosion) is refused
/// at gate 0 with its MP untouched: no charge for a missing leg (re-review n-2; the sacrifices 113 and
/// 115 are built since Task 25b, the percent area damage 51 since K323, `areas.rs`).
#[test]
fn an_unbuilt_direct_type_is_refused_with_its_mp_untouched() {
    for (direct, mana) in [(201, 320), (26, 185)] {
        let id = 30_900_008;
        let base = rows::base(
            id,
            1125,
            1,
            mana,
            0,
            0.0,
            0.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        );
        let mut c = Cast::new(
            vec![(base, vec![rows::vital(id, direct, 500, 0, 0, 0, 0)])],
            20_000,
        );
        let request = on_self(CASTING, id);
        let effects = c.judge(&request);
        assert_eq!(
            result_of(&effects),
            Some(Some(SkillFailedType::UnknowFailed)),
            "direct type {direct}"
        );
        assert!(
            !effects.iter().any(|e| matches!(e, Effect::CastLanding(_))),
            "refused before the landing: direct type {direct}"
        );
        c.send(request);
        assert_eq!(c.unit().mana, 3336, "no MP: direct type {direct}");
    }
}

/// An MP row whose only part is the MP over time (the food magics, `Squid` 30029258: direct type 2,
/// `FirstDamage` 0, `TimeDamage` 1000 over 10 s) lands and uses its item (built by Phase 4 Task 38c; its
/// steps are `debuffs.rs`'s): no MP at once, so no zero MP record (review m-8).
#[test]
fn an_mp_row_with_only_its_over_time_part_lands() {
    let id = 30_029_258;
    let base = rows::base(
        id,
        0,
        0,
        0,
        HEALTH_POTION_ITEM,
        5.0,
        0.0,
        25.0,
        SkillMoral::MoralSelf,
        (3, 0),
        100,
        9,
    );
    let mut c = Cast::new(
        vec![(base, vec![rows::vital(id, 2, 0, 1000, 0, 10, 0)])],
        20_000,
    );
    c.give(0, HEALTH_POTION_ITEM, 3, 9_000_001);
    c.player_mut().unit.mana = 100;
    let effects = c.judge(&on_self(CASTING, id));
    assert_eq!(result_of(&effects), Some(None));
    assert!(
        !flatten(&effects)
            .iter()
            .any(|e| matches!(e, Effect::ManaChange { .. }))
    );
    c.send(on_self(CASTING, id));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 2, "one piece used");
}

/// An open cast that times out is logged at `info` (an operator sees a skill whose cast bar the
/// client never ends), at most once per 10 s, the line naming the timeouts it skipped (review m-4).
#[test]
fn an_open_cast_timeout_is_logged_at_info_once_per_interval() {
    let mut c = Cast::new(every_skill(), 20_000);
    let (logs, _guard) = capture_logs();
    for _ in 0..3 {
        c.send(on_self(CASTING, HEALING_SPRING));
        assert!(c.unit().combat.open_cast.is_some(), "opened");
        c.wait(Duration::from_millis(6600));
        assert!(c.unit().combat.open_cast.is_none(), "timed out");
    }
    let lines = logs.lines("INFO", "open cast timed out");
    assert_eq!(lines.len(), 2, "{}", logs.text());
    assert!(lines[0].contains("magic_id=30156624"), "{}", lines[0]);
    assert!(lines[0].contains("suppressed=0"), "{}", lines[0]);
    assert!(lines[1].contains("suppressed=1"), "{}", lines[1]);
}

/// A cast the client gave up (c2s 0x16) and a shot that never left the bow time out at `debug`: the
/// client sends no landing for either, so neither is the misclassified cast bar the line looks for.
#[test]
fn a_given_up_cast_and_a_shot_time_out_quietly() {
    let shot = 30_900_045;
    let mut skills = every_skill();
    skills.push(crate::rows::paladin_arrow(shot, 1, 100, 35, 5.0));
    let mut c = Cast::new(skills, 20_000);
    c.give(0, crate::rows::ARROW_ITEM, 10, 9_000_002);
    let (logs, _guard) = capture_logs();
    let monster = c.w.monster_actor();
    c.send(crate::harness::targeted(CASTING, shot, monster));
    c.wait(Duration::from_millis(6600));
    c.send(on_self(CASTING, HEALING_SPRING));
    c.w.send(
        crate::harness::CASTER,
        ro_protocol::TcpMessage::SendRemoveSkillLock(ro_protocol::tcp::SendRemoveSkillLock {
            skill_id: 30_156_624,
        }),
    );
    c.wait(Duration::from_millis(6600));
    assert!(c.unit().combat.open_cast.is_none(), "timed out");
    let quiet = logs.lines("DEBUG", "open cast closed without a landing");
    assert_eq!(quiet.len(), 2, "{}", logs.text());
    assert!(logs.lines("INFO", "open cast timed out").is_empty());
}

//! The skill a field monster lands instead of the hit of a swing, in the AI (Phase 4 Task 38c).

use super::*;
use ro_content::{MagicId, SwingSkill};
use ro_game::effect::Effect;

use crate::skills::{ARROW, CURSE, SPELL, with_skills};

/// A beast whose swings land the skills `skills` (skill, chance).
fn swinger(skills: &[(i32, u32)]) -> (World, NpcKey, Vec3) {
    let mut builder = with_skills(content(
        vec![point(0, MONSTER, 1, 0.0)],
        vec![(MONSTER, beast())],
    ));
    for (magic, chance_percent) in skills {
        builder = builder.swing_skill(
            MONSTER,
            SwingSkill {
                magic: MagicId(*magic),
                chance_percent: *chance_percent,
            },
        );
    }
    let w = World::spawned(builder);
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    (w, npc, home)
}

/// The swings and the skills in their place over `duration`, with a player 3 m away.
fn count_swings(w: &mut World, duration: Duration) -> (usize, usize) {
    let (mut hits, mut skills) = (0, 0);
    let end = w.elapsed() + duration;
    while w.elapsed() < end {
        for effect in w.peek() {
            match effect {
                Effect::NpcAttack { .. } => hits += 1,
                Effect::NpcCast { .. } => skills += 1,
                _ => {}
            }
        }
        w.step();
    }
    (hits, skills)
}

#[test]
fn a_skill_takes_the_place_of_a_hit_at_its_chance() {
    let (mut w, _, home) = swinger(&[(CURSE, 100)]);
    w.add_player(1, east(home, 300.0));
    let (hits, skills) = count_swings(&mut w, secs(20));
    assert!(skills >= 12, "vacuum guard: {skills}");
    assert_eq!(hits, 0, "never both");
    // The harpies' 20 %: of about 400 swings, well inside four standard deviations (8 points).
    let (mut w, _, home) = swinger(&[(CURSE, 20)]);
    w.add_player(1, east(home, 300.0));
    let (hits, skills) = count_swings(&mut w, secs(600));
    let swings = hits + skills;
    assert!(swings >= 390, "{swings}");
    assert!(
        (swings * 12..=swings * 28).contains(&(skills * 100)),
        "{skills} of {swings}"
    );
}

/// A swing's skill waits for its cooldown (`SPELL` 2.5 s, longer than a swing): in between the swings hit.
#[test]
fn a_skill_waits_for_its_cooldown() {
    let (mut w, npc, home) = swinger(&[(SPELL, 100)]);
    w.add_player(1, east(home, 300.0));
    let mut casts = Vec::new();
    let mut hits = 0;
    let end = w.elapsed() + secs(20);
    while w.elapsed() < end {
        for effect in w.peek() {
            match effect {
                Effect::NpcCast { .. } => casts.push(w.elapsed()),
                Effect::NpcAttack { .. } => {
                    hits += 1;
                    let cooldowns = &w.npc(npc).unit.combat.cooldowns;
                    let now = w.clock.now() + TICK;
                    assert!(
                        cooldowns.until(MagicId(SPELL), now).is_some(),
                        "a hit while it cools only"
                    );
                }
                _ => {}
            }
        }
        w.step();
    }
    assert!(
        casts.len() >= 4 && hits >= 4,
        "vacuum guard: {} casts, {hits} hits",
        casts.len()
    );
    for pair in casts.windows(2) {
        assert!(
            pair[1] - pair[0] >= Duration::from_millis(2500),
            "{casts:?}"
        );
    }
}

/// Two skills share the swings: 50 and 50 leave no hit, and both land.
#[test]
fn two_skills_share_the_swings() {
    let (mut w, npc, home) = swinger(&[(CURSE, 50), (SPELL, 50)]);
    w.add_player(1, east(home, 300.0));
    let mut seen = std::collections::BTreeSet::new();
    let end = w.elapsed() + secs(60);
    while w.elapsed() < end {
        for effect in w.peek() {
            match effect {
                Effect::NpcCast { magic, .. } => {
                    seen.insert(magic.0);
                }
                Effect::NpcAttack { .. } => {
                    let cooldowns = &w.npc(npc).unit.combat.cooldowns;
                    let now = w.clock.now() + TICK;
                    assert!(
                        cooldowns.any_running(now, |_| true),
                        "a hit only while a skill cools"
                    );
                }
                _ => {}
            }
        }
        w.step();
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), [SPELL, CURSE]);
}

/// The wire of a swing does not tell its skill: the same montage record, then the curse in the next tick.
#[test]
fn a_swing_with_a_skill_shows_the_swing_and_lands_the_skill() {
    let (mut w, npc, home) = swinger(&[(CURSE, 100)]);
    let p = w.add_player(1, east(home, 300.0));
    let cursed = |w: &World| {
        !w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .combat
            .over_time
            .is_empty()
    };
    let before = w.npc(npc).montage_stream;
    assert!(w.run_until(secs(3), cursed));
    assert_ne!(
        format!("{:?}", w.npc(npc).montage_stream),
        format!("{before:?}"),
        "the swing drew its montage"
    );
    assert_eq!(
        w.instance.player(p).unwrap().player.unit.health,
        PLAYER_HEALTH,
        "no hit"
    );
}

/// A skill the engine cannot land, or one that does not exist, leaves the monster its hits.
#[test]
fn a_skill_that_cannot_land_leaves_the_hits() {
    for magic in [ARROW, 1] {
        let (mut w, _, home) = swinger(&[(magic, 100)]);
        w.add_player(1, east(home, 300.0));
        let (hits, skills) = count_swings(&mut w, secs(10));
        assert!(hits >= 5 && skills == 0, "{magic}: {hits} {skills}");
    }
}

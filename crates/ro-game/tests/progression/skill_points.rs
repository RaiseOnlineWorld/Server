//! The skill point flow of K184 (`docs/phase-4/skill-points.md` §7, items 4–7): the level-up's
//! steps, a spend and its refusals on the state and on the wire, both resets with their codes, costs
//! and payments (`0x145777380`, `0x145776F20`), and the special modes that switch them off.

use ro_content::{MagicId, PlayerClass};
use ro_db::{SkillUnlock, SkillUnlockSource};
use ro_game::effect::Effect;
use ro_game::gm::{GmCommand, GmOutcome, execute};
use ro_game::item::{Container, SlotRef};
use ro_game::persist::PersistJob;
use ro_game::player::tcp_out::ServerEvents;
use ro_game::player::{SkillShortcut, Stats};
use ro_game::progression::ProgressionRpc;
use ro_game::progression::points::{
    RESET_ITEM, class_base_stats, free_skill_points, free_stat_points, reset_cost,
};
use ro_game::quest::unlocks::SkillUnlocks;
use ro_protocol::enums::PlayerStatType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::Gold;

use crate::flow::{World, content_with, gain, request, world_with};
use crate::harness::{Wire, wire, wire_with, wire_with_events};
use crate::payment::{base, gold_records, hold, reset_codes, row};
use crate::ports::monster;
use crate::{common, max_exp, with_levels};

/// The eleven entries of free points `free` and the trees 5 … 8.
fn tree(free: i32, cat1: i32, cat2: i32, cat3: i32, master: i32) -> [i32; 11] {
    [free, 0, 0, 0, 0, cat1, cat2, cat3, master, 0, 0]
}

/// The observation Priest's entries at level 82 (free 6; 60, 68, 2, 10).
const PRIEST_82: [i32; 11] = [6, 0, 0, 0, 0, 60, 68, 2, 10, 0, 0];

/// A balance that pays any reset.
const RICH: i64 = 100_000_000;

/// §7 item 4: one level-up from 9, 10, 60 and 79 adds 2 free skill points each (and the stat step);
/// the 79 gains from level 1 to 80 (one level each, observed) end at 142 with the trees 0.
#[test]
fn a_level_up_adds_two_skill_points_from_level_ten() {
    for (from, skill_step, stat_step) in [(9, 2, 3), (10, 2, 3), (60, 2, 5), (79, 2, 5)] {
        let (mut w, p) = world_with(content_with(monster(0.0, None)), from, 0);
        let level = u8::try_from(from).unwrap();
        {
            let player = w.instance.player_mut(p).unwrap();
            player.skill_points = tree(i32::from(free_skill_points(level)), 0, 0, 0, 0);
            player.stat_points = free_stat_points(level);
        }
        gain(&mut w, p, max_exp(from));
        let player = &w.instance.player(p).unwrap().player;
        assert_eq!(player.level, from + 1, "from {from}");
        let expected = i32::from(free_skill_points(level)) + skill_step;
        assert_eq!(player.free_skill_points(), expected, "from {from}");
        assert_eq!(
            player.free_skill_points(),
            i32::from(free_skill_points(level + 1)),
            "the step lands on the formula"
        );
        assert_eq!(
            player.stat_points,
            free_stat_points(level) + stat_step,
            "from {from}"
        );
    }
    // 1 → 80: the first gain is the sum of the maxima of levels 1 … 79, each further one raises the next
    // level out of the rest.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 1, 0);
    let total: i64 = (1..80).map(max_exp).sum();
    gain(&mut w, p, total);
    for level in 2..80 {
        assert_eq!(w.instance.player(p).unwrap().player.level, level);
        gain(&mut w, p, 1);
    }
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (80, 78));
    assert_eq!(player.skill_points, tree(142, 0, 0, 0, 0));
    assert_eq!(player.stat_points, 287);
}

/// §7 item 5: a level-80 Warlord spends one point; the refusals change nothing.
#[test]
fn a_spend_at_level_eighty_and_its_refusals() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 80, 0);
    let set = |w: &mut World, class: PlayerClass, level: i32, entries: [i32; 11]| {
        let player = w.instance.player_mut(p).unwrap();
        player.class = class;
        player.level = level;
        player.skill_points = entries;
    };
    let entries = |w: &World| w.instance.player(p).unwrap().player.skill_points;
    set(&mut w, PlayerClass::Warlord, 80, tree(142, 0, 0, 0, 0));
    request(&mut w, p, ProgressionRpc::SpendSkill(5));
    assert_eq!(entries(&w), tree(141, 1, 0, 0, 0));
    for (class, level, before, code) in [
        // A category outside the trees.
        (PlayerClass::Warlord, 80, tree(141, 1, 0, 0, 0), 9),
        (PlayerClass::Warlord, 80, tree(141, 1, 0, 0, 0), 4),
        // No free point.
        (PlayerClass::Warlord, 80, tree(0, 80, 62, 0, 0), 7),
        // A tree at the level.
        (PlayerClass::Warlord, 80, tree(62, 80, 0, 0, 0), 5),
        // The master tree at level 60.
        (PlayerClass::Warlord, 60, tree(102, 0, 0, 0, 0), 8),
        // The master tree of a first-job class.
        (PlayerClass::Warrior, 80, tree(142, 0, 0, 0, 0), 8),
        // A base class.
        (PlayerClass::LunaskarWarrior, 80, tree(142, 0, 0, 0, 0), 5),
    ] {
        set(&mut w, class, level, before);
        request(&mut w, p, ProgressionRpc::SpendSkill(code));
        assert_eq!(entries(&w), before, "{class:?} {level} {code}");
    }
}

/// The joined viewer as a level-82 Paladin with `entries`, `gold` and a two-slot skill bar, on
/// content with the reset item.
async fn priest(entries: [i32; 11], gold: i64, events: ServerEvents) -> Wire {
    let builder = with_levels(common::content_builder(common::dorion()))
        .item_base(base(RESET_ITEM))
        .item_def(row(RESET_ITEM, 1, 0));
    let mut w = wire_with_events(builder, events).await;
    w.set(82, 0);
    let p = w.player_mut();
    p.class = PlayerClass::Paladin;
    p.skill_points = entries;
    p.gold = Gold(gold);
    p.skill_bar = vec![
        SkillShortcut {
            column: 0,
            slot: 0,
            fill: [0, 0],
            skill: 30_156_120,
        },
        SkillShortcut {
            column: 0,
            slot: 1,
            fill: [0, 0],
            skill: 30_156_912,
        },
    ];
    w
}

fn reset_skills(w: &mut Wire) {
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: false,
        b_is_free: true,
    });
}

fn reset_stats(w: &mut Wire) {
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: true,
        b_is_free: true,
    });
}

/// `AllSkillPointChangeClinet` after `mark` as (code, free), absent values as 0.
fn skill_resets(w: &Wire, mark: usize) -> Vec<(u8, u8)> {
    w.calls::<pawn::AllSkillPointChangeClinetParams>(mark)
        .into_iter()
        .map(|c| (c.succes.unwrap_or(0), c.new_skill_point.unwrap_or(0)))
        .collect()
}

fn snapshot_saved(w: &mut Wire) -> bool {
    std::iter::from_fn(|| w.jobs.try_recv().ok()).any(|job| matches!(job, PersistJob::Snapshot(_)))
}

/// §7 item 6: the observation Priest's reset at level 82: free 146, the trees 0, the skill bar
/// empty, `AllSkillPointChangeClinet(0, 146)`, the cost in gold taken (`bIsFree` ignored), the save
/// queued, and no `Client_ResetPointCallback`.
#[tokio::test]
async fn the_skill_reset_returns_the_level_total_and_takes_its_cost() {
    let mut w = priest(PRIEST_82, RICH, ServerEvents::default()).await;
    while w.jobs.try_recv().is_ok() {}
    let cost = reset_cost(82, false);
    assert_eq!(cost, Gold(39_969_844));
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(0, 146)]);
    assert_eq!(w.player().skill_points, tree(146, 0, 0, 0, 0));
    assert!(w.player().skill_bar.is_empty(), "the skill bar is wiped");
    assert_eq!(w.player().gold, Gold(RICH - cost.0));
    assert_eq!(
        gold_records(&w, mark),
        [(
            1,
            u64::try_from(cost.0).unwrap(),
            u64::try_from(RICH - cost.0).unwrap()
        )]
    );
    assert!(snapshot_saved(&mut w), "the reset is saved");
    assert!(
        !w.names(mark).contains(&"Client_ResetPointCallback"),
        "the body sends no callback: {:?}",
        w.names(mark)
    );
}

/// Plan Phase 5 Task 16 (K184): a skill reset gives back points only. The unlocks of the quest skills stay,
/// the open ones and the closed ones, after the player's own reset and after a GM's, and no job of either
/// writes them (only the item transactions of the skill quests do). The load-time repair is
/// `save::quests::a_load_repair_keeps_the_unlocks`.
#[tokio::test]
async fn a_skill_reset_keeps_the_unlocks() {
    let mut w = priest(PRIEST_82, RICH, ServerEvents::default()).await;
    let stored = [
        SkillUnlock {
            magic: 30_162_744,
            source: SkillUnlockSource::PrimaryCost,
        },
        SkillUnlock {
            magic: 30_162_745,
            source: SkillUnlockSource::ClassChange,
        },
    ];
    let unlocks = SkillUnlocks::from_stored(&stored);
    let open = vec![MagicId(30_162_744)];
    w.player_mut().skill_unlocks = unlocks.clone();
    w.player_mut().unlocked_skills = open.clone();
    // The jobs are kept until the end: an item job dropped unanswered would end the session.
    let mut jobs = Vec::new();

    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(0, 146)], "vacuum guard: done");
    jobs.extend(std::iter::from_fn(|| w.jobs.try_recv().ok()));
    assert_eq!(w.player().skill_unlocks, unlocks, "the player's reset");
    assert_eq!(w.player().unlocked_skills, open, "the player's reset");

    w.player_mut().skill_points = PRIEST_82;
    let ctx = w.h.gm_context();
    let character = w.h.character;
    let task = tokio::spawn(async move {
        let reset = GmCommand::ResetStatSkill {
            character,
            stats: false,
        };
        execute(&ctx, reset).await
    });
    assert_eq!(w.h.run_until(task).await, Ok(GmOutcome::Accepted));
    assert_eq!(
        w.player().skill_points,
        tree(146, 0, 0, 0, 0),
        "vacuum guard: the GM's reset is done"
    );
    jobs.extend(std::iter::from_fn(|| w.jobs.try_recv().ok()));
    assert_eq!(w.player().skill_unlocks, unlocks, "the GM's reset");
    assert_eq!(w.player().unlocked_skills, open, "the GM's reset");

    for job in &jobs {
        if let PersistJob::ItemTxn(job) = job {
            assert_eq!(job.record.skill_unlock, None, "no reset writes an unlock");
        }
    }
}

/// §7 item 6: the reset item pays a skill reset before any gold.
#[tokio::test]
async fn the_reset_item_pays_the_skill_reset() {
    let mut w = priest(PRIEST_82, RICH, ServerEvents::default()).await;
    hold(
        &mut w,
        SlotRef::new(Container::Inventory, 0).unwrap(),
        RESET_ITEM,
        1,
        true,
    );
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(0, 146)]);
    assert_eq!(w.player().gold, Gold(RICH));
    assert!(gold_records(&w, mark).is_empty());
    assert_eq!(w.player().inventory.iter(Container::Inventory).count(), 0);
}

/// §7 item 6: below level 45 a skill reset is free.
#[tokio::test]
async fn a_skill_reset_below_level_45_is_free() {
    let mut w = priest(tree(20, 50, 0, 0, 0), RICH, ServerEvents::default()).await;
    w.set(44, 0);
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(0, 70)]);
    assert_eq!(w.player().gold, Gold(RICH));
    assert!(gold_records(&w, mark).is_empty());
}

/// §7 item 6: the refusals answer their codes and change nothing: nothing to reset (2), no gold
/// and no item above level 45 (3); below level 10 every entry is cleared with code 1.
#[tokio::test]
async fn the_skill_reset_refusals_answer_their_codes() {
    // Nothing held in the trees and free points left.
    let mut w = priest(tree(146, 0, 0, 0, 0), RICH, ServerEvents::default()).await;
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(2, 146)]);
    assert_eq!(w.player().gold, Gold(RICH));
    assert_eq!(w.player().skill_bar.len(), 2);
    // A tree point in entry 1 (outside the four trees) counts as held, as the body's sum.
    let mut entries = tree(145, 0, 0, 0, 0);
    entries[1] = 1;
    w.player_mut().skill_points = entries;
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(0, 146)]);

    // No gold and no reset item.
    let mut w = priest(PRIEST_82, 0, ServerEvents::default()).await;
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(3, 6)]);
    assert_eq!(w.player().skill_points, PRIEST_82);
    assert_eq!(w.player().skill_bar.len(), 2);

    // Level 9: everything cleared, nothing paid, the bar kept.
    let mut w = priest(tree(0, 3, 0, 0, 0), RICH, ServerEvents::default()).await;
    w.set(9, 0);
    let mark = w.mark();
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark), [(1, 0)]);
    assert_eq!(w.player().skill_points, [0; 11]);
    assert_eq!(w.player().gold, Gold(RICH));
    assert_eq!(w.player().skill_bar.len(), 2);
}

/// A death match or a snow war: the skill reset answers 4, the stat reset 5 with every value 0,
/// and a spend is refused with `SkillPointChangeClinet(0, …)`; nothing changes.
#[tokio::test]
async fn special_modes_switch_the_point_requests_off() {
    for events in [
        ServerEvents {
            death_match: true,
            ..ServerEvents::default()
        },
        ServerEvents {
            snow_war: true,
            ..ServerEvents::default()
        },
    ] {
        let mut w = priest(PRIEST_82, RICH, events).await;
        let mark = w.mark();
        reset_skills(&mut w);
        assert_eq!(skill_resets(&w, mark), [(4, 6)], "{events:?}");
        assert_eq!(w.player().skill_points, PRIEST_82);
        w.player_mut().stats.strength = 150;
        let mark = w.mark();
        reset_stats(&mut w);
        let stat = w.calls::<pawn::AllPointChangeClinetParams>(mark);
        assert_eq!(stat.len(), 1, "{events:?}");
        assert_eq!(stat[0].succes, Some(5));
        assert_eq!(
            [
                stat[0].new_total_point.unwrap_or(0),
                i32::from(stat[0].by_str.unwrap_or(0)),
                i32::from(stat[0].by_cha.unwrap_or(0)),
            ],
            [0, 0, 0],
            "a refusal carries 0"
        );
        assert_eq!(w.player().stats.strength, 150);
        let mark = w.mark();
        w.pawn_rpc(&pawn::SkillPointChangeServerParams {
            type_value: Some(5),
        });
        let replies = w.calls::<pawn::SkillPointChangeClinetParams>(mark);
        assert_eq!(replies.len(), 1, "{events:?}");
        assert!(!replies[0].succes);
        assert_eq!(
            (
                replies[0].type_value,
                replies[0].free_skill_point.unwrap_or(0),
                replies[0].new_type_value.unwrap_or(0)
            ),
            (Some(5), 6, 60)
        );
        assert_eq!(w.player().skill_points, PRIEST_82);
        assert_eq!(w.player().gold, Gold(RICH));
        // P9-599: the preset of all four categories is refused as the single point is.
        let mark = w.mark();
        w.pawn_rpc(&one_more_in_the_third());
        let presets = w.calls::<pawn::ClientSkillPointPresetResultParams>(mark);
        assert_eq!(presets.len(), 1, "{events:?}");
        assert!(!presets[0].b_success, "{events:?}");
        assert_eq!(w.player().skill_points, PRIEST_82);
    }
    // Vacuum guard: outside the special modes the same preset is taken.
    let mut w = priest(PRIEST_82, RICH, ServerEvents::default()).await;
    let mark = w.mark();
    w.pawn_rpc(&one_more_in_the_third());
    let presets = w.calls::<pawn::ClientSkillPointPresetResultParams>(mark);
    assert_eq!(presets.len(), 1);
    assert!(presets[0].b_success);
    assert_eq!(w.player().skill_points[5..9], [60, 68, 3, 10]);
}

/// The Priest's preset of [`PRIEST_82`] with one point more in the third category.
fn one_more_in_the_third() -> pawn::AllSkillPointPresetParams {
    pawn::AllSkillPointPresetParams {
        point_page1: Some(60),
        point_page2: Some(68),
        point_page3: Some(3),
        point_page4: Some(10),
    }
}

/// §7 item 5 on the wire: a spend answers `SkillPointChangeClinet(1, 5, free, points)` after the
/// change, a refusal `(0, 5, free, points)` as they are (`0x1457C24B0`).
#[tokio::test]
async fn a_spend_is_answered_with_the_values_after_it() {
    let mut w = wire_with(with_levels(common::content_builder(common::dorion()))).await;
    w.set(80, 0);
    w.player_mut().class = PlayerClass::Warlord;
    w.player_mut().skill_points = tree(142, 0, 0, 0, 0);
    let mark = w.mark();
    w.pawn_rpc(&pawn::SkillPointChangeServerParams {
        type_value: Some(5),
    });
    let replies = w.calls::<pawn::SkillPointChangeClinetParams>(mark);
    assert_eq!(replies.len(), 1);
    assert!(replies[0].succes);
    assert_eq!(
        (
            replies[0].type_value,
            replies[0].free_skill_point,
            replies[0].new_type_value
        ),
        (Some(5), Some(141), Some(1))
    );
    w.player_mut().skill_points = tree(62, 80, 0, 0, 0);
    let mark = w.mark();
    w.pawn_rpc(&pawn::SkillPointChangeServerParams {
        type_value: Some(5),
    });
    let replies = w.calls::<pawn::SkillPointChangeClinetParams>(mark);
    assert_eq!(replies.len(), 1);
    assert!(!replies[0].succes);
    assert_eq!(
        (replies[0].free_skill_point, replies[0].new_type_value),
        (Some(62), Some(80))
    );
}

/// The stat reset at level 82 takes its cost and returns the level's total with the class values.
#[tokio::test]
async fn the_stat_reset_returns_the_level_total() {
    let mut w = priest(PRIEST_82, RICH, ServerEvents::default()).await;
    w.player_mut().stats = Stats {
        strength: 50,
        stamina: 210,
        dexterity: 55,
        intelligence: 216,
        charisma: 50,
    };
    w.player_mut().stat_points = 6;
    let mark = w.mark();
    reset_stats(&mut w);
    assert_eq!(reset_codes(&w, mark), [0]);
    assert_eq!(w.player().stat_points, free_stat_points(82));
    assert_eq!(
        w.player().stats,
        class_base_stats(PlayerClass::Paladin).unwrap()
    );
    assert_eq!(w.player().gold, Gold(RICH - reset_cost(82, false).0));
    // The payment refusal carries 0 in every value.
    let mut w = priest(PRIEST_82, 0, ServerEvents::default()).await;
    let mark = w.mark();
    reset_stats(&mut w);
    let stat = w.calls::<pawn::AllPointChangeClinetParams>(mark);
    assert_eq!(stat.len(), 1);
    assert_eq!(stat[0].succes, Some(4));
    assert_eq!(stat[0].new_total_point.unwrap_or(0), 0);
}

/// The free resets of a low level (I-3): the first one gives the points back and saves; asked for again with
/// nothing spent it is answered, without a recalc and without a save.
#[tokio::test]
async fn a_free_reset_that_changes_nothing_saves_nothing() {
    let mut w = wire().await;
    w.set(20, 0);
    w.player_mut().stats.strength = 150;
    let mark = w.mark();
    reset_stats(&mut w);
    assert!(snapshot_saved(&mut w), "vacuum guard: a change is saved");
    for _ in 0..3 {
        reset_stats(&mut w);
    }
    assert_eq!(reset_codes(&w, mark), [0; 4]);
    assert!(!snapshot_saved(&mut w));
    // Below level 10 the skill reset clears and answers in the same way.
    w.set(9, 0);
    w.player_mut().skill_points = tree(3, 0, 0, 0, 0);
    let mark = w.mark();
    reset_skills(&mut w);
    assert!(snapshot_saved(&mut w));
    reset_skills(&mut w);
    assert_eq!(skill_resets(&w, mark).len(), 2);
    assert!(!snapshot_saved(&mut w));
}

/// A point spent and reset again and again below level 45, where the reset is free (N-2): each saves the
/// character, so the resets have a pace. One over it changes nothing and is answered.
#[tokio::test]
async fn free_resets_that_change_something_have_a_pace() {
    const OVER: usize = 7;
    let burst = usize::try_from(ro_game::pace::STORED.burst.get()).unwrap();
    let mut w = wire().await;
    w.set(20, 0);
    let mark = w.mark();
    let mut saves = 0;
    for _ in 0..burst + OVER {
        w.player_mut().stats.strength = 150;
        reset_stats(&mut w);
        saves += usize::from(snapshot_saved(&mut w));
    }
    assert_eq!(saves, burst);
    assert_eq!(w.player().stats.strength, 150, "the last one was refused");
    let codes = reset_codes(&w, mark);
    assert_eq!(codes.len(), burst + OVER, "every one is answered");
    assert!(codes[..burst].iter().all(|code| *code == 0), "{codes:?}");
    assert!(codes[burst..].iter().all(|code| *code == 5), "{codes:?}");
    // A moment later the player goes on.
    w.h.clock.advance(std::time::Duration::from_secs(1));
    reset_stats(&mut w);
    assert!(snapshot_saved(&mut w));
}

/// However often the progress asks for a save in one tick, one snapshot is queued.
#[tokio::test]
async fn the_saves_of_one_tick_are_one_snapshot() {
    let mut w = wire().await;
    w.set(20, 0);
    while w.jobs.try_recv().is_ok() {}
    let viewer = w.h.viewer;
    let mut effects = Vec::new();
    for _ in 0..5 {
        for request in [
            ProgressionRpc::ResetPoints {
                stats: true,
                free: true,
            },
            ProgressionRpc::SpendStat(u8::from(PlayerStatType::StatStr)),
        ] {
            effects.push(Effect::Progression {
                player: viewer,
                request,
            });
        }
    }
    w.apply(effects);
    let saves = std::iter::from_fn(|| w.jobs.try_recv().ok())
        .filter(|job| matches!(job, PersistJob::Snapshot(_)))
        .count();
    assert_eq!(saves, 1);
}

/// A client that acknowledges nothing while others fill its reliable buffer loses its connection, and that
/// is no violation of its own (M-1).
#[tokio::test]
async fn an_overflowed_client_is_no_offender() {
    let mut w = wire().await;
    w.set(20, 0);
    let viewer = w.h.viewer;
    let gains = (0..600)
        .map(|_| Effect::GainExp {
            player: viewer,
            amount: ro_util::Exp(1),
            reason: ro_protocol::enums::EExpChangeProcessTye::Monster,
        })
        .collect();
    w.apply(gains);
    let overflows = w.metric("ro_udp_overflows_total");
    assert_eq!(overflows, 1.0, "vacuum guard: the buffer ran over");
    assert_eq!(w.violations("malformed_packet"), 0.0);
}

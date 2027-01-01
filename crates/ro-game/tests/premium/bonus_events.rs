//! The bonus events (Phase 7 Task 24) and the one place where all rates meet (`ro_game::gain`): each gain
//! with and without an event, beside a premium and a title, at the start and at the end, and the lines a
//! player gets. Every amount is computed by hand.

use std::time::Duration;

use jiff::Timestamp;
use ro_content::{BonusKind, NpcStat, Stat, ValueStatus};
use ro_game::combat::DamageKind;
use ro_game::combat::stats::{ExternalBonuses, ExtraBonus};
use ro_game::effect::Effect;
use ro_game::event::bonus::{BonusUpdate, RunningBonus};
use ro_game::instance::InstanceInput;
use ro_game::loot::pickup::{LootRefusal, gold_of, plan_take};
use ro_game::loot::{DropEntry, GOLD_ITEM};
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::world::event::director::RunScope;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EExternalBonusTypes;
use ro_util::{Clock, Exp, Gold};

use super::harness::{Wire, wire};
use super::world::{self, HOME, MAX_HEALTH, World};
use super::{BATTLE, XP, active, common, content_builder};

/// The world's wall clock when the tests act, Unix seconds: the monster spawns after 15 s.
const NOW_S: i64 = 15;

/// A world whose monster gives 1000 experience, player 1 of level 50 2 m from it.
fn world_50() -> (World, PlayerId) {
    // A monster of the player's level: no experience is cut for a level below (`exp::by_level`).
    let stat = NpcStat {
        level: Some(Stat {
            value: 50,
            status: ValueStatus::Guessed,
        }),
        experience: Some(Stat {
            value: 1000.0,
            status: ValueStatus::Guessed,
        }),
        ..world::stat(MAX_HEALTH)
    };
    let mut w = World::new(content_builder(HOME).npc_stat(stat), 7);
    let p = w.add_player(1, 200.0);
    w.instance.player_mut(p).unwrap().level = 50;
    (w, p)
}

/// The server's list `generation`: `(kind, percent, seconds left)` everywhere.
fn list(w: &World, generation: u64, running: &[(BonusKind, u16, u64)]) -> BonusUpdate {
    let now = w.clock.now();
    BonusUpdate {
        generation,
        running: running
            .iter()
            .map(|&(kind, percent, seconds)| RunningBonus {
                kind,
                percent,
                scope: RunScope::SERVER,
                ends: now + Duration::from_secs(seconds),
            })
            .collect(),
    }
}

/// The list arrives in one tick and counts from the next one on.
fn run(w: &mut World, running: &[(BonusKind, u16, u64)]) {
    let update = list(w, 1, running);
    w.inbound.try_send(InstanceInput::Bonuses(update)).unwrap();
    w.step();
    w.step();
}

fn strike(w: &mut World, by: PlayerId, amount: i32) {
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(by),
        to: UnitRef::Npc(w.npc),
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }]);
}

fn exp(w: &World, p: PlayerId) -> i64 {
    w.instance.player(p).unwrap().player.exp.0
}

/// A title that raises `kind`.
fn title(kind: EExternalBonusTypes, value: i32, is_percent: bool) -> ExternalBonuses {
    ExternalBonuses {
        entries: vec![(u8::from(kind), ExtraBonus { value, is_percent })],
    }
}

#[test]
fn every_rate_is_a_percent_of_the_share_and_all_are_added() {
    let (mut w, p) = world_50();
    let player = w.instance.player_mut(p).unwrap();
    // The XP premium gives 400 % at level 50, the event 50 %, the title 5 %: never 50 % of the raised 5000.
    player.premiums = active(XP, NOW_S);
    player.external = title(EExternalBonusTypes::MonsterXp, 5, true);
    run(&mut w, &[(BonusKind::Experience, 50, 600)]);
    strike(&mut w, p, MAX_HEALTH);
    assert!(!w.monster().is_alive(), "vacuum guard");
    assert_eq!(exp(&w, p), 1000 + 4000 + 500 + 50);
}

#[test]
fn an_event_raises_the_share_of_every_damager() {
    let (mut w, a) = world_50();
    let b = w.add_player(2, 250.0);
    w.instance.player_mut(b).unwrap().level = 50;
    run(&mut w, &[(BonusKind::Experience, 100, 600)]);
    strike(&mut w, a, MAX_HEALTH / 2);
    strike(&mut w, b, MAX_HEALTH / 2);
    assert!(!w.monster().is_alive(), "vacuum guard");
    assert_eq!((exp(&w, a), exp(&w, b)), (1000, 1000));
}

/// The death decides: damage dealt before the start counts with the bonus, and a fight that lasts past the
/// end gives none, without any further message of World.
#[test]
fn the_moment_of_the_death_decides_in_the_middle_of_a_fight() {
    let (mut w, p) = world_50();
    strike(&mut w, p, MAX_HEALTH / 2);
    run(&mut w, &[(BonusKind::Experience, 100, 600)]);
    assert!(w.monster().is_alive(), "vacuum guard");
    strike(&mut w, p, MAX_HEALTH);
    assert_eq!(exp(&w, p), 2000);

    let (mut w, p) = world_50();
    run(&mut w, &[(BonusKind::Experience, 100, 2)]);
    assert_eq!(
        w.instance.player(p).unwrap().player.area_rates.experience,
        100
    );
    strike(&mut w, p, MAX_HEALTH / 2);
    w.run(Duration::from_secs(2));
    assert_eq!(
        w.instance.player(p).unwrap().player.area_rates.experience,
        0
    );
    strike(&mut w, p, MAX_HEALTH);
    assert_eq!(exp(&w, p), 1000);
}

#[test]
fn an_older_list_changes_nothing_and_a_new_player_gets_the_rates() {
    let (mut w, p) = world_50();
    let newer = list(&w, 5, &[(BonusKind::Gold, 30, 600)]);
    let older = list(&w, 4, &[(BonusKind::Gold, 90, 600)]);
    for update in [newer, older] {
        w.inbound.try_send(InstanceInput::Bonuses(update)).unwrap();
        w.step();
    }
    let late = w.add_player(2, 250.0);
    w.step();
    for id in [p, late] {
        assert_eq!(w.instance.player(id).unwrap().player.area_rates.gold, 30);
    }
    // A stop before the planned end.
    let stopped = list(&w, 6, &[]);
    w.inbound.try_send(InstanceInput::Bonuses(stopped)).unwrap();
    w.step();
    w.step();
    assert_eq!(w.instance.player(p).unwrap().player.area_rates.gold, 0);
}

fn gold(count: i32) -> DropEntry {
    DropEntry {
        item: GOLD_ITEM,
        count,
        ..DropEntry::EMPTY
    }
}

#[test]
fn gold_bonus_uses_checked_math() {
    let content = content_builder(HOME).build().unwrap();
    let mut p = common::player(&common::warrior_row(), 1);
    p.premiums = active(BATTLE, 0);
    p.area_rates.gold = 30;
    p.external = title(EExternalBonusTypes::EarnedDropGold, 20, true);
    // 101 + trunc(25.25) + trunc(30.3) + trunc(20.2)
    assert_eq!(gold_of(&p, &gold(101), &content), Gold(101 + 25 + 30 + 20));
    assert_eq!(gold_of(&p, &gold(0), &content), Gold(0));
    // The highest amount and rate fit, and the carry cap refuses the pick-up: nothing wraps or is cut.
    p.premiums = ro_game::premium::Premiums::default();
    p.external = ExternalBonuses::default();
    p.area_rates.gold = 1000;
    let most = i64::from(i32::MAX);
    assert_eq!(gold_of(&p, &gold(i32::MAX), &content), Gold(most * 11));
    assert_eq!(
        plan_take(&p, &gold(i32::MAX), &content, Timestamp::UNIX_EPOCH).err(),
        Some(LootRefusal::GoldCap)
    );
}

#[test]
fn a_kill_of_a_player_gives_the_event_and_the_title_beside_the_premium() {
    let duel = |event: u16, points: i32, premium: bool| {
        let (mut w, p) = world_50();
        let victim = w.add_player(2, 250.0);
        w.instance.player_mut(victim).unwrap().loyalty = 100;
        // The event's rate comes from a running bonus event: the apply phase refreshes every player's area rates
        // first (R-ARCH-2, BATCH18-G), so a rate set by hand would not last until the kill.
        if event > 0 {
            run(&mut w, &[(BonusKind::BattlePoints, event, 600)]);
        }
        assert_eq!(
            w.instance
                .player(p)
                .unwrap()
                .player
                .area_rates
                .battle_points,
            event,
            "vacuum guard: the event's rate"
        );
        let killer = w.instance.player_mut(p).unwrap();
        killer.external = title(EExternalBonusTypes::BattlePoint, points, false);
        if premium {
            killer.premiums = active(BATTLE, NOW_S);
        }
        w.apply(vec![Effect::Kill {
            unit: UnitRef::Player(victim),
            killer: Some(UnitRef::Player(p)),
        }]);
        let of = |id| w.instance.player(id).unwrap().player.loyalty;
        (of(p), of(victim))
    };
    // Dorion's reward: 50 to the killer, −50 to the victim, whose loss nothing raises.
    assert_eq!(duel(0, 0, false), (50, 50));
    assert_eq!(duel(100, 0, false), (100, 50));
    assert_eq!(duel(100, 2, true), (100 + 20 + 2, 50));
}

/// A fixed amount is no gain of a fight: the refund of a revive, a quest or a game master's gift.
#[test]
fn a_fixed_amount_of_experience_is_not_raised() {
    let (mut w, p) = world_50();
    run(&mut w, &[(BonusKind::Experience, 100, 600)]);
    w.apply(vec![Effect::GainExp {
        player: p,
        amount: Exp(500),
        reason: ro_protocol::enums::EExpChangeProcessTye::Skill,
    }]);
    assert_eq!(exp(&w, p), 500);
}

async fn lines(w: &mut Wire) -> Vec<String> {
    w.h.tcp
        .drain()
        .await
        .into_iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => {
                Some(line.log_text.to_str().unwrap().to_owned())
            }
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_player_reads_the_start_and_the_end_once() {
    let mut w = wire().await;
    let ends = w.h.clock.now() + Duration::from_secs(60);
    w.h.input(InstanceInput::Bonuses(BonusUpdate {
        generation: 1,
        running: vec![RunningBonus {
            kind: BonusKind::Experience,
            percent: 100,
            scope: RunScope::SERVER,
            ends,
        }],
    }));
    w.h.ack();
    w.h.ack();
    assert_eq!(
        lines(&mut w).await,
        ["Bonus event: +100% experience, 1 min left."]
    );
    w.h.clock.advance(Duration::from_secs(60));
    w.h.ack();
    w.h.ack();
    assert_eq!(
        lines(&mut w).await,
        ["The experience bonus event has ended."]
    );
}

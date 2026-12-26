//! The scenarios with few players (Phase 8 Task 8): the simulated players are real enough to cost
//! something, and a run can be repeated. Scope `full`: together they take minutes in a debug build.

#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

use ro_bench::report::{Report, ZoneReport};
use ro_bench::scenario::{Rates, Scenario};
use ro_bench::{Options, run};
use std::time::Duration;

fn options(scenario: &str, players: usize, ticks: u64) -> Options {
    Options {
        scenario: Scenario::named(scenario).expect("a scenario"),
        players,
        instances: 1,
        ticks,
        seed: 7,
        rates: Rates::DEFAULT,
        label: "test".to_owned(),
        // Never reached: a run that stops early would measure other ticks.
        time_limit: Duration::from_secs(3_600),
    }
}

fn simulate(options: &Options) -> Report {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(run(options))
        .unwrap()
}

fn only_zone(report: &Report) -> &ZoneReport {
    assert_eq!(report.zones.len(), 1);
    &report.zones[0]
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn a_scenario_reports_as_many_ticks_as_it_ran() {
    let report = simulate(&options("crowd", 20, 90));
    let zone = only_zone(&report);
    assert_eq!(zone.ticks, 90);
    assert!(!report.stopped_early);
    // Every part of the tick was marked in it, and none is longer than the whole.
    assert_eq!(zone.parts.len(), ro_game::instance::TickPart::ALL.len());
    assert!(zone.parts.values().all(|p| p.max_ns <= zone.tick.max_ns));
    assert!(zone.tick.p50_ns > 0);
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn the_same_seed_gives_the_same_bytes() {
    let first = simulate(&options("combat", 20, 90));
    let second = simulate(&options("combat", 20, 90));
    let other = simulate(&Options {
        seed: 8,
        ..options("combat", 20, 90)
    });
    let hash = |report: &Report| only_zone(report).output_hash;
    assert_eq!(hash(&first), hash(&second));
    // Vacuum guard: the hash does tell two runs apart.
    assert_ne!(hash(&first), hash(&other));
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn every_simulated_player_receives_output() {
    for scenario in ["crowd", "spread", "combat"] {
        let report = simulate(&options(scenario, 20, 90));
        let zone = only_zone(&report);
        assert_eq!(zone.happened.players, 20, "{scenario}");
        assert_eq!(zone.happened.players_without_output, 0, "{scenario}");
        assert_eq!(zone.happened.closed_connections, 0, "{scenario}");
        assert_eq!(zone.happened.refused_inputs, 0, "{scenario}");
        assert!(zone.bytes_per_player_per_s > 0, "{scenario}");
    }
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn the_reliable_window_never_stalls() {
    let report = simulate(&options("combat", 40, 300));
    let zone = only_zone(&report);
    assert_eq!(zone.happened.reliable_stalls, 0);
    // Vacuum guard: there were packets to acknowledge.
    assert!(zone.datagrams > 0 && zone.peaks.packets_in_flight > 0);
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn a_crowd_sees_its_neighbours_and_hears_their_steps() {
    let report = simulate(&options("crowd", 20, 300));
    let zone = only_zone(&report);
    // Of 19 others and 47 placed NPCs in a disc of 80 m, seen 80 m far.
    assert!(zone.happened.mean_visible > 0, "{:?}", zone.happened);
    // Ten walkers, five states a second for ten seconds, each told to all that see its sender.
    let sent = zone.requests["tcp:0x02:position_smoothsync_state"].count;
    assert_eq!(sent, 500);
    let heard = zone.tcp["tcp:0x02:position_smoothsync_broadcast"].messages;
    assert!(heard > sent, "{sent} states, {heard} broadcasts");
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn a_war_hurts_and_a_field_gives_loot() {
    let war = simulate(&options("combat", 20, 300));
    assert!(only_zone(&war).happened.hurt_players > 0);
    assert_eq!(only_zone(&war).happened.dead_players, 0);
    let field = simulate(&options("spread", 5, 600));
    let zone = only_zone(&field);
    assert!(zone.happened.item_transactions > 0, "{:?}", zone.happened);
    assert!(zone.happened.monsters > 0, "{:?}", zone.happened);
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn a_join_storm_lets_everybody_in() {
    // 300 ticks are its ten seconds; the rest lets the last ones finish.
    let report = simulate(&options("join_storm", 60, 330));
    let zone = only_zone(&report);
    assert_eq!(zone.happened.players, 60);
    assert_eq!(zone.requests["player join"].count, 60);
    assert_eq!(zone.requests["udp attach"].count, 60);
    assert_eq!(zone.happened.players_without_output, 0);
}

#[test]
#[ignore = "full: simulated players in a debug build"]
fn each_zone_of_a_mixed_run_is_reported_for_itself() {
    let report = simulate(&options("mixed", 10, 60));
    let names: Vec<&str> = report.zones.iter().map(|z| z.zone.as_str()).collect();
    assert_eq!(names, ["town", "field", "war"]);
    assert!(report.zones.iter().all(|z| z.ticks == 60));
}

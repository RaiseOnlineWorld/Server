//! The player helper (plan Phase 4 Task 33): the official answers written again byte for byte, and the
//! rules of its time.
//!
//! `phase3/official/player-helper.jsonl` (`ro-pcap convert-player-helper`): the 20 `ClinetGetStatus`
//! fields and the four s2c 0x83 records of three official sessions, two states of a character: never
//! used, and 338 Magic Puppet minutes, 117 free minutes and 205 seconds used in a period of 2024. Each
//! state is given to the server's own type, whose records must be the captured bytes.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::path::Path;
use std::time::{Duration, Instant};

use ro_bitstream::{BitReader, BitWriter};
use ro_db::{AccountPremium, CharacterHelper, CharacterHelperSave, HelperCharge};
use ro_game::game_day::DAILY_RESET_MINUTE_UTC;
use ro_game::helper::item::time_of;
use ro_game::helper::{
    HelperRefusal, HelperRun, HelperTime, MAGIC_PUPPET_DAILY_S, POWER_UP_DAILY_S, free_time_s,
    period_start, premium_allows,
};
use ro_game::premium::Premiums;
use ro_net_ue::rpc::{class_info, read_field_header, write_rpc};
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::enums::FmmoPlayerHelperStartMode as Mode;
use ro_protocol::rep::RepContext;
use ro_protocol::rpcs::character_helper_component_c::ClinetGetStatusParams;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, Dir, EncodeError, TcpMessage, constants, decode_tcp, facts};
use ro_util::ItemId;

const COMPONENT: &str = "CharacterHelperComponent_C";
const HOUR: u32 = 3600;
const DAY_MS: i64 = 86_400_000;
/// The daily reset of the committed settings.
const RESET: u16 = DAILY_RESET_MINUTE_UTC;
/// 2026-12-22 18:59:59.999 UTC, the last instant of a period (22:00 at UTC+3, K219 (5)).
const PERIOD_END_MS: i64 = 1_797_965_999_999;

struct NoRefs;

impl RepContext for NoRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// The state the captures show for the character that used the helper on 12 June 2024, its period
/// started at `started_ms`.
fn used(started_ms: i64) -> HelperTime {
    HelperTime::from_stored(&CharacterHelper {
        magic_puppet_bought_s: 338 * 60,
        power_up_bought_s: 0,
        spent: CharacterHelperSave {
            period_started_at: Some(jiff::Timestamp::from_millisecond(started_ms).unwrap()),
            // 120 free minutes less the 205 seconds used.
            free_left_s: 120 * 60 - 205,
            used_today_s: 205,
            ..CharacterHelperSave::default()
        },
    })
}

// covers: tcp:0x83:player_helper_start_result rpc:CharacterHelperComponent_C.ClinetGetStatus
#[test]
fn the_official_answers_are_written_as_captured() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    let fx = load_fixture_from(&dir, "official", "player-helper").unwrap();
    let (mut never_used, mut used_before, mut results) = (0, 0, 0);
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let captured = hex::decode(record["hex"].as_str().unwrap()).unwrap();
        let bits = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
        if record["record"] == "ClinetGetStatus" {
            let mut r = BitReader::new(&captured, bits);
            read_field_header(&mut r, class_info(COMPONENT).unwrap()).unwrap();
            let status = ClinetGetStatusParams::decode(&mut r).unwrap();
            // The start of the period is the one value read from the record: 22:00:00.877 at UTC+3.
            let local = |ticks: i64| {
                (ticks - facts::UDP_DATE_TIME_UNIX_EPOCH_TICKS) / facts::UDP_DATE_TIME_TICKS_PER_MS
            };
            let time = match status.detay.unwrap().free_begin.ticks {
                0 => HelperTime::default(),
                ticks => used(local(ticks) - 3 * 3_600_000),
            };
            never_used += usize::from(time == HelperTime::default());
            used_before += usize::from(time != HelperTime::default());
            let mut w = BitWriter::new();
            let ours = time.status(None);
            write_rpc(&ours, class_info(COMPONENT).unwrap(), &mut NoRefs, &mut w).unwrap();
            assert_eq!(w.num_bits(), bits, "{source}");
            assert_eq!(w.finish(false), captured, "{source}");
        } else {
            let Ok(TcpMessage::PlayerHelperStartResult(result)) = decode_tcp(Dir::S2C, &captured)
            else {
                panic!("{source}: no start result");
            };
            // 2024-06-12 22:00:00 at UTC+3.
            let time = match result.helper_total_minutes {
                0 => HelperTime::default(),
                _ => used(1_718_218_800_000),
            };
            let ours = time.start_result(None, HelperRefusal::NoPremium.text());
            let mut out = Vec::new();
            TcpMessage::PlayerHelperStartResult(ours)
                .encode(&mut out)
                .unwrap();
            assert_eq!(out, captured, "{source}");
            assert_eq!(
                record["frame_kind"],
                constants::TCP_FRAME_TYPE_PLAYER_HELPER_START_RESULT,
                "{source}"
            );
            results += 1;
        }
    }
    assert_non_vacuous(fx.records.len(), &fx);
    assert!(never_used > 0 && used_before > 0, "both states");
    assert_eq!(results, 4);
}

fn bought(magic_puppet_s: i64, power_up_s: i64) -> HelperTime {
    HelperTime::from_stored(&CharacterHelper {
        magic_puppet_bought_s: magic_puppet_s,
        power_up_bought_s: power_up_s,
        ..CharacterHelper::default()
    })
}

#[test]
fn a_period_starts_at_22_00_server_time_and_gives_the_free_time_once() {
    let start = period_start(PERIOD_END_MS, RESET);
    assert_eq!(start, PERIOD_END_MS + 1 - DAY_MS);
    assert_eq!(period_start(PERIOD_END_MS + 1, RESET), PERIOD_END_MS + 1);
    let mut time = HelperTime::default();
    time.enter_period(PERIOD_END_MS, 100, RESET);
    assert_eq!((time.period_start_ms, time.free_left_s), (Some(start), 100));
    assert_eq!(time.magic_puppet_day_left_s, 18 * HOUR);
    assert_eq!(time.power_up_day_left_s, 6 * HOUR);
    time.spend(40);
    // The same period again, and a clock that went back: nothing is given.
    for now in [PERIOD_END_MS, PERIOD_END_MS - 3 * DAY_MS] {
        time.enter_period(now, 100, RESET);
        assert_eq!((time.free_left_s, time.used_today_s), (60, 40));
    }
    time.enter_period(PERIOD_END_MS + 1, 100, RESET);
    assert_eq!((time.free_left_s, time.used_today_s), (100, 0));
}

/// The reset moved from 22:00 UTC to 22:00 at UTC+3 (K219 (5)). A period saved with the old hour keeps its
/// numbers up to the next reset, which is entered once; the bought time never changes.
#[test]
fn a_period_saved_with_the_old_hour_neither_gains_nor_loses_time() {
    let new_start = period_start(PERIOD_END_MS, RESET);
    let stored = |started_ms: i64| {
        HelperTime::from_stored(&CharacterHelper {
            magic_puppet_bought_s: 25_200,
            power_up_bought_s: 0,
            spent: CharacterHelperSave {
                period_started_at: Some(jiff::Timestamp::from_millisecond(started_ms).unwrap()),
                magic_puppet_used_s: 200,
                free_left_s: 50,
                magic_puppet_day_left_s: 60,
                used_today_s: 7_350,
                ..CharacterHelperSave::default()
            },
        })
    };
    // Started at the old hour, three hours into the present period.
    let old_start = new_start + 3 * 3_600_000;
    let mut time = stored(old_start);
    for now in [old_start + 1, PERIOD_END_MS] {
        time.enter_period(now, 0, RESET);
        assert_eq!(time, stored(old_start), "nothing to save");
    }
    let reset = |time: &HelperTime| {
        (
            time.free_left_s,
            time.used_today_s,
            time.magic_puppet_day_left_s,
            time.magic_puppet.left_s(),
        )
    };
    time.enter_period(PERIOD_END_MS + 1, 0, RESET);
    assert_eq!(reset(&time), (0, 0, MAGIC_PUPPET_DAILY_S, 25_000));
    // Started the day before: the reset is due now, and the old hour gives no second one.
    let mut time = stored(old_start - DAY_MS);
    time.enter_period(new_start + 1, 0, RESET);
    time.spend(100);
    let after = time;
    time.enter_period(old_start + 1, 0, RESET);
    assert_eq!(time, after);
    assert_eq!(reset(&time), (0, 100, MAGIC_PUPPET_DAILY_S - 100, 24_900));
}

/// A server clock that ran a week ahead gave that day its free time. Corrected, it blocks nothing for a
/// week, and it gives nothing a second time.
#[test]
fn a_period_more_than_a_day_ahead_becomes_the_current_one() {
    let mut time = HelperTime::default();
    time.enter_period(PERIOD_END_MS + 7 * DAY_MS, 100, RESET);
    time.spend(40);
    time.enter_period(PERIOD_END_MS, 100, RESET);
    assert_eq!(
        time.period_start_ms,
        Some(period_start(PERIOD_END_MS, RESET))
    );
    assert_eq!((time.free_left_s, time.used_today_s), (60, 40));
    time.enter_period(PERIOD_END_MS + 1, 100, RESET);
    assert_eq!((time.free_left_s, time.used_today_s), (100, 0));
    // One day ahead is a clock that crossed the reset and went back: it waits, so the reset it crosses
    // again gives nothing more.
    time.spend(40);
    time.enter_period(PERIOD_END_MS, 100, RESET);
    time.enter_period(PERIOD_END_MS + 1, 100, RESET);
    assert_eq!((time.free_left_s, time.used_today_s), (60, 40));
}

#[test]
fn free_time_runs_first_then_magic_puppet_then_power_up() {
    let mut time = bought(30, 20);
    time.enter_period(PERIOD_END_MS, 10, RESET);
    assert_eq!(time.mode(), Some(Mode::FreeMode));
    time.spend(15);
    assert_eq!(time.mode(), Some(Mode::PremiumMode));
    assert_eq!(
        (
            time.free_left_s,
            time.magic_puppet.left_s(),
            time.power_up.left_s()
        ),
        (0, 25, 20)
    );
    time.spend(30);
    assert_eq!(
        (time.magic_puppet.left_s(), time.power_up.left_s()),
        (0, 15)
    );
    // More than is left: what was used never passes what was bought.
    time.spend(1_000);
    assert_eq!(time.mode(), None);
    assert_eq!(time.used_today_s, 60);
    let save = time.save().unwrap();
    assert_eq!((save.magic_puppet_used_s, save.power_up_used_s), (30, 20));
}

#[test]
fn bought_time_stops_at_its_daily_limit_and_goes_on_the_next_day() {
    let more = i64::from(MAGIC_PUPPET_DAILY_S) + 50;
    let mut time = bought(more, 0);
    time.enter_period(PERIOD_END_MS, 0, RESET);
    time.spend(MAGIC_PUPPET_DAILY_S + 10);
    assert_eq!((time.mode(), time.magic_puppet.left_s()), (None, 50));
    time.enter_period(PERIOD_END_MS + 1, 0, RESET);
    assert_eq!(time.mode(), Some(Mode::PremiumMode));
    let mut time = bought(0, i64::from(POWER_UP_DAILY_S) + 7);
    time.enter_period(PERIOD_END_MS, 0, RESET);
    time.spend(u32::MAX);
    assert_eq!((time.mode(), time.power_up.left_s()), (None, 7));
}

#[test]
fn a_save_carries_the_used_time_only_once_it_changed_and_never_the_bought() {
    let mut time = bought(100, 0);
    assert_eq!(time.save(), None, "nothing changed");
    time.charge(HelperCharge {
        magic_puppet_s: 50,
        power_up_s: 0,
    });
    assert_eq!(time.magic_puppet.left_s(), 150);
    assert_eq!(
        time.save(),
        None,
        "the item transaction wrote what was bought"
    );
    time.enter_period(PERIOD_END_MS, 0, RESET);
    time.spend(30);
    assert_eq!(time.save().unwrap().magic_puppet_used_s, 30);
    assert!(time.save().is_some(), "every later save carries it");
}

#[test]
fn an_item_adds_the_hours_of_its_row() {
    const PUPPET: ItemId = ItemId(810_413_000);
    const POWER_UP: ItemId = ItemId(810_411_000);
    let hours = |n: i64| n * 3600;
    let puppet = time_of(PUPPET, 7).unwrap();
    assert_eq!((puppet.magic_puppet_s, puppet.power_up_s), (hours(7), 0));
    let power = time_of(POWER_UP, 3).unwrap();
    assert_eq!((power.magic_puppet_s, power.power_up_s), (0, hours(3)));
    assert_eq!(time_of(PUPPET, 0), None);
    assert_eq!(time_of(PUPPET, -1), None);
    assert_eq!(time_of(ItemId(810_412_000), 7), None);
    let mut time = HelperTime::default();
    time.charge(puppet);
    assert_eq!(time.total_minutes(), 7 * 60, "the balance shows 7 hours");
    let full = bought(i64::from(i32::MAX), 0);
    assert!(!full.has_room(puppet) && full.has_room(power));
}

#[test]
fn every_premium_but_elite_allows_the_helper_and_gives_the_free_time() {
    let content = common::content_builder(common::dorion())
        .with_premiums()
        .build()
        .unwrap();
    let with_time = common::content_builder(common::dorion())
        .with_premiums()
        .mechanic(ro_content::MechanicKey::HelperFreeDailyMinutes, "90")
        .build()
        .unwrap();
    let own = |kind: i16| {
        let row = AccountPremium {
            premium_type: kind,
            active_server: 0,
            expires_at: jiff::Timestamp::from_second(1_000).unwrap(),
            is_active: true,
        };
        Premiums::from_stored(&[row], 0, ro_game::server_number::ServerNumber::DEVELOPMENT)
    };
    assert!(!premium_allows(&Premiums::default()));
    assert_eq!(free_time_s(&Premiums::default(), &content), 0);
    assert!(!premium_allows(&own(1)));
    assert_eq!(free_time_s(&own(1), &content), 0);
    for kind in 2..=6 {
        assert!(premium_allows(&own(kind)), "{kind}");
        assert_eq!(free_time_s(&own(kind), &content), 0, "K219 (6): {kind}");
        assert_eq!(free_time_s(&own(kind), &with_time), 90 * 60, "{kind}");
    }
}

// Row P9-573 (P6-C12, G-P4-51): every premium row of the build holds 0 gift hours, so nothing reads one in
// play. A row with some gives them as the free time of each daily period, in place of the setting
// (`docs/data/tables/character_helper.md` rule 6), once a period, and the Elite row still gives none.
#[test]
fn a_premium_row_with_gift_hours_gives_them_once_a_period() {
    const GIFT_HOURS: u32 = 3;
    const ELITE: u8 = ro_protocol::enums::EPremiumType::ElitePremium as u8;
    const GIFTED: u8 = 2;
    const WITHOUT_GIFT: u8 = 3;
    let mut rows = ro_content::test_support::server_premiums();
    let mut gifted = 0;
    for (kind, row) in &mut rows {
        assert_eq!(
            row.daily_row_assistant_gift_hours, 0,
            "the build's row {}",
            kind.0
        );
        if kind.0 == ELITE || kind.0 == GIFTED {
            row.daily_row_assistant_gift_hours = GIFT_HOURS;
            gifted += 1;
        }
    }
    assert_eq!(gifted, 2, "the Elite row and one other carry the gift");
    let mut builder = common::content_builder(common::dorion())
        .mechanic(ro_content::MechanicKey::HelperFreeDailyMinutes, "90");
    for (kind, row) in rows {
        builder = builder.premium(kind, row);
    }
    for band in ro_content::test_support::server_premium_bands() {
        builder = builder.premium_band(band);
    }
    let content = builder.build().unwrap();
    let own = |kind: u8| {
        let row = AccountPremium {
            premium_type: i16::from(kind),
            active_server: 0,
            expires_at: jiff::Timestamp::from_second(1_000).unwrap(),
            is_active: true,
        };
        Premiums::from_stored(&[row], 0, ro_game::server_number::ServerNumber::DEVELOPMENT)
    };
    assert_eq!(free_time_s(&own(GIFTED), &content), GIFT_HOURS * HOUR);
    assert_eq!(
        free_time_s(&own(WITHOUT_GIFT), &content),
        90 * 60,
        "the setting"
    );
    assert_eq!(
        free_time_s(&own(ELITE), &content),
        0,
        "Elite allows no helper"
    );
    let free = free_time_s(&own(GIFTED), &content);
    let mut time = HelperTime::default();
    time.enter_period(PERIOD_END_MS, free, RESET);
    assert_eq!(time.free_left_s, GIFT_HOURS * HOUR);
    assert_eq!(time.mode(), Some(Mode::FreeMode));
    time.spend(HOUR);
    time.enter_period(PERIOD_END_MS, free, RESET);
    assert_eq!(time.free_left_s, (GIFT_HOURS - 1) * HOUR, "once a period");
    time.enter_period(PERIOD_END_MS + 1, free, RESET);
    assert_eq!(
        time.free_left_s,
        GIFT_HOURS * HOUR,
        "again in the next period"
    );
}

#[test]
fn a_run_counts_whole_seconds() {
    let start = Instant::now();
    let run = HelperRun {
        counted_until: start,
    };
    assert_eq!(run.due(start + Duration::from_millis(999)), 0);
    assert_eq!(run.due(start + Duration::from_millis(2_500)), 2);
}

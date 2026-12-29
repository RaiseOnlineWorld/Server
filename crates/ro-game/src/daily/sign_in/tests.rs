#![allow(clippy::unwrap_used, reason = "test code")]

use ro_content::sign_in::{SignInEventRow, SignInRewardRow, SignInRows};
use ro_content::{Item, ItemBase};
use ro_util::ItemId;

use super::*;

const EVENT: i32 = 1;
const SCROLL: ItemId = ItemId(800_051_000);

fn content(gifts: i16) -> Content {
    let item = Item {
        item_id: SCROLL,
        extension_number: 22,
        name: String::new(),
        kind: 255,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 10,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 0,
    };
    let rewards = (0..gifts).map(|index| SignInRewardRow {
        event: EVENT,
        index,
        item: SCROLL,
        count: 1,
        duration: 2,
        unused_expiry_minutes: Some(43_200),
    });
    ro_content::test_support::ContentBuilder::new(ro_util::ClientBuild::new("2026-12-04").unwrap())
        .item_base(ItemBase {
            item_base_id: SCROLL,
            extension_number: 22,
        })
        .item(item)
        .sign_ins(SignInRows {
            events: vec![SignInEventRow {
                event: EVENT,
                name: "Test".to_owned(),
                event_hash: 0,
                starts_at_s: None,
                completes_at_s: None,
                is_enabled: true,
            }],
            rewards: rewards.collect(),
        })
        .build()
        .unwrap()
}

/// 2026-12-22 21:00 Turkish time, an hour before the old daily reset, plus `hours`.
fn at(hours: i64) -> Timestamp {
    let start: Timestamp = "2026-12-22T18:00:00Z".parse().unwrap();
    start
        .checked_add(SignedDuration::from_hours(hours))
        .unwrap()
}

/// `claimed_count` gifts received, the last one at `at(hours)`.
fn held(claimed_count: i16, hours: i64) -> AccountSignIn {
    AccountSignIn {
        event: EVENT,
        claimed_count,
        last_claimed_day: game_day(at(hours), DAILY_RESET_MINUTE_UTC).0,
        last_claimed_at: at(hours),
    }
}

/// What a claim of `reward` at `at(hours)` comes to: the index taken, or the code.
fn claimed(held: Option<AccountSignIn>, reward: i32, hours: i64) -> Result<i16, u8> {
    let content = content(28);
    let event = content.sign_ins.running(0).unwrap();
    judge(event, held.as_ref(), reward, at(hours))
        .map(|(claim, _)| claim.reward_index)
        .map_err(|refusal| u8::from(refusal.code()))
}

#[test]
fn reward_id_zero_is_day_one() {
    assert_eq!(claimed(None, 0, 0), Ok(0));
    assert_eq!(claimed(None, 1, 0), Err(102));
}

#[test]
fn a_claim_keeps_the_game_day_for_the_record() {
    let content = content(28);
    let event = content.sign_ins.running(0).unwrap();
    let (claim, _) = judge(event, None, 0, at(0)).unwrap();
    assert_eq!(claim.day, game_day(at(0), DAILY_RESET_MINUTE_UTC).0);
}

#[test]
fn claim_twice_gives_106() {
    assert_eq!(claimed(Some(held(1, 0)), 0, 0), Err(106));
    assert_eq!(claimed(Some(held(1, 0)), 0, 30), Err(106), "a day later");
}

/// K303 (2): the next gift opens 24 hours after the last claim; the reset hour (22:00) opens nothing.
#[test]
fn next_gift_before_a_full_day_gives_103() {
    for hours in [0, 2, 23] {
        assert_eq!(claimed(Some(held(1, 0)), 1, hours), Err(103), "{hours} h");
    }
    assert_eq!(claimed(Some(held(1, 0)), 1, 24), Ok(1));
}

#[test]
fn an_index_outside_the_list_or_after_the_next_gift_gives_102() {
    for reward in [2, 27, 28, i32::MAX, -1, i32::MIN] {
        assert_eq!(claimed(Some(held(1, 0)), reward, 25), Err(102), "{reward}");
    }
}

#[test]
fn missed_days_keep_the_place() {
    assert_eq!(claimed(Some(held(5, 0)), 5, 72), Ok(5));
}

#[test]
fn ten_missed_days_still_give_one_gift() {
    assert_eq!(claimed(Some(held(5, 0)), 5, 240), Ok(5));
    assert_eq!(claimed(Some(held(6, 240)), 6, 240), Err(103));
}

#[test]
fn after_the_last_gift_nothing_more_comes() {
    assert_eq!(claimed(Some(held(27, 0)), 27, 24), Ok(27));
    assert_eq!(claimed(Some(held(28, 24)), 27, 48), Err(106));
    assert_eq!(claimed(Some(held(28, 24)), 28, 48), Err(102));
}

#[test]
fn a_clock_step_back_opens_nothing() {
    for hours in [100, 99, 0, -1_000] {
        assert_eq!(claimed(Some(held(1, 100)), 1, hours), Err(103), "{hours}");
    }
}

fn flags(held: Option<AccountSignIn>, hours: i64) -> (i32, i64, Vec<u8>) {
    let content = content(4);
    let event = content.sign_ins.running(0).unwrap();
    let info = details(event, held.as_ref(), at(hours), ServerZone::default())
        .sequential_reward_info
        .unwrap();
    let flags = info.reward_details.iter().map(|d| u8::from(d.status_flag));
    (
        info.daily_reward_index,
        info.last_daily_reward_time,
        flags.collect(),
    )
}

#[test]
fn index_counts_received_gifts() {
    let claimed_at = ticks(at(0), ServerZone::default());
    assert_eq!(flags(None, 0), (0, 0, vec![1, 0, 0, 0]));
    assert_eq!(
        flags(Some(held(2, 0)), 23),
        (2, claimed_at, vec![2, 2, 0, 0]),
        "the last gift is not a day old"
    );
    assert_eq!(
        flags(Some(held(2, 0)), 24),
        (2, claimed_at, vec![2, 2, 1, 0])
    );
    assert_eq!(
        flags(Some(held(4, 0)), 24),
        (4, claimed_at, vec![2, 2, 2, 2]),
        "the list is finished"
    );
}

#[test]
fn every_refusal_has_the_code_of_the_client() {
    use SignInRefusal as R;
    let codes = [
        R::NoEvent,
        R::WrongIndex(5),
        R::TooEarly,
        R::Busy,
        R::NoRoom,
        R::AlreadyTaken,
        R::Failed,
        R::TooOften,
    ]
    .map(|refusal| u8::from(refusal.code()));
    assert_eq!(codes, [101, 102, 103, 104, 105, 106, 109, 110]);
}

#[test]
fn a_committed_gift_moves_the_place_of_its_event_only() {
    let gift = |event, reward_index, hours| SignInGift {
        claim: SignInClaim {
            event,
            reward_index,
            day: game_day(at(hours), DAILY_RESET_MINUTE_UTC).0,
        },
        at: at(hours),
    };
    let mut places = SignIns::from_stored(&[held(3, 0)]);
    places.take(&gift(EVENT, 3, 24));
    places.take(&gift(2, 0, 24));
    assert_eq!(places.of(EVENT), Some(&held(4, 24)));
    assert_eq!(places.of(2).map(|p| p.claimed_count), Some(1));
    // One that does not fit changes nothing.
    places.take(&gift(EVENT, 3, 48));
    assert_eq!(places.of(EVENT), Some(&held(4, 24)));
}

#[test]
fn a_flood_of_claims_is_told_once_and_judged_twice_a_second() {
    let (mut pace, start) = (SignInPace::default(), Instant::now());
    let mut claim = |ms| pace.claim(start + Duration::from_millis(ms));
    assert_eq!(claim(0), ClaimPace::Judge);
    assert_eq!(claim(0), ClaimPace::TellTooOften);
    assert_eq!(claim(499), ClaimPace::Drop);
    assert_eq!(claim(500), ClaimPace::Judge);
    assert_eq!(claim(501), ClaimPace::TellTooOften);
}

#[test]
fn the_server_sends_the_list_of_a_fresh_entry_once_if_nobody_asked() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    // From another zone: never.
    let mut pace = SignInPace::default();
    assert!(!pace.is_due(at(0), true));
    assert!(!pace.is_due(at(60_000), true));
    // Loading the level does not count.
    let mut pace = SignInPace::default();
    pace.entered_fresh();
    assert!(!pace.is_due(at(0), false));
    assert!(!pace.is_due(at(60_000), true));
    assert!(!pace.is_due(at(64_999), true));
    assert!(pace.is_due(at(65_000), true));
    assert!(!pace.is_due(at(65_001), true));
    assert!(!pace.is_due(at(600_000), true));
    // The client asked in time.
    let mut pace = SignInPace::default();
    pace.entered_fresh();
    assert!(!pace.is_due(at(0), true));
    assert!(pace.may_show(at(1_000)));
    assert!(!pace.is_due(at(5_000), true));
}

/// P9-275 (forum F 19233: "Obtained last : 02/02/2024 - 04:14:41 [UTC +3]"): the last claim travels as the
/// server's wall clock, three hours ahead of UTC on the official server.
#[test]
fn the_last_claim_is_told_in_the_servers_zone() {
    let utc = ServerZone::from_hours(0).unwrap();
    let three_hours_ticks = 3 * 3_600 * 1_000 * facts::UDP_DATE_TIME_TICKS_PER_MS;
    assert_eq!(
        ticks(at(5), ServerZone::default()) - ticks(at(5), utc),
        three_hours_ticks
    );
    let content = content(4);
    let event = content.sign_ins.running(0).unwrap();
    let told = details(event, Some(&held(2, 0)), at(1), ServerZone::default())
        .sequential_reward_info
        .unwrap()
        .last_daily_reward_time;
    assert_eq!(told, ticks(at(0), utc) + three_hours_ticks);
}

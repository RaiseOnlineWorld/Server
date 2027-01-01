#![allow(clippy::unwrap_used)]

use std::num::{NonZeroU8, NonZeroU64};

use ro_content::Content;
use ro_content::event::dungeon::{DungeonDifficultyRow, DungeonRow, DungeonRows};
use ro_content::test_support::ContentBuilder;
use ro_util::{ClientBuild, ZoneId};

use super::*;

const KALEB: ZoneId = ZoneId(9000);
const TODAY: GameDay = GameDay(20_809);
const YESTERDAY: GameDay = GameDay(20_808);
const KEY: i32 = 700_000_001;

/// Alone, or as a group of up to eight; levels 80 to 85; the second difficulty is not active.
fn content() -> Content {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .dungeons(DungeonRows {
            dungeons: vec![DungeonRow {
                zone: KALEB,
                title: "A dungeon".to_owned(),
                maximum_players: [1, 8, 0, 0],
            }],
            difficulties: [(0, "80-85"), (1, "NOT ACTIVE")]
                .map(|(difficulty, range)| DungeonDifficultyRow {
                    zone: KALEB,
                    difficulty,
                    level_range: range.to_owned(),
                })
                .to_vec(),
            features: Vec::new(),
            monsters: Vec::new(),
            waves: Vec::new(),
        })
        .build()
        .unwrap()
}

fn once_a_day(minimum_players: u8) -> DungeonConfig {
    DungeonConfig {
        entry: DungeonEntryRule::Daily(NonZeroU8::new(1).unwrap()),
        minimum_players: NonZeroU8::new(minimum_players).unwrap(),
    }
}

fn with_key(item_id: Option<i32>) -> DungeonConfig {
    DungeonConfig {
        entry: DungeonEntryRule::Key {
            item_id,
            price_gold: NonZeroU64::new(10_000_000),
        },
        minimum_players: NonZeroU8::MIN,
    }
}

fn member(id: i64) -> EntryMember {
    EntryMember {
        character: CharacterId(id),
        account: AccountId(1000 + id),
        is_online: true,
        level: 80,
        is_alive: true,
        is_trading: false,
        is_in_duel: false,
        is_in_room: false,
        is_registered: false,
        is_punished: false,
        has_premium: true,
        entries: EntryCount(None),
        keys: 0,
    }
}

fn facts(config: DungeonConfig, members: &[EntryMember]) -> EntryFacts<'_> {
    EntryFacts {
        kind: EDungeonType::Group,
        is_enabled: true,
        config,
        members,
        today: TODAY,
        renewal: Renewal::NeedsPremium,
    }
}

fn check(difficulty: u8, facts: &EntryFacts<'_>) -> Result<EntryCost, DungeonRefusal> {
    let content = content();
    check_entry(content.dungeons.dungeon(KALEB), difficulty, facts)
}

fn count(day: GameDay, count: u32) -> EntryCount {
    EntryCount(Some(DayCount { day, count }))
}

#[test]
fn a_group_that_fits_enters() {
    let group: Vec<EntryMember> = (1..=8).map(member).collect();
    assert_eq!(
        check(0, &facts(once_a_day(8), &group)),
        Ok(EntryCost::DailyEntry { limit: 1 })
    );
}

#[test]
fn what_the_group_lacks_is_named() {
    let group: Vec<EntryMember> = (1..=9).map(member).collect();
    let eight = facts(once_a_day(8), &group[..8]);
    assert_eq!(check_entry(None, 0, &eight), Err(DungeonRefusal::Closed));
    let mut off = eight.clone();
    off.is_enabled = false;
    assert_eq!(check(0, &off), Err(DungeonRefusal::Closed));
    assert_eq!(check(1, &eight), Err(DungeonRefusal::Difficulty));
    assert_eq!(check(2, &eight), Err(DungeonRefusal::Difficulty));
    assert_eq!(
        check(0, &facts(once_a_day(8), &group)),
        Err(DungeonRefusal::TooMany(8))
    );
    assert_eq!(
        check(0, &facts(once_a_day(8), &group[..7])),
        Err(DungeonRefusal::TooFew(8))
    );
    assert_eq!(
        check(0, &facts(once_a_day(1), &[])),
        Err(DungeonRefusal::TooFew(1))
    );
    let mut clan = eight;
    clan.kind = EDungeonType::Clan;
    assert_eq!(check(0, &clan), Err(DungeonRefusal::Kind));
}

#[test]
fn a_member_that_cannot_enter_is_named() {
    type Change = fn(&mut EntryMember);
    let cases: [(Change, EntryRefusal); 11] = [
        (|m| m.is_online = false, EntryRefusal::Offline),
        (|m| m.is_punished = true, EntryRefusal::Punished),
        (|m| m.level = 79, EntryRefusal::Level),
        (|m| m.level = 86, EntryRefusal::Level),
        (|m| m.is_alive = false, EntryRefusal::Dead),
        (|m| m.is_trading = true, EntryRefusal::Trading),
        (|m| m.is_in_duel = true, EntryRefusal::Duel),
        (|m| m.is_in_room = true, EntryRefusal::Room),
        (|m| m.is_registered = true, EntryRefusal::Registered),
        (|m| m.entries = count(TODAY, 1), EntryRefusal::NoEntries),
        // A second character of the account of the first member.
        (|m| m.account = AccountId(1001), EntryRefusal::NoEntries),
    ];
    for (change, why) in cases {
        let mut second = member(2);
        change(&mut second);
        assert_eq!(
            check(0, &facts(once_a_day(1), &[member(1), second])),
            Err(DungeonRefusal::Member {
                character: CharacterId(2),
                why
            })
        );
    }
}

/// WP-2.7: the clan boss takes only characters whose account has a premium (official: one entry a day with a premium,
/// F 17971 edited 2025-10-09); a group dungeon does not ask for one.
#[test]
fn the_clan_boss_needs_a_premium() {
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .dungeons(DungeonRows {
            dungeons: vec![DungeonRow {
                zone: KALEB,
                title: "A clan dungeon".to_owned(),
                maximum_players: [0, 8, 50, 0],
            }],
            difficulties: vec![DungeonDifficultyRow {
                zone: KALEB,
                difficulty: 0,
                level_range: "80-85".to_owned(),
            }],
            features: Vec::new(),
            monsters: Vec::new(),
            waves: Vec::new(),
        })
        .build()
        .unwrap();
    let dungeon = content.dungeons.dungeon(KALEB);
    let mut without = member(1);
    without.has_premium = false;
    // The first entry of an account would need no premium elsewhere (`no_premium_keeps_the_old_count`).
    without.entries = EntryCount(None);
    let mut clan = facts(once_a_day(1), std::slice::from_ref(&without));
    clan.kind = EDungeonType::Clan;
    assert_eq!(
        check_entry(dungeon, 0, &clan),
        Err(DungeonRefusal::Member {
            character: CharacterId(1),
            why: EntryRefusal::NoPremium
        })
    );
    let with = member(1);
    let mut paid = facts(once_a_day(1), std::slice::from_ref(&with));
    paid.kind = EDungeonType::Clan;
    assert_eq!(
        check_entry(dungeon, 0, &paid),
        Ok(EntryCost::DailyEntry { limit: 1 })
    );
    let group = facts(once_a_day(1), std::slice::from_ref(&without));
    assert_eq!(
        check_entry(dungeon, 0, &group),
        Ok(EntryCost::DailyEntry { limit: 1 })
    );
}

#[test]
fn no_key_no_entry() {
    let mut holder = member(1);
    holder.keys = 1;
    let known = with_key(Some(KEY));
    assert_eq!(
        check(0, &facts(known, &[holder])),
        Ok(EntryCost::Key(ItemId(KEY)))
    );
    assert_eq!(
        check(0, &facts(known, &[holder, member(2)])),
        Err(DungeonRefusal::Member {
            character: CharacterId(2),
            why: EntryRefusal::NoKey
        })
    );
    // The number of the key is not known yet: closed to players.
    assert_eq!(
        check(0, &facts(with_key(None), &[holder])),
        Err(DungeonRefusal::KeyUnknown)
    );
}

#[test]
fn count_resets_at_the_dungeon_reset() {
    let used = count(YESTERDAY, 1);
    assert_eq!(used.used(YESTERDAY, true, Renewal::NeedsPremium), 1);
    assert_eq!(used.used(TODAY, true, Renewal::NeedsPremium), 0);
    assert_eq!(
        used.entered(TODAY, true, Renewal::NeedsPremium, 1),
        Some(DayCount {
            day: TODAY,
            count: 1
        })
    );
    assert_eq!(
        count(TODAY, 1).entered(TODAY, true, Renewal::Always, 1),
        None
    );
    // The clock stepped back over the reset.
    assert_eq!(
        count(TODAY, 1).entered(YESTERDAY, true, Renewal::Always, 1),
        None
    );
}

#[test]
fn no_premium_keeps_the_old_count() {
    let used = count(YESTERDAY, 1);
    assert_eq!(used.used(TODAY, false, Renewal::NeedsPremium), 1);
    assert_eq!(used.entered(TODAY, false, Renewal::NeedsPremium, 1), None);
    assert_eq!(used.used(TODAY, false, Renewal::Always), 0);
    // The first entry of an account needs no premium.
    assert_eq!(
        EntryCount(None).entered(TODAY, false, Renewal::NeedsPremium, 1),
        Some(DayCount {
            day: TODAY,
            count: 1
        })
    );
}

#[test]
fn unused_entry_lowers_the_count_of_the_same_day_only() {
    let charged = DayCount {
        day: YESTERDAY,
        count: 1,
    };
    assert_eq!(count(YESTERDAY, 1).returned(charged), count(YESTERDAY, 0));
    // Entered again after the reset: the old entry gives nothing back.
    assert_eq!(count(TODAY, 1).returned(charged), count(TODAY, 1));
    assert_eq!(count(YESTERDAY, 0).returned(charged), count(YESTERDAY, 0));
    assert_eq!(EntryCount(None).returned(charged), EntryCount(None));
}

#[test]
fn unknown_dungeon_answers_false_zero() {
    let twice = DungeonEntryRule::Daily(NonZeroU8::new(2).unwrap());
    let answer = |rule, used| RemainingEntries::of(rule, used).answer();
    assert_eq!(answer(None, 0), Some((false, 0)));
    assert_eq!(answer(Some(&twice), 0), Some((true, 2)));
    assert_eq!(answer(Some(&twice), 2), Some((true, 0)));
    // The operator lowered the limit after the entries were used.
    assert_eq!(answer(Some(&twice), 5), Some((true, 0)));
    assert_eq!(answer(Some(&with_key(None).entry), 0), None);
}

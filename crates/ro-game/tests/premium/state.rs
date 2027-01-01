//! The state of an account's premiums: what is loaded, the end of the active one (the port of
//! `HasActivePremium` `0x14568C440`), giving, taking away, what a save writes, the wire's values.

use ro_content::PremiumKind;
use ro_game::premium::{GiveError, Premiums};
use ro_game::server_zone::ServerZone;

use super::{BATTLE, CRAFT, FARM, XP, content, row};

/// The kinds of the entries, in the order the client gets them.
fn kinds(p: &Premiums) -> Vec<u8> {
    p.entries().iter().map(|e| e.kind.0).collect()
}

fn active_kind(p: &Premiums) -> Option<PremiumKind> {
    p.active().map(|e| e.kind)
}

#[test]
fn an_ended_premium_gives_its_place_to_the_next_one_that_works_here() {
    let mut p = Premiums::from_stored(
        &[
            row(FARM, 0, 100, true),
            // Only on another game server: never active here.
            row(XP, 2, 900, false),
            // Only on this one (number 1).
            row(BATTLE, 1, 300, false),
        ],
        0,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert!(!p.refresh(99), "its last second still counts");
    assert_eq!(active_kind(&p), Some(FARM));
    // `m_iPremiumTime <= now` ends it: the second it names is already past it.
    assert!(p.refresh(100));
    assert_eq!(active_kind(&p), Some(BATTLE));
    assert_eq!(p.active().unwrap().ends_at_s(), 300);
    assert!(!p.refresh(299));
    assert!(p.refresh(300));
    assert_eq!(active_kind(&p), None);
    assert!(!p.refresh(301), "no active premium: nothing to end");
    // The ended entries stay listed, so the positions the client holds stay right.
    assert_eq!(kinds(&p), [3, 4, 5]);
}

/// G-P4-55: the server a premium works on is the server's own number (`server_id`), which the boot hands to
/// every instance; no constant stands for it. The same account is loaded on server 1 and on server 2.
#[test]
fn a_premium_of_another_server_is_inactive_here() {
    use ro_game::premium::{SwitchCheck, check_switch};
    use ro_game::server_number::ServerNumber;
    use ro_protocol::enums::ESwitchPremiumResultCode as Code;
    let stored = [row(XP, 2, 900, true), row(BATTLE, 1, 900, false)];
    let on = |n| Premiums::from_stored(&stored, 0, ServerNumber::new(n).unwrap());
    let (one, two) = (on(1), on(2));
    // The marked XP is server 2's: on server 1 Battle takes its place, on server 2 it stays.
    assert_eq!(active_kind(&one), Some(BATTLE));
    assert_eq!(active_kind(&two), Some(XP));
    let (xp, battle) = (two.entries()[0], two.entries()[1]);
    assert_eq!((xp.kind, battle.kind), (XP, BATTLE), "the list's order");
    assert!(!one.works_here(&xp) && one.works_here(&battle));
    assert!(two.works_here(&xp) && !two.works_here(&battle));
    // A switch to the other server's entry is refused with its code on each server.
    let check = SwitchCheck {
        now_s: 0,
        now: std::time::Instant::now(),
        last_switch_at: None,
        cooldown: std::time::Duration::ZERO,
        busy: false,
    };
    assert_eq!(check_switch(&one, 0, check), Err(Code::InvalidServer));
    assert_eq!(check_switch(&two, 1, check), Err(Code::InvalidServer));
    // Vacuum guard: a premium of every server works on both, and a server whose number does not fit
    // `ActiveServer` (above 255) has only those.
    let everywhere = [row(FARM, 0, 900, true), row(XP, 1, 900, false)];
    for n in [1, 2, 256] {
        let p = Premiums::from_stored(&everywhere, 0, ServerNumber::new(n).unwrap());
        assert_eq!(active_kind(&p), Some(FARM), "server {n}");
        assert_eq!(p.works_here(&p.entries()[1]), n == 1, "server {n}");
    }
}

#[test]
fn a_premium_bought_while_away_is_active_only_when_no_unexpired_one_is() {
    let bought = row(BATTLE, 0, 900, false);
    let after = |stored: &[ro_db::AccountPremium]| {
        let p = Premiums::from_stored(
            stored,
            100,
            ro_game::server_number::ServerNumber::DEVELOPMENT,
        );
        (active_kind(&p), p.save().is_some())
    };
    // Whatever the earlier stay left: no row, no mark, the mark on an ended row, or an ended row
    // without it.
    for earlier in [
        vec![],
        vec![row(FARM, 0, 100, true)],
        vec![row(FARM, 0, 100, false)],
    ] {
        let stored = [earlier, vec![bought]].concat();
        assert_eq!(after(&stored), (Some(BATTLE), true), "{stored:?}");
    }
    // One second more and Farm still runs.
    assert_eq!(
        after(&[row(FARM, 0, 101, true), bought]),
        (Some(FARM), false)
    );
    // Only for another game server: not active here.
    assert_eq!(after(&[row(BATTLE, 2, 900, false)]), (None, false));
}

#[test]
fn the_entry_leaves_ended_premiums_out_and_replaces_an_ended_active_one() {
    let stored = [
        row(BATTLE, 0, 900, false),
        row(FARM, 0, 100, true),
        row(CRAFT, 0, 99, false),
    ];
    let p = Premiums::from_stored(
        &stored,
        100,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert_eq!(kinds(&p), [5], "sorted, without the ended ones");
    assert_eq!(active_kind(&p), Some(BATTLE));
    assert!(
        p.save().is_some(),
        "the new active premium is worth a write"
    );
    // Everything ended: none, and nothing to write.
    let p = Premiums::from_stored(
        &stored,
        900,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert!(p.entries().is_empty());
    assert_eq!(active_kind(&p), None);
    assert_eq!(p.save(), None);
}

#[test]
fn a_given_premium_starts_now_and_a_held_one_ends_later() {
    let content = content();
    let table = &content.premiums;
    let mut p = Premiums::default();
    p.give(FARM, 3600, 1_000, table).unwrap();
    assert_eq!(
        p.active().unwrap().ends_at_s(),
        4_600,
        "the first is active"
    );
    // More of the same: from its end, the active copy with it.
    p.give(FARM, 3600, 2_000, table).unwrap();
    assert_eq!(p.active().unwrap().ends_at_s(), 8_200);
    assert_eq!(p.entries().len(), 1);
    // Another kind joins without taking the place of the active one.
    p.give(BATTLE, 60, 2_000, table).unwrap();
    p.give(XP, 60, 2_000, table).unwrap();
    assert_eq!(kinds(&p), [3, 5, 4], "given later, listed later");
    assert_eq!(active_kind(&p), Some(FARM));
    // An ended one starts again now, not at its old end, at its old position.
    p.give(BATTLE, 60, 5_000, table).unwrap();
    assert_eq!(kinds(&p), [3, 5, 4]);
    assert_eq!(p.entries()[1].ends_at_s(), 5_060);
}

/// WP-6.2 (official premium cards F 20749, text of 2026-07-17): a coupon of a new kind ends the running premium,
/// whose time is lost; a coupon of the kind that runs adds to it. A GM's gift ([`Premiums::give`]) ends nothing.
#[test]
fn a_coupon_of_a_new_kind_ends_the_running_premium() {
    let content = content();
    let table = &content.premiums;
    let stored = [row(FARM, 0, 9_000, true), row(XP, 0, 9_000, false)];
    let mut p = Premiums::from_stored(
        &stored,
        1_000,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    // The kind that runs: its time grows, nothing ends.
    p.use_coupon(FARM, 3_600, 1_000, table).unwrap();
    assert_eq!(kinds(&p), [3, 4]);
    assert_eq!(p.active().unwrap().ends_at_s(), 12_600);
    // A new kind: the running one and the other held one end, the new one runs from now.
    p.use_coupon(CRAFT, 3_600, 2_000, table).unwrap();
    assert_eq!(kinds(&p), [6]);
    assert_eq!(active_kind(&p), Some(CRAFT));
    assert_eq!(p.active().unwrap().ends_at_s(), 5_600);
    let mut removed = p.save().unwrap().removed;
    removed.sort_unstable();
    assert_eq!(removed, [(3, 0), (4, 0)]);
    // A refused coupon changes nothing.
    let before = p.clone();
    assert_eq!(
        p.use_coupon(PremiumKind(0), 60, 2_000, table),
        Err(GiveError::UnknownKind(0))
    );
    assert_eq!(p, before);
}

#[test]
fn a_given_premium_leaves_the_positions_the_client_holds() {
    // The client holds [XP, Battle] and asks for position 1 while a GM gives Farm, the lower kind.
    let mut p = Premiums::from_stored(
        &[row(XP, 0, 900, true), row(BATTLE, 0, 900, false)],
        0,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    p.give(FARM, 60, 0, &content().premiums).unwrap();
    assert_eq!(p.entries()[1].kind, BATTLE);
    assert_eq!(kinds(&p), [4, 5, 3]);
}

#[test]
fn an_entry_drops_ended_premiums_and_the_free_resets_they_kept() {
    // K189 (4): within a stay an ended premium keeps the free resets; every entry (a login, a zone or
    // a channel change) builds the list anew, as the client does from 0x31.
    let content = content();
    let table = &content.premiums;
    let stored = [row(XP, 0, 100, true)];
    let mut stay = Premiums::from_stored(
        &stored,
        0,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert!(stay.refresh(100));
    assert!(stay.free_stat_reset(table) && stay.free_skill_reset(table));
    assert_eq!(
        stay.login_infos(ServerZone::default()).len(),
        1,
        "what the client counts with"
    );
    let next = Premiums::from_stored(
        &stored,
        100,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert!(!next.free_stat_reset(table) && !next.free_skill_reset(table));
    assert!(next.login_infos(ServerZone::default()).is_empty());
}

#[test]
fn a_premium_outside_the_table_or_the_wire_is_not_given() {
    let content = content();
    let table = &content.premiums;
    let last = i64::from(i32::MAX);
    let mut p = Premiums::default();
    for kind in [0, 7, 255] {
        assert_eq!(
            p.give(PremiumKind(kind), 60, 0, table),
            Err(GiveError::UnknownKind(kind))
        );
    }
    for seconds in [0, -1, i64::MIN, last + 1, i64::MAX] {
        assert_eq!(p.give(FARM, seconds, 0, table), Err(GiveError::OutOfRange));
    }
    assert_eq!(p, Premiums::default(), "nothing changed");
    p.give(FARM, last, 0, table).unwrap();
    assert_eq!(p.give(FARM, 1, 0, table), Err(GiveError::OutOfRange));
    assert_eq!(p.active().unwrap().ends_at_s(), i32::MAX);
}

#[test]
fn a_removed_premium_is_deleted_by_the_save_and_the_next_takes_its_place() {
    let stored = [row(FARM, 0, 900, true), row(BATTLE, 0, 900, false)];
    let mut p = Premiums::from_stored(
        &stored,
        0,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    assert_eq!(p.save(), None, "unchanged: no save writes the premiums");
    assert!(!p.remove(XP, 0), "the account has none");
    assert!(p.remove(FARM, 0));
    assert_eq!(active_kind(&p), Some(BATTLE));
    let save = p.save().unwrap();
    assert_eq!(save.removed, [(3, 0)]);
    assert_eq!(save.rows, [row(BATTLE, 0, 900, true)]);
    // Given again before the save: written, not deleted.
    p.give(FARM, 60, 0, &content().premiums).unwrap();
    let save = p.save().unwrap();
    assert!(save.removed.is_empty());
    assert_eq!(
        save.rows,
        [row(BATTLE, 0, 900, true), row(FARM, 0, 60, false)]
    );
    // Every later save of the entry carries the state: a dropped one loses nothing.
    assert_eq!(p.save(), Some(save));
}

#[test]
fn the_wire_carries_unix_seconds_and_date_time_ticks() {
    let p = Premiums::from_stored(
        &[
            row(FARM, 0, 1_796_000_000, true),
            row(BATTLE, 1, 1_796_003_600, false),
        ],
        1_795_000_000,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    );
    let change = p.state_change(ServerZone::default());
    assert_eq!(change.b_premium_type, Some(3));
    assert_eq!(change.i_premium_time, Some(1_796_010_800), "3 hours ahead");
    let infos = change.premium_info_all.unwrap();
    assert_eq!(infos.len(), 2);
    // 1970-01-01 is 621,355,968,000,000,000 ticks of 100 ns after 0001-01-01.
    assert_eq!(
        (
            infos[0].type_value,
            infos[0].active_server,
            infos[0].expiration_date.ticks
        ),
        (3, 0, 621_355_968_000_000_000 + 1_796_010_800 * 10_000_000)
    );
    assert_eq!((infos[1].type_value, infos[1].active_server), (5, 1));
    assert!(!change.premium_info_ex.unwrap().b_is_active);
    // Without a premium both are 0: the client says it has expired.
    let none = Premiums::default().state_change(ServerZone::default());
    assert_eq!(
        (none.b_premium_type, none.i_premium_time),
        (Some(0), Some(0))
    );
}

/// The client's test of the active premium (`RO_IsPremiumActive_SystemTimeVsEndSeconds` `0x1456F29E0`
/// behind `GetPlayerPremium`, `docs/phase-4/re-build17-live-globals-and-clock.md` "B1 CORRECTION"): the
/// PC's system time in local shape, `pc_ahead_s` ahead of UTC, read as seconds since 1970, against
/// `iPremiumTime`: active while `now < end`.
fn client_sees_active(i_premium_time: i32, utc_now_s: i64, pc_ahead_s: i64) -> bool {
    utc_now_s + pc_ahead_s < i64::from(i_premium_time)
}

/// P9-277: a premium of N hours runs out on a PC in Turkey (UTC+3, the server's zone) in the second it
/// runs out on the server, under 3 hours left included; the date of its list entry names the same second.
#[test]
fn a_premium_runs_out_on_a_pc_in_turkey_in_the_second_it_does_on_the_server() {
    const TURKEY_S: i64 = 3 * 3600;
    const EPOCH_TICKS: i64 = 621_355_968_000_000_000;
    let start: i64 = 1_795_000_000;
    let zone = ServerZone::default();
    let mut checked = 0;
    for hours in [1_i64, 2, 3, 4, 24, 720] {
        let end = start + hours * 3600;
        let mut p = Premiums::default();
        p.give(FARM, hours * 3600, start, &content().premiums)
            .unwrap();
        let wire = p.wire_end(zone);
        assert_eq!(i64::from(wire), end + TURKEY_S, "{hours} h");
        assert_eq!(
            p.login_infos(zone)[0].expiration_date_ticks,
            EPOCH_TICKS + (end + TURKEY_S) * 10_000_000,
            "{hours} h"
        );
        for now in [start, end - 1] {
            assert!(!p.active().unwrap().has_ended(now), "{hours} h at {now}");
            assert!(
                client_sees_active(wire, now, TURKEY_S),
                "{hours} h at {now}"
            );
        }
        assert!(p.active().unwrap().has_ended(end), "{hours} h");
        assert!(!client_sees_active(wire, end, TURKEY_S), "{hours} h");
        assert!(p.refresh(end), "the server ends it in the same second");
        assert_eq!(p.active(), None);
        checked += 1;
    }
    assert_eq!(checked, 6);
    // Vacuum guard: the end in real UTC (a zone of UTC+0) is the fault P9-277 feared, 3 hours early.
    let mut p = Premiums::default();
    p.give(FARM, 2 * 3600, start, &content().premiums).unwrap();
    let utc = p.wire_end(ServerZone::from_hours(0).unwrap());
    let end = start + 2 * 3600;
    assert!(client_sees_active(utc, end - TURKEY_S - 1, TURKEY_S));
    assert!(!client_sees_active(utc, end - TURKEY_S, TURKEY_S));
}

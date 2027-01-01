//! `Server_ProtectItem`: one request locks and unlocks, with the account's password checked off the tick.

use std::sync::Arc;
use std::time::Duration;

use ro_db::{PasswordHash, PasswordHasher};
use ro_game::instance::LeaveReason;
use ro_game::item::service::{SealPurpose, SealVerdict, spawn_seal_desk};
use ro_game::item::{Container, ItemTxnFailure, SlotRef};
use ro_game::unit::Life;
use ro_protocol::enums::{ItemFlag, MerchantState};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::ServerMoveInventoryStack;
use ro_protocol::{FString, TcpMessage};
use ro_util::{ItemId, SystemClock};

use crate::{RED, Services, flag_change, flagged, held, inv, rows, served_by, services};

const OPEN: ItemFlag = ItemFlag::ItemFlagNone;
const PROTECTED: ItemFlag = ItemFlag::ItemFlagSealedNone;

/// A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2VhbHNlYWxzZWFs$Zmlyc3RmaXJzdGZpcnN0")
        .unwrap()
}

fn request(slot: i32, item: ItemId, password: &str) -> pc::ServerProtectItemParams {
    pc::ServerProtectItemParams {
        itemslot: Some(slot),
        required_item_id: Some(item.0),
        protection_password: Some(FString::new(password)),
    }
}

/// `s` whose player has an active premium: locking and unlocking need one (official: F 17945, 2025-04-01;
/// K411).
fn with_premium(mut s: Services) -> Services {
    let own = crate::helper::premium(&s, PREMIUM_KIND);
    s.player_mut().premiums = own;
    s
}

/// A premium kind of the test rows (Farm); any active premium will do.
const PREMIUM_KIND: i16 = 3;

/// The window's answers since `mark`: (item, slot, old flag, new flag).
fn results(s: &Services, mark: usize) -> Vec<(i32, i32, i32, i32)> {
    s.controller_calls::<pc::ClientProtectionItemResultParams>(mark)
        .iter()
        .map(|p| {
            (
                p.item_num.unwrap_or(0),
                p.itemslot.unwrap_or(0),
                p.old_item_flag.unwrap_or(0),
                p.new_item_flag.unwrap_or(0),
            )
        })
        .collect()
}

/// Locking and unlocking every form the client knows, each after its commit: the flag alone changes.
// covers: rpc:MMOPlayerController_C.Server_ProtectItem rpc:MMOPlayerController_C.Client_ProtectionItemResult
#[tokio::test]
async fn one_request_locks_and_unlocks_after_the_commit() {
    for (open, protected) in [
        (OPEN, PROTECTED),
        (
            ItemFlag::ItemFlagSoulbound,
            ItemFlag::ItemFlagSealedSoulbound,
        ),
        (
            ItemFlag::ItemFlagSoulboundlock,
            ItemFlag::ItemFlagSealedSoulboundlock,
        ),
    ] {
        let mut s = with_premium(services().await);
        s.player_mut().seal_password = Some(hash());
        let before = flagged(held(1, RED, 1), open);
        s.set_items(&[(inv(3), before)]);
        for (from, to) in [(open, protected), (protected, open)] {
            s.rest_protection();
            s.lines().await;
            let mark = s.mark();
            s.controller_rpc(&request(3, RED, "1234"));
            s.no_job();
            let check = s.check();
            assert_eq!(check.account, s.player().account);
            assert_eq!(check.stored, Some(hash()));
            let purpose = if from == open {
                SealPurpose::Lock
            } else {
                SealPurpose::Unlock
            };
            assert_eq!(check.purpose, purpose, "K412 (2): the desk knows which");
            assert_eq!(check.password.candidates().collect::<Vec<_>>(), ["1234"]);
            check.reply.send(SealVerdict::Correct).unwrap();
            s.h.tick();
            assert_eq!(s.item(inv(3)).unwrap().flag, from, "before the commit");
            assert!(results(&s, mark).is_empty(), "answered before the commit");

            let record = s.answer(Ok(()));
            let (from_code, to_code) = (u8::from(from), u8::from(to));
            assert_eq!(
                flag_change(&record),
                (1, i16::from(from_code), i16::from(to_code))
            );
            assert_eq!(record.seal_password, None, "the password exists");
            assert_eq!(rows(&record), (vec![], vec![]), "no owner changes");
            assert_eq!(s.item(inv(3)), Some(flagged(before, to)));
            assert_eq!(
                results(&s, mark),
                [(RED.0, 3, i32::from(from_code), i32::from(to_code))]
            );
            assert_eq!(s.told(mark).0, [(3, RED.0, to_code)], "the inventory too");
            let lines = s.lines().await;
            let [(text, true)] = &lines[..] else {
                panic!("one line of a success: {lines:?}");
            };
            assert!(text.contains("extra digit"), "K194: {text}");
        }
    }
}

/// The first protection, whose check gives the hash of the new password and whose job gets `answer`.
fn first_protection(s: &mut Services, answer: Result<(), ItemTxnFailure>) {
    s.rest_protection();
    s.controller_rpc(&request(0, RED, "1234"));
    let check = s.check();
    assert_eq!(check.stored, None, "no password yet");
    check.reply.send(SealVerdict::New(hash())).unwrap();
    s.h.tick();
    let record = s.answer(answer);
    assert_eq!(record.seal_password, Some(hash()));
    assert_eq!(flag_change(&record), (1, 0, 100));
}

/// K193 (2): the first protection creates the password, in the same transaction.
#[tokio::test]
async fn the_first_protection_creates_the_password_with_the_item() {
    let mut s = with_premium(services().await);
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    let mark = s.mark();
    first_protection(&mut s, Err(ItemTxnFailure::Conflict));
    assert_eq!(s.player().seal_password, None, "neither exists");
    assert_eq!(s.item(inv(0)).unwrap().flag, OPEN);
    assert_eq!(results(&s, mark), [(RED.0, 0, 0, 0)]);
    s.lines().await;
    first_protection(&mut s, Ok(()));
    assert_eq!(s.player().seal_password, Some(hash()));
    assert_eq!(s.item(inv(0)).unwrap().flag, PROTECTED);
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, true)] if text.contains("cannot be changed")),
        "{lines:?}"
    );
    // The next request is checked against it.
    s.rest_protection();
    s.controller_rpc(&request(0, RED, "12340"));
    assert_eq!(s.check().stored, Some(hash()));
}

/// Two costumes, the first of which waits for its password check.
async fn waiting() -> Services {
    let mut s = with_premium(services().await);
    s.player_mut().seal_password = Some(hash());
    s.set_items(&[(inv(0), held(1, RED, 1)), (inv(1), held(2, RED, 1))]);
    s.controller_rpc(&request(0, RED, "1234"));
    s
}

/// The item is looked at again when the password was checked: by its serial, wherever it lies in the
/// inventory, and only as it was.
#[tokio::test]
async fn the_item_is_found_again_after_the_check_or_nothing_changes() {
    // Moved inside the inventory: the same object is locked, not the one that lies there now.
    let mut s = waiting().await;
    let check = s.check();
    s.h.send_tcp(TcpMessage::ServerMoveInventoryStack(
        ServerMoveInventoryStack {
            new_slot_index: 1,
            old_slot_index: 0,
        },
    ));
    s.answer(Ok(()));
    let mark = s.mark();
    check.reply.send(SealVerdict::Correct).unwrap();
    s.h.tick();
    assert_eq!(flag_change(&s.answer(Ok(()))), (1, 0, 100));
    assert_eq!(s.item(inv(1)), Some(flagged(held(1, RED, 1), PROTECTED)));
    assert_eq!(s.item(inv(0)), Some(held(2, RED, 1)));
    assert_eq!(results(&s, mark), [(RED.0, 1, 0, 100)]);

    // Gone, worn, or with another flag: nothing is locked.
    let worn = SlotRef::new(Container::Equipment, 0).unwrap();
    for now in [
        vec![(inv(0), held(2, RED, 1))],
        vec![(worn, held(1, RED, 1))],
        vec![(inv(0), flagged(held(1, RED, 1), PROTECTED))],
    ] {
        let mut s = waiting().await;
        s.set_items(&now);
        let mark = s.mark();
        s.lines().await;
        s.judge(SealVerdict::Correct);
        s.no_job();
        assert_eq!(s.items(), now);
        let [(item, slot, old, new)] = results(&s, mark)[..] else {
            panic!("one answer");
        };
        assert_eq!((item, slot), (RED.0, 0));
        assert_eq!(old, new, "the window reads equal flags as a failure");
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains("no longer")),
            "{lines:?}"
        );
    }
}

/// Refusals before the password is checked: the desk is not asked.
#[tokio::test]
async fn a_request_the_item_or_the_password_does_not_allow_asks_no_desk() {
    let rented = flagged(held(2, RED, 1), ItemFlag::ItemFlagRented);
    let locked = flagged(held(3, RED, 1), PROTECTED);
    let items = [
        (inv(0), held(1, RED, 1)),
        (inv(1), rented),
        (inv(2), locked),
    ];
    let mut s = with_premium(services().await);
    s.set_items(&items);
    // (slot, item, password, the flag told, a word of the text)
    let cases = [
        (0, crate::BLUE, "1234", 0, "no longer"),
        (9, RED, "1234", 0, "no longer"),
        (32, RED, "1234", 0, "no longer"),
        (-1, RED, "1234", 0, "no longer"),
        (1, RED, "1234", 1, "cannot be protected"),
        (0, RED, "123", 0, "4 to 9"),
        (0, RED, "12a4", 0, "4 to 9"),
        (0, RED, "", 0, "4 to 9"),
        (0, RED, "1234567890", 0, "4 to 9"),
    ];
    for (slot, item, password, flag, word) in cases {
        s.lines().await;
        let mark = s.mark();
        s.controller_rpc(&request(slot, item, password));
        assert!(s.checks.try_recv().is_err(), "{slot} {password}");
        assert_eq!(results(&s, mark), [(item.0, slot, flag, flag)]);
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains(word)),
            "{slot} {password}: {lines:?}"
        );
    }
    s.no_job();
    assert_eq!(s.items(), items);
    // Ten digits are fine once the password exists: the last one may be the extra digit.
    s.player_mut().seal_password = Some(hash());
    s.controller_rpc(&request(0, RED, "1234567890"));
    assert_eq!(
        s.check().password.candidates().collect::<Vec<_>>(),
        ["123456789"]
    );
}

/// K412 (2): a protected item of an account without a seal password now goes to the desk, since only the
/// desk knows whether the account has 2FA on; without either, the desk refuses it and nothing changes.
#[tokio::test]
async fn an_unlock_without_any_password_is_refused_by_the_desk() {
    let locked = flagged(held(3, RED, 1), PROTECTED);
    let mut s = with_premium(services().await);
    s.set_items(&[(inv(2), locked)]);
    s.lines().await;
    let mark = s.mark();
    s.controller_rpc(&request(2, RED, "1234"));
    let check = s.check();
    assert_eq!(check.stored, None);
    assert_eq!(check.purpose, SealPurpose::Unlock);
    check.reply.send(SealVerdict::NoPassword).unwrap();
    s.h.tick();
    s.no_job();
    assert_eq!(s.item(inv(2)), Some(locked));
    assert_eq!(results(&s, mark), [(RED.0, 2, 100, 100)]);
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("no item protection password")),
        "{lines:?}"
    );
    // An unlock is never answered with a new password, whatever the desk says.
    s.rest_protection();
    s.controller_rpc(&request(2, RED, "1234"));
    s.judge(SealVerdict::New(hash()));
    s.no_job();
    assert_eq!(s.item(inv(2)), Some(locked));
    assert_eq!(s.player().seal_password, None);
}

/// The desk's refusals: nothing changes, and the line says how long to wait.
#[tokio::test]
async fn a_wrong_password_changes_nothing_and_says_how_long_to_wait() {
    let mut s = with_premium(services().await);
    s.player_mut().seal_password = Some(hash());
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    let minute = Duration::from_secs(60);
    for (verdict, words) in [
        (SealVerdict::Wrong(Duration::ZERO), vec!["Wrong"]),
        (SealVerdict::Wrong(minute * 2), vec!["Wrong", "2 min"]),
        (
            SealVerdict::Wait(minute + Duration::from_secs(1)),
            vec!["2 min"],
        ),
        (SealVerdict::Unavailable, vec!["not available"]),
    ] {
        s.rest_protection();
        s.lines().await;
        let mark = s.mark();
        s.controller_rpc(&request(0, RED, "9999"));
        s.judge(verdict);
        s.no_job();
        assert_eq!(results(&s, mark), [(RED.0, 0, 0, 0)]);
        let lines = s.lines().await;
        let [(text, false)] = &lines[..] else {
            panic!("one line of a refusal: {lines:?}");
        };
        assert!(words.iter().all(|word| text.contains(word)), "{text}");
    }
    assert_eq!(s.item(inv(0)), Some(held(1, RED, 1)));
}

/// One check at a time and one a second; a desk that drops a check or is gone is answered for.
#[tokio::test]
async fn one_check_waits_at_a_time_and_a_lost_one_is_answered() {
    let mut s = waiting().await;
    let first = s.check();
    let mark = s.mark();
    s.rest_protection();
    s.controller_rpc(&request(0, RED, "1234"));
    assert!(s.checks.try_recv().is_err(), "one check at a time");
    assert_eq!(results(&s, mark).len(), 1);
    drop(first);
    s.h.tick();
    assert_eq!(results(&s, mark).len(), 2, "lost: told as a failure");

    s.controller_rpc(&request(0, RED, "1234"));
    drop(s.check());
    s.h.tick();
    // Longer than between the other services: two seconds are too soon.
    s.rest();
    s.rest();
    s.controller_rpc(&request(0, RED, "1234"));
    assert!(s.checks.try_recv().is_err(), "too soon after the last one");
    assert_eq!(results(&s, mark).len(), 4);

    s.checks.close();
    s.rest();
    s.controller_rpc(&request(0, RED, "1234"));
    let told = results(&s, mark);
    assert_eq!(told.len(), 5, "the desk is gone");
    assert!(told.iter().all(|(_, _, old, new)| old == new));
    s.no_job();
    assert_eq!(s.item(inv(0)), Some(held(1, RED, 1)));
}

/// With the real desk: the password is made, refused, and taken with and without its extra digit; the
/// tick never waits for it.
#[tokio::test]
async fn the_real_desk_checks_the_password_off_the_tick() {
    let desk = spawn_seal_desk(PasswordHasher::for_tests(2), Arc::new(SystemClock));
    let mut s = with_premium(served_by(Some(desk)).await);
    s.set_items(&[(inv(0), held(1, RED, 1))]);
    let steps = [
        ("4711", true, 100),
        ("4711", true, 0),
        ("9999", false, 0),
        ("47110", true, 100),
        ("4711", true, 0),
    ];
    for (step, (password, passes, flag)) in steps.into_iter().enumerate() {
        s.rest_protection();
        let mark = s.mark();
        s.controller_rpc(&request(0, RED, password));
        let mut record = None;
        for _ in 0..400 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            s.h.tick();
            if !results(&s, mark).is_empty() {
                break;
            }
            if s.player().is_busy() {
                record = Some(s.answer(Ok(())));
                break;
            }
        }
        assert_eq!(record.is_some(), passes, "step {step}: {password}");
        assert_eq!(u8::from(s.item(inv(0)).unwrap().flag), flag, "step {step}");
        if step == 0 {
            let stored = record.unwrap().seal_password.unwrap();
            assert!(stored.as_str().starts_with("$argon2id$"));
            assert_eq!(s.player().seal_password, Some(stored));
        }
    }
}

/// Whether the player may act is asked again when the password was checked: a stall opened meanwhile, or
/// a death, and nothing is locked.
#[tokio::test]
async fn a_player_that_got_busy_meanwhile_locks_nothing() {
    type Happens = fn(&mut Services);
    let cases: [(&str, Happens); 2] = [
        ("a stall", |s| {
            s.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
        }),
        ("a death", |s| {
            let since = std::time::Instant::now();
            s.player_mut().unit.life = Life::Dead { since };
        }),
    ];
    for (what, happens) in cases {
        let mut s = waiting().await;
        let before = s.items();
        happens(&mut s);
        s.lines().await;
        let mark = s.mark();
        s.judge(SealVerdict::Correct);
        s.no_job();
        assert_eq!(s.items(), before, "{what}");
        assert_eq!(results(&s, mark), [(RED.0, 0, 0, 0)], "{what}");
        let lines = s.lines().await;
        assert!(
            matches!(&lines[..], [(text, false)] if text.contains("busy")),
            "{what}: {lines:?}"
        );
    }
}

/// The player leaves (a logout, or another channel) while the desk works: the answer finds nobody and
/// starts nothing, and an answer that comes while its leave waits for an exchange starts none either.
#[tokio::test]
async fn an_answer_for_a_player_that_leaves_starts_nothing() {
    for reason in [LeaveReason::Logout, LeaveReason::Transfer] {
        let mut s = waiting().await;
        let check = s.check();
        s.leave(reason);
        s.h.tick();
        assert!(s.h.instance.player(s.h.viewer).is_none(), "{reason:?}");
        let _ = check.reply.send(SealVerdict::Correct);
        s.h.tick();
        s.no_item_job();
    }
    // A cross exchange that waits for its commit holds the leave back.
    let mut s = waiting().await;
    let check = s.check();
    s.rest();
    s.social_rpc(&social::ServerCrossExchangeParams {
        changer_asset: None,
        main_item_id: Some(RED.0),
        itemslot: Some(1),
        exchange_item_id: Some(crate::BLUE.0),
    });
    let held = s.next_job();
    s.leave(LeaveReason::Logout);
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).unwrap().is_leaving());
    s.lines().await;
    check.reply.send(SealVerdict::Correct).unwrap();
    s.h.tick();
    s.no_item_job();
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("busy")),
        "{lines:?}"
    );
    held.done.send(Ok(())).unwrap();
    s.h.tick();
    assert!(s.h.instance.player(s.h.viewer).is_none());
    s.no_item_job();
}

/// Locking and unlocking need an active premium (official: F 17945, 2025-04-01; K411): without one the desk
/// is not asked, nothing changes, and the line says why.
#[tokio::test]
async fn locking_without_premium_is_refused() {
    let mut s = services().await;
    s.player_mut().seal_password = Some(hash());
    assert!(
        s.player().premiums.active().is_none(),
        "vacuum guard: no premium"
    );
    let items = [(inv(0), held(1, RED, 1))];
    s.set_items(&items);
    s.lines().await;
    let mark = s.mark();
    s.controller_rpc(&request(0, RED, "1234"));
    assert!(s.checks.try_recv().is_err(), "no desk");
    s.no_job();
    assert_eq!(s.items(), items);
    assert_eq!(results(&s, mark), [(RED.0, 0, 0, 0)]);
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("premium")),
        "{lines:?}"
    );
}

#[tokio::test]
async fn unlocking_without_premium_is_refused() {
    let mut s = services().await;
    s.player_mut().seal_password = Some(hash());
    let items = [(inv(0), flagged(held(1, RED, 1), PROTECTED))];
    s.set_items(&items);
    s.lines().await;
    let mark = s.mark();
    s.controller_rpc(&request(0, RED, "1234"));
    assert!(s.checks.try_recv().is_err(), "no desk");
    s.no_job();
    assert_eq!(s.items(), items);
    let code = i32::from(u8::from(PROTECTED));
    assert_eq!(results(&s, mark), [(RED.0, 0, code, code)]);
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("premium")),
        "{lines:?}"
    );
}

/// A premium that ends while the desk checks the password: the answer finds none and locks nothing.
#[tokio::test]
async fn a_premium_that_ends_during_the_check_locks_nothing() {
    let mut s = with_premium(services().await);
    s.player_mut().seal_password = Some(hash());
    let items = [(inv(0), held(1, RED, 1))];
    s.set_items(&items);
    s.controller_rpc(&request(0, RED, "1234"));
    let check = s.check();
    s.player_mut().premiums = ro_game::premium::Premiums::default();
    s.lines().await;
    let mark = s.mark();
    check.reply.send(SealVerdict::Correct).unwrap();
    s.h.tick();
    s.no_job();
    assert_eq!(s.items(), items);
    assert_eq!(results(&s, mark), [(RED.0, 0, 0, 0)]);
    let lines = s.lines().await;
    assert!(
        matches!(&lines[..], [(text, false)] if text.contains("premium")),
        "{lines:?}"
    );
}

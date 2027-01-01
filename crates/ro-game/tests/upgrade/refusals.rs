//! What the server refuses, whatever the client says (R-PROTO-7): the item's state, the request's
//! shape, the means and the cooldown. A refusal changes nothing and draws no roll.

use jiff::Timestamp;
use ro_game::gm::{GmCommand, execute};
use ro_game::item::ItemInstance;
use ro_protocol::enums::{
    ECaptchaType, EGameUpgradeErrorCodes as Code, ItemFlag, PlayerResHpType, SpinBoardPriceType,
};
use ro_protocol::rpcs::{mmo_player_controller_c as pc, modular_player_character_c as pawn};
use ro_protocol::udp;
use ro_util::Gold;
use std::time::Duration;

use crate::ue_client::call;

use super::fixture::*;

/// Sends `request` and expects `code`, with nothing changed and nothing rolled.
fn refused(s: &mut Smith, request: &pawn::ServerUprageItemBpParams, code: Code) {
    let before = (s.state(), s.player().gold);
    let mark = s.mark();
    // A seed nobody may draw.
    s.dice.set(0);
    s.send(request);
    s.no_job();
    assert_eq!(s.dice.left(), 1, "no roll: {request:?}");
    s.dice.clear();
    assert_eq!((s.state(), s.player().gold), before, "{request:?}");
    let callback: pawn::ClientUpgradeResultCallbackParams = s.one(mark);
    assert_eq!(callback.result_code, Some(code), "{request:?}");
    let error: pawn::ClinetUprageErrorParams = s.one(mark);
    assert_eq!(error.error_code, Some(u8::from(code)), "{request:?}");
    assert!(
        s.calls::<pawn::ClinetUprageItemSonucParams>(mark)
            .is_empty()
    );
}

/// `item` in slot 0 with one common scroll in slot 1.
fn pair(item: ItemInstance) -> [(u16, ItemInstance); 2] {
    [(0, item), (1, held(2, COMMON_SCROLL, 1))]
}

/// K193 and the flags: a protected, sealed, bound, duplicate, rented or not upgradeable item, one that
/// expires and one under a rental time are refused, for the preview too.
// covers: rpc:ModularPlayerCharacter_C.ClinetUprageError
#[tokio::test]
async fn an_item_whose_state_forbids_it_is_never_upgraded() {
    let mut s = smith().await;
    let mut cases = 0;
    for (flag, code) in [
        (ItemFlag::ItemFlagSealedNone, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagSealedSoulbound, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagSealedSoulboundlock, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagDuplicate, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagSealed, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagBound, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagNotUpgrade, Code::UpgradeNoMatch),
        (
            ItemFlag::ItemFlagNotUpgradetrademerchant,
            Code::UpgradeNoMatch,
        ),
        (ItemFlag::ItemFlagLockall, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagWaitingprocess, Code::UpgradeNoMatch),
        (ItemFlag::ItemFlagRented, Code::UpgradeRental),
    ] {
        let mut item = held(1, BRACERS_6, 1);
        item.flag = flag;
        s.set_items(&pair(item));
        refused(&mut s, &anvil(1, 0, &[1]), code);
        refused(&mut s, &anvil(2, 0, &[1]), code);
        cases += 1;
    }
    assert_eq!(cases, 11);
    let mut rented = held(1, BRACERS_6, 1);
    rented.remaining_rental_time = 60;
    let mut expires = held(1, BRACERS_6, 1);
    expires.expires_at = Some(Timestamp::MAX);
    for item in [rented, expires] {
        s.set_items(&pair(item));
        refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeRental);
    }
    // A protected scroll is not used up.
    let mut scroll = held(2, COMMON_SCROLL, 1);
    scroll.flag = ItemFlag::ItemFlagSealedNone;
    s.set_items(&[(0, held(1, BRACERS_6, 1)), (1, scroll)]);
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeNoMatch);
    // Vacuum guard: the states that may be upgraded are.
    for flag in [
        ItemFlag::ItemFlagNone,
        ItemFlag::ItemFlagSoulbound,
        ItemFlag::ItemFlagSoulboundlock,
    ] {
        let mut s = smith().await;
        let mut item = held(1, BRACERS_6, 1);
        item.flag = flag;
        s.set_items(&pair(item));
        let _job = s.attempt(&anvil(1, 0, &[1]), 0);
    }
}

/// `Type` commits only as 1 and previews only as 2 (the safety rule of a guessed meaning).
#[tokio::test]
async fn every_other_type_is_refused_and_recorded() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_6, 1)));
    let mut none = anvil(1, 0, &[1]);
    none.type_value = None;
    refused(&mut s, &none, Code::UpgradeNoMatch);
    for kind in [0, 3, 4, 255] {
        refused(&mut s, &anvil(kind, 0, &[1]), Code::UpgradeNoMatch);
    }
    assert_eq!(s.violations("malformed_packet"), 5.0);
}

#[tokio::test]
async fn a_request_whose_slots_are_wrong_is_refused() {
    let mut s = smith().await;
    s.set_items(&[
        (0, held(1, BRACERS_6, 1)),
        (1, held(2, COMMON_SCROLL, 1)),
        (2, held(3, RARE_SCROLL, 1)),
        (3, held(4, POTION, 5)),
        (4, held(5, ARCANA, 1)),
        (5, held(6, ARCANA, 1)),
        (6, held(7, REFINEMENT_SCROLL, 1)),
    ]);
    for (item, laid, code) in [
        // Not an inventory slot, an empty one, the item laid beside itself, a slot twice.
        (200, &[1_u8][..], Code::UpgradeNoMatch),
        (0, &[200], Code::UpgradeNoMatch),
        (9, &[1], Code::UpgradeNoMatch),
        (0, &[9], Code::UpgradeNoMatch),
        (0, &[0, 1], Code::UpgradeNoMatch),
        (0, &[1, 1], Code::UpgradeNoMatch),
        // Nothing laid in, no scroll, two scrolls, two boosters, an item without a part in it.
        (0, &[], Code::UpgradeScrollFailed),
        (0, &[3], Code::UpgradeScrollFailed),
        (0, &[1, 2], Code::UpgradeNoMatch),
        (0, &[1, 4, 5], Code::UpgradeNoMatch),
        (0, &[1, 3], Code::UpgradeNoMatch),
        // A second scroll that fits by its fee but has no chance here: the client would take it.
        (0, &[1, 6], Code::UpgradeNoMatch),
        (0, &[6, 1], Code::UpgradeNoMatch),
        // A scroll and a potion are no items to upgrade.
        (1, &[2], Code::UpgradeNoMatch),
        (3, &[1], Code::UpgradeNoMatch),
    ] {
        refused(&mut s, &anvil(1, item, laid), code);
    }
    // Two bad slots, the item beside itself and a slot twice are no client's requests.
    assert_eq!(s.violations("malformed_packet"), 4.0);
}

/// The scroll must fit class and grade; an item of another window; too few shards.
#[tokio::test]
async fn an_item_and_a_scroll_that_make_no_upgrade_are_refused() {
    let mut s = smith().await;
    for (item, scroll) in [
        (RARE_6, COMMON_SCROLL),
        (BRACERS_7, COMMON_SCROLL),
        (STRONG_BRACERS_1, STRENGTH_SCROLL),
        (EARRING_1, EARRING_SCROLL),
        (NYRA_6, NYRA_SCROLL),
        (RARE_6, RARE_SCROLL),
    ] {
        s.set_items(&[
            (0, held(1, item, 1)),
            (1, held(2, scroll, 1)),
            (2, held(3, RARE_SHARD, 1)),
        ]);
        let before = s.state();
        let mark = s.mark();
        s.send(&anvil(1, 0, &[1, 2]));
        s.no_job();
        assert_eq!(s.state(), before, "{item:?}");
        let error: pawn::ClinetUprageErrorParams = s.one(mark);
        assert!(
            [Code::UpgradeNoMatch, Code::UpgradeScrollFailed]
                .map(u8::from)
                .contains(&error.error_code.unwrap()),
            "{item:?} {error:?}"
        );
    }
}

/// The gold covers fee and paid chance together, and ten weight units are free.
#[tokio::test]
async fn too_little_gold_or_weight_is_refused() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_6, 1)));
    s.player_mut().gold = Gold(7_999);
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeNeedCoins);
    s.player_mut().gold = Gold(1_007_999);
    let mut paid = anvil(1, 0, &[1]);
    paid.price_type = Some(SpinBoardPriceType::PriceGold);
    paid.price_value = Some(1_000_000);
    refused(&mut s, &paid, Code::UpgradeNeedCoins);
    s.player_mut().gold = Gold(GOLD);
    // The bracers weigh 20.
    s.player_mut().weight.maximum = 29;
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeWeightProblem);
    // Vacuum guard: one more unit and exactly the gold are enough.
    s.player_mut().weight.maximum = 30;
    s.player_mut().gold = Gold(1_008_000);
    let _job = s.attempt(&paid, 0);
}

/// The paid chance: no negative price (it would pay the player), none above the table's, no currency
/// the server cannot take, and RiseCash is never offered. Experience and battle points the player does not
/// have are refused with the same code (P9-481).
#[tokio::test]
async fn a_price_the_table_does_not_offer_is_refused() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_6, 1)));
    s.player_mut().loyalty = 0;
    s.player_mut().exp = ro_util::Exp(0);
    for (kind, price) in [
        (SpinBoardPriceType::PriceGold, -1),
        (SpinBoardPriceType::PriceGold, i32::MIN),
        (SpinBoardPriceType::PriceGold, 100_000_001),
        (SpinBoardPriceType::PriceExperience, 1_000),
        (SpinBoardPriceType::PriceBattlePoint, 1_000),
        (SpinBoardPriceType::PriceRiseCash, 1),
        (SpinBoardPriceType::PriceNone, 1),
    ] {
        let mut request = anvil(1, 0, &[1]);
        request.price_type = Some(kind);
        request.price_value = Some(price);
        refused(&mut s, &request, Code::UpgradeBoosterNotUseable);
    }
}

/// The executor's cooldown: the next attempt waits until the second after the last one; while an
/// exchange waits for its commit the player is busy.
#[tokio::test]
async fn attempts_wait_for_the_cooldown() {
    let items = [(0, held(1, BRACERS_1, 1)), (1, held(2, COMMON_SCROLL, 9))];
    let mut s = smith().await;
    s.set_items(&items);
    let request = anvil(1, 0, &[1]);
    let job = s.attempt(&request, 0);
    s.rest();
    refused(&mut s, &request, Code::UpgradeTrading);
    s.answer(job, Ok(()));
    s.set_items(&items);
    let job = s.attempt(&request, 0);
    s.answer(job, Ok(()));
    s.set_items(&items);
    refused(&mut s, &request, Code::UpgradeCoolDown);
    s.rest();
    let _job = s.attempt(&request, 0);
}

/// Phase 8 Task 20: while the captcha of the anvil waits, an upgrade is answered with `UpgradeMacro` and takes
/// nothing; another captcha does not stop it.
#[tokio::test]
async fn an_open_captcha_stops_upgrades_and_charges_nothing() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    let request = anvil(1, 0, &[1]);
    ask(&mut s, ECaptchaType::UpgradeCount).await;
    refused(&mut s, &request, Code::UpgradeMacro);
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    ask(&mut s, ECaptchaType::MacroReporting).await;
    let _job = s.attempt(&request, 0);
}

/// A GM asks the smith for a captcha.
async fn ask(s: &mut Smith, kind: ECaptchaType) {
    let ctx = s.h.gm_context();
    let character = s.h.character;
    let command = GmCommand::Captcha { character, kind };
    let task = tokio::spawn(async move { execute(&ctx, command).await });
    s.h.run_until(task).await.unwrap();
}

/// The windows of the upgrade captcha the client was told to open after `mark`.
fn upgrade_captchas(s: &Smith, mark: usize) -> usize {
    s.h.controller_calls_since::<pc::ClientForceUpgradeCaptchaParams>(mark)
        .len()
}

/// One upgrade attempt of the +1 bracers that the database commits; the cooldown passes after it.
fn upgrade_once(s: &mut Smith) {
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.answer(job, Ok(()));
    s.rest();
}

/// The upgrade attempts the player has counted since its last solved upgrade captcha.
fn counted(s: &Smith) -> u32 {
    s.h.instance
        .player(s.h.viewer)
        .unwrap()
        .upgrade_tally()
        .count()
}

/// The client answers the upgrade captcha, after the time somebody needs to type it.
fn solve_upgrade_captcha(s: &mut Smith) {
    s.h.clock.advance(Duration::from_secs(3));
    let channel = s.h.pc_channel();
    let fields = [call(
        &pc::ServerResponseCptParams {
            captcha_type: Some(ECaptchaType::UpgradeCount),
        },
        &udp::MMO_PLAYER_CONTROLLER_C,
    )];
    let bunch = s.h.client.actor_calls(channel, true, &fields);
    s.h.send(&[bunch]);
}

/// K324 (patch notes 2.0.8, 3.0.0): the 49th upgrade opens no captcha, the 50th goes ahead and opens the
/// captcha of the anvil, and the next request is refused with `UpgradeMacro`, taking nothing.
// covers: rpc:MMOPlayerController_C.ClientForceUpgradeCaptcha
#[tokio::test]
async fn the_fiftieth_upgrade_opens_the_captcha_and_the_forty_ninth_does_not() {
    let mut s = smith().await;
    let start = s.mark();
    for _ in 0..49 {
        upgrade_once(&mut s);
    }
    assert_eq!(counted(&s), 49, "vacuum guard: 49 attempts were counted");
    assert_eq!(upgrade_captchas(&s, start), 0, "none after the 49th");
    let mark = s.mark();
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    let job = s.attempt(&anvil(1, 0, &[1]), 0);
    s.answer(job, Ok(()));
    // `attempt` drew the 50th roll and found its Exchange queued: the 50th went ahead.
    assert_eq!(counted(&s), 50);
    assert_eq!(upgrade_captchas(&s, mark), 1, "the 50th opened it");
    s.rest();
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeMacro);
    assert_eq!(counted(&s), 50, "a refused request does not count");
    assert_eq!(
        upgrade_captchas(&s, start),
        1,
        "one window, not one per request"
    );
}

/// K324: the setting changes the number; a solved captcha lets the upgrades go on and starts the count
/// again.
// covers: rpc:MMOPlayerController_C.Server_ResponseCpt
#[tokio::test]
async fn the_setting_changes_the_number_and_a_solved_captcha_starts_the_count_again() {
    let mut s = smith().await;
    s.h.instance.set_upgrade_captcha_every(3);
    let start = s.mark();
    upgrade_once(&mut s);
    upgrade_once(&mut s);
    assert_eq!(upgrade_captchas(&s, start), 0, "none after the 2nd");
    upgrade_once(&mut s);
    assert_eq!(counted(&s), 3);
    assert_eq!(upgrade_captchas(&s, start), 1, "the 3rd opened it");
    s.set_items(&pair(held(1, BRACERS_1, 1)));
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeMacro);
    solve_upgrade_captcha(&mut s);
    assert_eq!(counted(&s), 0, "solved: the count starts again");
    s.rest();
    upgrade_once(&mut s);
    assert_eq!(
        counted(&s),
        1,
        "vacuum guard: the upgrade after the answer went ahead"
    );
    assert_eq!(upgrade_captchas(&s, start), 1);
}

/// K324: 0 turns the upgrade captcha off.
#[tokio::test]
async fn no_upgrade_captcha_comes_with_the_setting_at_zero() {
    let mut s = smith().await;
    s.h.instance.set_upgrade_captcha_every(0);
    let start = s.mark();
    for _ in 0..3 {
        upgrade_once(&mut s);
    }
    assert_eq!(counted(&s), 3, "vacuum guard: the attempts were counted");
    assert_eq!(upgrade_captchas(&s, start), 0);
}

#[tokio::test]
async fn a_dead_player_upgrades_nothing() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_6, 1)));
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeTrading);
}

/// WP-5.9 (maintenance notes F 21019, 2025-01-03): after Join for an event (Inferno Temple in the notes) the
/// item upgrade cannot be used, until the registration is over.
#[tokio::test]
async fn a_player_registered_for_an_event_upgrades_nothing() {
    let mut s = smith().await;
    s.set_items(&pair(held(1, BRACERS_6, 1)));
    let character = s.player().character;
    let registration = |notice| {
        ro_game::instance::InstanceInput::Event(ro_game::event::message::EventInput::Registration {
            character,
            notice,
        })
    };
    s.h.input(registration(
        ro_game::event::registration::RegistrationNotice::Registered {
            event: "inferno".to_owned(),
            starts_in: 600,
            is_squad: false,
            // Inferno Temple closes the market to its registrants (K410 (8)).
            locks_market: true,
        },
    ));
    s.h.ack();
    s.rest();
    refused(&mut s, &anvil(1, 0, &[1]), Code::UpgradeTrading);
    s.h.input(registration(
        ro_game::event::registration::RegistrationNotice::Over(
            ro_game::event::registration::RegistrationEnd::Own,
        ),
    ));
    s.h.ack();
    s.rest();
    // Vacuum guard: the same request starts once the registration is over.
    let _job = s.attempt(&anvil(1, 0, &[1]), 0);
}

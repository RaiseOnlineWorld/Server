//! Relics and Nyra: the port of the client's executor `0x1457BA9D0`.

use ro_content::MechanicKey;
use ro_db::ItemOpRecord;
use ro_game::item::ItemInstance;
use ro_protocol::enums::{EGameUpgradeErrorCodes as Code, EUpgradeRequestType as Type, ItemFlag};
use ro_protocol::rpcs::modular_player_character_c as pawn;

use super::fixture::*;

/// A Nyra of level 6 with its scroll: 25 %, 25,000 gold; a success gives level 7, a failure level 5.
fn nyra() -> [(u16, ItemInstance); 2] {
    let mut item = held(1, NYRA_6, 1);
    item.duration = 23;
    [(0, item), (1, held(2, NYRA_SCROLL, 2))]
}

fn ask(laid: &[u8]) -> pawn::ServerRewindableUpgradeRequestParams {
    rewindable(Type::UpgradeItem, (0, NYRA_6), laid)
}

/// A failure falls back, it never destroys; only the item number changes.
// covers: rpc:ModularPlayerCharacter_C.Server_RewindableUpgradeRequest rpc:ModularPlayerCharacter_C.Client_RewindableUpgradeResult
#[tokio::test]
async fn a_success_rises_and_a_failure_falls_back() {
    for (roll, result, code) in [
        (2_500, NYRA_7, Some(Code::UpgradeSucceeded)),
        // `UpgradeFailed` is 0, and the engine sends no zero parameter.
        (2_501, NYRA_5, None),
    ] {
        let mut s = smith().await;
        s.set_items(&nyra());
        let mark = s.mark();
        let job = s.attempt(&ask(&[1]), roll);
        assert!(
            s.names(mark).is_empty(),
            "nothing is told before the commit"
        );
        let record = s.answer(job, Ok(()));
        assert!(
            record
                .ops
                .iter()
                .any(|op| matches!(op, ItemOpRecord::Become { duration: 23, .. })),
            "the duration stays"
        );
        assert_eq!(
            s.state(),
            [(0, 1, result.0, 1), (1, 2, NYRA_SCROLL.0, 1)],
            "{roll}"
        );
        assert_eq!(s.item(0).duration, 23);
        assert_eq!(s.player().gold.0, GOLD - 25_000);
        assert_eq!(
            s.names(mark),
            [
                "ChangeGoldClinetSend",
                "UpdateInventoryNativeRobItemClinet",
                "ClientReceiveLoot",
                "Client_RewindableUpgradeResult"
            ]
        );
        let answer: pawn::ClientRewindableUpgradeResultParams = s.one(mark);
        assert_eq!(
            (
                answer.upgrade_request_type,
                answer.result_code,
                answer.result_item_id
            ),
            (Some(Type::UpgradeItem), code, Some(result.0))
        );
    }
}

/// The window's binding rule is about a success: `SOULBOUNDLOCK` becomes `SOULBOUND` by one, a fall back
/// binds nothing.
#[tokio::test]
async fn only_a_success_binds() {
    for (roll, flag) in [
        (0, ItemFlag::ItemFlagSoulbound),
        (10_000, ItemFlag::ItemFlagSoulboundlock),
    ] {
        let mut s = smith().await;
        let [mut item, scroll] = nyra();
        item.1.flag = ItemFlag::ItemFlagSoulboundlock;
        s.set_items(&[item, scroll]);
        let job = s.attempt(&ask(&[1]), roll);
        s.answer(job, Ok(()));
        assert_eq!(s.item(0).flag, flag, "{roll}");
    }
}

/// A failure of the lowest level leaves the item as it is: the attempt still takes its price.
#[tokio::test]
async fn a_failure_that_gives_the_same_item_still_costs() {
    let mut s = smith().await;
    s.set_items(&[(0, held(1, NYRA_5, 1)), (1, held(2, NYRA_SCROLL, 1))]);
    let request = rewindable(Type::UpgradeItem, (0, NYRA_5), &[1]);
    let job = s.attempt(&request, 10_000);
    s.answer(job, Ok(()));
    assert_eq!(s.state(), [(0, 1, NYRA_5.0, 1)]);
    assert_eq!(s.player().gold.0, GOLD - 25_000);
}

/// The Lucky Charm adds its part (25 points), the coupon of the right level makes it certain, the worn
/// Nyra bonus counts here and the anvil's does not.
#[tokio::test]
async fn the_boosters_and_the_worn_bonus_raise_the_chance() {
    let mut coupon = held(3, COUPON, 1);
    coupon.duration = 7;
    let charm = held(3, LUCKY_CHARM, 1);
    for (booster, bonus, roll, succeeds) in [
        (Some(charm), 0, 5_000, true),
        (Some(charm), 0, 5_001, false),
        (Some(coupon), 0, 10_000, true),
        (None, 10, 2_750, true),
        (None, 10, 2_751, false),
    ] {
        let mut s = smith().await;
        let [item, scroll] = nyra();
        let mut items = vec![item, scroll];
        items.extend(booster.map(|b| (2, b)));
        s.set_items(&items);
        s.player_mut().derived.gear.set.rewindable_upgrade_rate = bonus;
        s.player_mut().derived.gear.set.upgrade_rate = 50;
        let laid: &[u8] = if booster.is_some() { &[1, 2] } else { &[1] };
        let job = s.attempt(&ask(laid), roll);
        s.answer(job, Ok(()));
        assert_eq!(
            s.item(0).item == NYRA_7,
            succeeds,
            "{booster:?} {bonus} {roll}"
        );
        assert!(
            s.state().iter().all(|row| row.0 != 2),
            "the booster is gone"
        );
    }
}

/// `RewindableUpgradeRateBonusOn` switches the worn bonus off.
#[tokio::test]
async fn the_worn_bonus_follows_its_setting() {
    let off = content_with(|builder| {
        builder.mechanic_value(MechanicKey::RewindableUpgradeRateBonusOn, "0")
    });
    let mut s = smith_with(off).await;
    s.set_items(&nyra());
    s.player_mut().derived.gear.set.rewindable_upgrade_rate = 10;
    let job = s.attempt(&ask(&[1]), 2_501);
    s.answer(job, Ok(()));
    assert_eq!(s.item(0).item, NYRA_5);
}

/// Sends `request`: refused with `code`, nothing changed, and the answer names the item that is in the
/// slot, since the client writes the number whatever the code is.
fn refused(s: &mut Smith, request: &pawn::ServerRewindableUpgradeRequestParams, code: Code) {
    let before = s.state();
    let mark = s.mark();
    s.send(request);
    s.no_job();
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    let answer: pawn::ClientRewindableUpgradeResultParams = s.one(mark);
    assert_eq!(
        (answer.result_code, answer.result_item_id),
        (Some(code), Some(NYRA_6.0)),
        "{request:?}"
    );
}

#[tokio::test]
async fn a_refusal_names_the_unchanged_item() {
    let coupon_of = |level| {
        let mut coupon = held(3, COUPON, 1);
        coupon.duration = level;
        coupon
    };
    let [item, scroll] = nyra();
    // Any coupon while the setting is off.
    let off =
        content_with(|builder| builder.mechanic_value(MechanicKey::RewindablePassCouponOn, "0"));
    let mut s = smith_with(off).await;
    s.set_items(&[item, scroll, (2, coupon_of(7))]);
    refused(&mut s, &ask(&[1, 2]), Code::UpgradeBoosterNotUseable);

    let mut s = smith().await;
    // The coupon of another level.
    s.set_items(&[item, scroll, (2, coupon_of(6))]);
    refused(&mut s, &ask(&[1, 2]), Code::UpgradeBoosterNotUseable);
    s.set_items(&[
        item,
        scroll,
        (2, coupon_of(7)),
        (3, held(4, LUCKY_CHARM, 1)),
        (4, held(5, NYRA_SCROLL, 1)),
        (5, held(6, POTION, 1)),
    ]);
    let mut no_list = ask(&[1]);
    no_list.rewindable_upgrade_asset = None;
    for (request, code) in [
        (ask(&[]), Code::UpgradeScrollFailed),
        (ask(&[2]), Code::UpgradeScrollFailed),
        (ask(&[1, 2, 3]), Code::UpgradeNoMatch),
        (ask(&[1, 4]), Code::UpgradeNoMatch),
        (ask(&[1, 5]), Code::UpgradeNoMatch),
        (no_list, Code::UpgradeNoMatch),
        (
            rewindable(Type::UpgradeItem, (0, NYRA_7), &[1]),
            Code::UpgradeNoMatch,
        ),
    ] {
        refused(&mut s, &request, code);
    }
    // Vacuum guard: the same inventory takes the valid request.
    let _job = s.attempt(&ask(&[1, 2]), 0);
}

#[tokio::test]
async fn a_preview_shows_both_outcomes() {
    let mut s = smith().await;
    s.set_items(&nyra());
    let before = s.state();
    let mark = s.mark();
    s.send(&rewindable(Type::PreviewNextItem, (0, NYRA_6), &[1]));
    s.no_job();
    assert_eq!(s.state(), before);
    let answer: pawn::ClientRewindableUpgradeResultParams = s.one(mark);
    assert_eq!(
        (
            answer.upgrade_request_type,
            answer.result_item_id,
            answer.secondary_item_id
        ),
        (Some(Type::PreviewNextItem), Some(NYRA_7.0), Some(NYRA_5.0))
    );
}

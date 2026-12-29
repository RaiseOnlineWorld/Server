//! The classic anvil: the outcomes of a grade upgrade, refinement, the refined grade, restoration and
//! enchant, the boosters, the paid chance and the preview.

use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::item::ItemInstance;
use ro_game::player::RuneSlot;
use ro_protocol::enums::{EGameUpgradeErrorCodes as Code, ERuinType, ItemFlag, SpinBoardPriceType};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::Gold;

use super::fixture::*;

/// A +6 bracer in slot 0 and its scroll in slot 1: 75 %, 8,000 gold.
fn bracers_6() -> [(u16, ItemInstance); 2] {
    [(0, held(1, BRACERS_6, 1)), (1, held(2, COMMON_SCROLL, 3))]
}

/// Whether the item of slot 0 is the +7.
fn is_7(s: &Smith) -> bool {
    s.state()
        .iter()
        .any(|row| (row.0, row.2) == (0, BRACERS_7.0))
}

/// A success: nothing is told or changed before the commit; then the item is the +7 with its own table
/// duration, one scroll and the fee are gone, and the client hears the records in the order of the
/// shipped server half.
// covers: rpc:ModularPlayerCharacter_C.ServerUprageItemBp rpc:ModularPlayerCharacter_C.Client_UpgradeResultCallback
// covers: rpc:ModularPlayerCharacter_C.ClinetUprageItemSonuc
#[tokio::test]
async fn a_success_gives_the_next_grade_after_the_commit() {
    let mut s = smith().await;
    s.set_items(&bracers_6());
    let before = s.state();
    let mark = s.mark();
    // 7500 of 10000: the roll 7500 still succeeds.
    let job = s.attempt(&anvil(1, 0, &[1]), 7_500);
    s.h.ack();
    assert_eq!(s.state(), before, "nothing changes before the commit");
    assert!(
        s.names(mark).is_empty(),
        "nothing is told before the commit"
    );

    let record = s.answer(job, Ok(()));
    let [
        ItemOpRecord::SetAmount {
            serial: 2,
            from: 3,
            to: 2,
            ..
        },
        ItemOpRecord::Become {
            serial: 1,
            from,
            to,
            duration,
            ..
        },
    ] = record.ops[..]
    else {
        panic!("{:?}", record.ops);
    };
    assert_eq!(
        (from, to, duration),
        (BRACERS_6.0, BRACERS_7.0, BRACERS_7_DURATION)
    );
    assert_eq!(record.gold.unwrap().delta.get(), -8_000);

    assert_eq!(
        s.state(),
        [(0, 1, BRACERS_7.0, 1), (1, 2, COMMON_SCROLL.0, 2)],
        "the same item (its serial) is the +7"
    );
    assert_eq!(s.item(0).duration, BRACERS_7_DURATION);
    assert_eq!(s.player().gold.0, GOLD - 8_000);
    // No record for the scroll: `ClinetUprageItemSonuc` takes it in the client.
    assert_eq!(
        s.names(mark),
        [
            "ChangeGoldClinetSend",
            "Client_UpgradeResultCallback",
            "ClinetUprageItemSonuc"
        ]
    );
    let callback: pawn::ClientUpgradeResultCallbackParams = s.one(mark);
    assert_eq!(
        (callback.new_item_num, callback.result_code),
        (Some(BRACERS_7.0), Some(Code::UpgradeSucceeded))
    );
    let result: pawn::ClinetUprageItemSonucParams = s.one(mark);
    assert_eq!(
        (
            result.succes,
            result.itemslot.unwrap_or(0),
            result.new_item_id,
            result.scroll_slot_array,
            result.re_type_upgrade
        ),
        (true, 0, Some(BRACERS_7.0), Some(vec![1]), Some(1))
    );
}

/// A failure destroys the item; the scroll and the fee are taken all the same, and the economy rows of
/// the same transaction name what was lost.
#[tokio::test]
async fn a_failure_destroys_the_item_and_takes_the_scroll_and_the_gold() {
    let mut s = smith().await;
    s.set_items(&bracers_6());
    let mark = s.mark();
    let job = s.attempt(&anvil(1, 0, &[1]), 7_501);
    let record = s.answer(job, Ok(()));
    assert!(matches!(
        record.ops[..],
        [
            ItemOpRecord::SetAmount {
                serial: 2,
                from: 3,
                to: 2,
                ..
            },
            ItemOpRecord::Delete {
                serial: 1,
                amount: 1,
                ..
            },
        ]
    ));
    let mut items = Vec::new();
    let mut gold = Vec::new();
    for row in &record.log {
        match row {
            EconomyLogEntry::Item {
                serial,
                item_id,
                amount,
                ..
            } => items.push((*serial, *item_id, amount.get())),
            EconomyLogEntry::Gold { delta, .. } => gold.push(delta.get()),
            EconomyLogEntry::Currency { .. } => panic!("an upgrade writes no currency row"),
        }
    }
    items.sort_unstable();
    assert_eq!(items, [(1, BRACERS_6.0, -1), (2, COMMON_SCROLL.0, -1)]);
    assert_eq!(gold, [-8_000]);

    assert_eq!(s.state(), [(1, 2, COMMON_SCROLL.0, 2)]);
    assert_eq!(s.player().gold.0, GOLD - 8_000);
    let callback: pawn::ClientUpgradeResultCallbackParams = s.one(mark);
    // `UpgradeFailed` is 0, and the engine sends no zero parameter.
    assert_eq!(callback.result_code.map(u8::from).unwrap_or(0), 0);
    let result: pawn::ClinetUprageItemSonucParams = s.one(mark);
    assert_eq!(
        (
            result.succes,
            result.itemslot.unwrap_or(0),
            result.new_item_id.unwrap_or(0),
            result.scroll_slot_array,
            result.re_type_upgrade.unwrap_or(0)
        ),
        (false, 0, 0, Some(vec![1]), 0)
    );
}

/// K319: the item a failure destroys is kept for the Gift of Reclamation in the same transaction, whole; a
/// success keeps nothing. The test content's bracers have no `BuyPrice`, so the buy-back costs nothing here
/// (the price rule: `ro_game::item_recovery` unit tests).
#[tokio::test]
async fn a_failure_keeps_the_destroyed_item_and_a_success_keeps_nothing() {
    use ro_db::{RecoverableSource, RecoveryWrite};
    let mut s = smith().await;
    s.set_items(&bracers_6());
    let job = s.attempt(&anvil(1, 0, &[1]), 7_501);
    let record = s.answer(job, Ok(()));
    let Some(RecoveryWrite::Keep(kept)) = &record.recovery else {
        panic!("the failure keeps nothing: {:?}", record.recovery);
    };
    let rows: Vec<_> = kept
        .iter()
        .map(|kept| {
            (
                kept.source,
                kept.item.serial,
                kept.item.item_id,
                kept.item.amount,
                kept.item.duration,
                kept.sale_price,
                kept.price,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [(
            RecoverableSource::LostInUpgrade,
            1,
            BRACERS_6.0,
            1,
            BRACERS_DURATION,
            0,
            0
        )]
    );

    let mut s = smith().await;
    s.set_items(&bracers_6());
    let job = s.attempt(&anvil(1, 0, &[1]), 1);
    let record = s.answer(job, Ok(()));
    assert!(is_7(&s), "vacuum guard: the success happened");
    assert_eq!(record.recovery, None);
}

/// The shards of a rare item from +6 on: exactly the needed pieces are taken, over two stacks, and only
/// they get an inventory record of their own.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet
#[tokio::test]
async fn the_shards_are_taken_by_count_and_told_by_the_server() {
    let mut s = smith().await;
    s.set_items(&[
        (0, held(1, RARE_6, 1)),
        (1, held(2, RARE_SCROLL, 1)),
        (2, held(3, RARE_SHARD, 1)),
        (3, held(4, RARE_SHARD, 5)),
    ]);
    let mark = s.mark();
    let job = s.attempt(&anvil(1, 0, &[1, 2, 3]), 6_000);
    s.answer(job, Ok(()));
    assert_eq!(
        s.state(),
        [(0, 1, RARE_7.0, 1), (3, 4, RARE_SHARD.0, 4)],
        "two shards: the single one and one of the five"
    );
    let robbed: Vec<_> = s
        .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
        .into_iter()
        .map(|p| (p.slot, p.amount.unwrap_or(0), p.is_remove))
        .collect();
    assert_eq!(robbed, [(Some(2), 0, true), (Some(3), 4, false)]);
}

/// Refinement, the refined grade, restoration and enchant give the items their names say; a scroll of a
/// higher class upgrades a common item too.
#[tokio::test]
async fn every_operation_gives_its_own_result() {
    for (item, scroll, gold, result) in [
        (EPIC_7, REFINEMENT_SCROLL, 120_000, REFINED_7_1),
        (REFINED_7_1, REFINED_SCROLL, 250_000, REFINED_7_2),
        (REFINED_7_1, RESTORATION_SCROLL, 250_000, EPIC_7),
        (BRACERS_1, STRENGTH_SCROLL, 250_000, STRONG_BRACERS_1),
        (BRACERS_1, RARE_SCROLL, 800, BRACERS_2),
    ] {
        let mut s = smith().await;
        s.set_items(&[(4, held(1, item, 1)), (9, held(2, scroll, 1))]);
        let job = s.attempt(&anvil(1, 4, &[9]), 0);
        s.answer(job, Ok(()));
        assert_eq!(s.state(), [(4, 1, result.0, 1)], "{item:?} {scroll:?}");
        assert_eq!(s.player().gold.0, GOLD - gold, "{item:?} {scroll:?}");
    }
}

/// What belongs to the item stays with it: the runes and the test-shop mark; a `SOULBOUNDLOCK` item is
/// bound by the success, and the client gets its slot again, since no result record carries a flag.
#[tokio::test]
async fn an_upgraded_item_keeps_its_runes_and_an_item_that_binds_is_bound() {
    let rune = RuneSlot {
        is_open: true,
        kind: ERuinType::Lock,
        value: 7,
        ..RuneSlot::default()
    };
    for (flag, after) in [
        (ItemFlag::ItemFlagSoulboundlock, ItemFlag::ItemFlagSoulbound),
        (ItemFlag::ItemFlagNone, ItemFlag::ItemFlagNone),
    ] {
        let mut s = smith().await;
        let mut item = held(1, BRACERS_6, 1);
        item.flag = flag;
        item.duration = 17;
        item.runes[1] = rune;
        item.is_test_shop_item = true;
        s.set_items(&[(0, item), (1, held(2, COMMON_SCROLL, 1))]);
        let mark = s.mark();
        let job = s.attempt(&anvil(1, 0, &[1]), 0);
        s.answer(job, Ok(()));
        let upgraded = s.item(0);
        assert_eq!(
            (
                upgraded.item,
                upgraded.flag,
                upgraded.duration,
                upgraded.runes,
                upgraded.is_test_shop_item
            ),
            (BRACERS_7, after, BRACERS_7_DURATION, item.runes, true)
        );
        let refreshed = s.calls::<pawn::ClientReceiveLootParams>(mark);
        assert_eq!(refreshed.len(), usize::from(flag != after), "{flag:?}");
        let result: pawn::ClinetUprageItemSonucParams = s.one(mark);
        assert_eq!(result.ruin_slot.unwrap().slot2.slot_value, 7);
    }
}

/// Arcana adds the booster part of the rate (10 points at +6), a guaranteed scroll of the right grade
/// makes the roll 10000 succeed; either is used up.
#[tokio::test]
async fn a_booster_raises_the_chance_and_is_used_up() {
    for (booster, roll, succeeds) in [
        (ARCANA, 8_500, true),
        (ARCANA, 8_501, false),
        (GUARANTEED, 10_000, true),
    ] {
        let mut s = smith().await;
        let [item, scroll] = bracers_6();
        s.set_items(&[item, scroll, (2, held(3, booster, 1))]);
        let job = s.attempt(&anvil(1, 0, &[1, 2]), roll);
        s.answer(job, Ok(()));
        assert_eq!(is_7(&s), succeeds, "{booster:?} {roll}");
        assert!(
            s.state().iter().all(|row| row.0 != 2),
            "the booster is gone"
        );
    }
}

/// A guaranteed scroll of another grade, a booster of the refined classes and one that adds nothing are
/// refused before anything is used up.
#[tokio::test]
async fn a_booster_that_does_not_work_here_is_refused() {
    let mut wrong_grade = held(3, GUARANTEED, 1);
    wrong_grade.duration = 8;
    let low = (0, held(1, BRACERS_1, 1));
    let high = (0, held(1, BRACERS_6, 1));
    for (item, booster) in [
        (high, wrong_grade),
        (high, held(3, LUCKY_CHARM, 1)),
        (high, held(3, GUARANTEED_REFINED, 1)),
        (low, held(3, ARCANA, 1)),
    ] {
        let mut s = smith().await;
        s.set_items(&[item, (1, held(2, COMMON_SCROLL, 1)), (2, booster)]);
        let before = s.state();
        let mark = s.mark();
        s.send(&anvil(1, 0, &[1, 2]));
        s.no_job();
        assert_eq!(s.state(), before);
        let error: pawn::ClinetUprageErrorParams = s.one(mark);
        assert_eq!(
            error.error_code,
            Some(u8::from(Code::UpgradeBoosterNotUseable)),
            "{booster:?}"
        );
    }
}

/// The paid chance: the most gold buys 10 % of the 75 %, half of it half; the gold goes with the fee in
/// the one transaction.
#[tokio::test]
async fn the_paid_chance_is_computed_from_the_price_not_from_the_percentage_sent() {
    for (price, chance) in [(100_000_000, 8_250), (50_000_000, 7_875), (0, 7_500)] {
        for (roll, succeeds) in [(chance, true), (chance + 1, false)] {
            let mut s = smith().await;
            s.set_items(&bracers_6());
            s.player_mut().gold = Gold(200_000_000);
            let mut request = anvil(1, 0, &[1]);
            request.price_type = Some(SpinBoardPriceType::PriceGold);
            request.price_value = Some(price);
            // A lie: the server reads no percentage.
            request.ex_booster_percentage = Some(1.0);
            let job = s.attempt(&request, roll);
            let record = s.answer(job, Ok(()));
            assert_eq!(record.gold.unwrap().delta.get(), -8_000 - i64::from(price));
            assert_eq!(is_7(&s), succeeds, "{price} {roll}");
        }
    }
}

/// P9-481 (G-P4-61, plan Phase 7 Task 7): the paid chance takes battle points with the attempt, in its one
/// transaction and not in gold; a player without them is refused before anything is taken. 75,000 points
/// buy the most, 10 % of the 75 %, as the most gold does.
#[tokio::test]
async fn paid_chance_takes_points_with_the_attempt() {
    use ro_db::RewardWrite;
    let mut s = smith().await;
    s.set_items(&bracers_6());
    s.player_mut().gold = Gold(200_000_000);
    s.player_mut().loyalty = 74_999;
    let mut request = anvil(1, 0, &[1]);
    request.price_type = Some(SpinBoardPriceType::PriceBattlePoint);
    request.price_value = Some(75_000);
    let before = s.state();
    let mark = s.mark();
    s.send(&request);
    s.no_job();
    assert_eq!(s.state(), before);
    let error: pawn::ClinetUprageErrorParams = s.one(mark);
    assert_eq!(
        error.error_code,
        Some(u8::from(Code::UpgradeBoosterNotUseable)),
        "one point short"
    );
    s.player_mut().loyalty = 80_000;
    let job = s.attempt(&request, 8_250);
    assert_eq!(s.player().loyalty, 5_000, "held with the attempt");
    let record = s.answer(job, Ok(()));
    assert_eq!(
        record.gold.unwrap().delta.get(),
        -8_000,
        "only the fee is gold"
    );
    match record.reward.as_deref() {
        Some(RewardWrite::Points { price, spin: None }) => {
            assert_eq!((price.battle_points, price.experience), (75_000, 0));
        }
        other => panic!("no price in points: {other:?}"),
    }
    assert!(is_7(&s), "the bought chance holds the roll of 8,250");
    assert_eq!(s.player().loyalty, 5_000, "paid once");
}

/// P9-327 (audit B-4): the paid chance is computed exactly, `base × maximum_bonus × price / (maximum_price ×
/// 100)` truncated. 4,400,000 of 100,000,000 buys exactly 33 ten-thousandths of the 75 % (7500 × 10 ×
/// 4,400,000 / 10,000,000,000); computed in floats it came out 32. The boundary of the first
/// ten-thousandth: 133,334 buys one (1.000005), 133,333 none (0.9999975), and such a price is refused.
#[tokio::test]
async fn the_paid_chance_is_exact_where_floats_lose_a_ten_thousandth() {
    for (price, chance) in [(4_400_000, 7_533), (133_334, 7_501)] {
        for (roll, succeeds) in [(chance, true), (chance + 1, false)] {
            let mut s = smith().await;
            s.set_items(&bracers_6());
            s.player_mut().gold = Gold(200_000_000);
            let mut request = anvil(1, 0, &[1]);
            request.price_type = Some(SpinBoardPriceType::PriceGold);
            request.price_value = Some(price);
            let job = s.attempt(&request, roll);
            s.answer(job, Ok(()));
            assert_eq!(is_7(&s), succeeds, "{price} {roll}");
        }
    }
    let mut s = smith().await;
    s.set_items(&bracers_6());
    s.player_mut().gold = Gold(200_000_000);
    let before = s.state();
    let mut request = anvil(1, 0, &[1]);
    request.price_type = Some(SpinBoardPriceType::PriceGold);
    request.price_value = Some(133_333);
    let mark = s.mark();
    s.send(&request);
    s.no_job();
    assert_eq!((s.state(), s.player().gold.0), (before, 200_000_000));
    let error: pawn::ClinetUprageErrorParams = s.one(mark);
    assert_eq!(
        error.error_code,
        Some(u8::from(Code::UpgradeBoosterNotUseable)),
        "a price that buys no ten-thousandth"
    );
}

/// A booster or a price that cannot raise the chance is refused before anything is taken (guessed): the
/// chance is certain already, or the price is too small for one ten-thousandth.
#[tokio::test]
async fn what_cannot_raise_the_chance_is_not_taken() {
    const GOLD_KIND: SpinBoardPriceType = SpinBoardPriceType::PriceGold;
    let mut cases = 0;
    for (item, booster, price, worn) in [
        // Certain by its own rate, whose booster part is not 0.
        (BRACERS_2, Some(ARCANA), 0, 0),
        (BRACERS_2, None, 100_000_000, 0),
        // Certain by the guaranteed scroll, or by the worn bonus.
        (BRACERS_6, Some(GUARANTEED), 100_000_000, 0),
        (BRACERS_6, Some(ARCANA), 0, 34),
        (BRACERS_6, Some(GUARANTEED), 0, 34),
        (BRACERS_6, None, 1_000_000, 34),
        // 10 % x 1 / 100,000,000 of 75 %.
        (BRACERS_6, None, 1, 0),
        // Either of the two is enough for the cap.
        (BRACERS_6, Some(ARCANA), 100_000_000, 25),
        // The price (95 + 9.5 %) is enough, the booster (95 + 1 %) is not: it alone is of no use.
        (BRACERS_1, Some(ARCANA), 100_000_000, 0),
    ] {
        let mut s = smith().await;
        // The enchant is the one upgrade of the +1 that is not certain.
        let scroll = if item == BRACERS_1 {
            STRENGTH_SCROLL
        } else {
            COMMON_SCROLL
        };
        let mut items = vec![(0, held(1, item, 1)), (1, held(2, scroll, 1))];
        items.extend(booster.map(|booster| (2, held(3, booster, 1))));
        s.set_items(&items);
        s.player_mut().gold = Gold(200_000_000);
        s.player_mut().derived.gear.set.upgrade_rate = worn;
        let before = s.state();
        let laid: &[u8] = if booster.is_some() { &[1, 2] } else { &[1] };
        let mut request = anvil(1, 0, laid);
        request.price_type = Some(GOLD_KIND);
        request.price_value = Some(price);
        let mark = s.mark();
        s.send(&request);
        s.no_job();
        assert_eq!((s.state(), s.player().gold.0), (before, 200_000_000));
        let error: pawn::ClinetUprageErrorParams = s.one(mark);
        assert_eq!(
            error.error_code,
            Some(u8::from(Code::UpgradeBoosterNotUseable)),
            "{item:?} {booster:?} {price} {worn}"
        );
        cases += 1;
    }
    assert_eq!(cases, 9);
    // Vacuum guard: booster and price together, each with room for its part: 75 + 10 + 7.5 %.
    for (roll, succeeds) in [(9_250, true), (9_251, false)] {
        let mut s = smith().await;
        let [item, scroll] = bracers_6();
        s.set_items(&[item, scroll, (2, held(3, ARCANA, 1))]);
        s.player_mut().gold = Gold(200_000_000);
        let mut request = anvil(1, 0, &[1, 2]);
        request.price_type = Some(GOLD_KIND);
        request.price_value = Some(100_000_000);
        let job = s.attempt(&request, roll);
        s.answer(job, Ok(()));
        assert_eq!(is_7(&s), succeeds, "{roll}");
    }
}

/// Type 2 only shows the result: nothing is taken, no attempt starts and no cooldown either.
// covers: rpc:ModularPlayerCharacter_C.ClinetUprageItemPreview
#[tokio::test]
async fn a_preview_changes_nothing() {
    let mut s = smith().await;
    s.set_items(&bracers_6());
    let before = s.state();
    for _ in 0..2 {
        let mark = s.mark();
        s.send(&anvil(2, 0, &[1]));
        s.no_job();
        assert_eq!(
            s.names(mark),
            ["Client_UpgradeResultCallback", "ClinetUprageItemPreview"]
        );
        let preview: pawn::ClinetUprageItemPreviewParams = s.one(mark);
        assert_eq!(preview.new_item_id, Some(BRACERS_7.0));
    }
    assert_eq!((s.state(), s.player().gold.0), (before, GOLD));
    // Vacuum guard: the same request with type 1 starts at once.
    let _job = s.attempt(&anvil(1, 0, &[1]), 0);
}

/// The worn upgrade bonus raises the chance in percent of it.
#[tokio::test]
async fn the_worn_upgrade_bonus_raises_the_chance() {
    for (bonus, roll, succeeds) in [(1, 7_575, true), (1, 7_576, false), (0, 7_501, false)] {
        let mut s = smith().await;
        s.set_items(&bracers_6());
        s.player_mut().derived.gear.set.upgrade_rate = bonus;
        let job = s.attempt(&anvil(1, 0, &[1]), roll);
        s.answer(job, Ok(()));
        assert_eq!(is_7(&s), succeeds, "{bonus} {roll}");
    }
}

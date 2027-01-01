//! Sales at the ported price as Exchanges, with the anti-dupe rules; the official shop values and a
//! malformed shop call.

use super::*;

// ---------------------------------------------------------------- sales

// covers: rpc:ModularPlayerCharacter_C.SendServerShopSelling
#[tokio::test]
async fn sell_pays_the_ported_price() {
    let mut s = shop().await;
    s.set(
        &[
            (0, ItemInstance::plain(ItemSerial(1), KNIFE, 1, 4000)),
            (1, stack(2, POTION, 10)),
        ],
        Gold(1000),
    );
    let mark = s.mark();
    s.sell(&[(KNIFE, 0, 1), (POTION, 1, 4)]);
    let job = s.next_job();
    // 7680 for the knife (38400 / 5, durability aside), 4 × 40 for the potions.
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(7840));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 8840);
    assert_eq!(s.state(), [(1, POTION.0, 6)]);
    // The official order: the removals, then the gold record (official session §11).
    assert_eq!(
        s.names(mark),
        [
            "UpdateInventoryNativeRobItemClinet",
            "UpdateInventoryNativeRobItemClinet",
            "ChangeGoldClinetSend"
        ]
    );
    assert_eq!(s.gold_changes(mark), [(2, 7840, 8840)]);
}

/// K319: every line of a single item a sale sells is kept for a buy-back in the sale's own transaction: the
/// pieces sold, the gold they paid, the same gold as the price of the buy-back. A stackable item (the potions)
/// is never kept (official forum F 31073: arrows, potions and fish cannot be recovered).
#[tokio::test]
async fn a_sale_keeps_every_line_of_a_single_item_for_a_buy_back() {
    use ro_db::{RecoverableSource, RecoveryWrite};
    let mut s = shop().await;
    s.set(
        &[
            (0, ItemInstance::plain(ItemSerial(1), KNIFE, 1, 4000)),
            (1, stack(2, POTION, 10)),
        ],
        Gold(1000),
    );
    s.sell(&[(KNIFE, 0, 1), (POTION, 1, 4)]);
    let job = s.next_job();
    let Some(RecoveryWrite::Keep(kept)) = &job.record.recovery else {
        panic!("the sale keeps nothing: {:?}", job.record.recovery);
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
        [(RecoverableSource::Sold, 1, KNIFE.0, 1, 4000, 7680, 7680)],
        "the potions are stackable: not kept"
    );
    // The sale pays both lines all the same.
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(7680 + 160));
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 8840);

    // A sale of stackable items alone keeps nothing.
    s.set(&[(1, stack(3, POTION, 10))], Gold(1000));
    s.sell(&[(POTION, 1, 4)]);
    let job = s.next_job();
    assert_eq!(job.record.recovery, None, "a stackable sale is not kept");
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(160));
}

// covers: rpc:ModularPlayerCharacter_C.SellingError
#[tokio::test]
async fn sell_of_a_slot_that_holds_another_item_is_refused_and_recorded() {
    let mut s = shop().await;
    s.set(&[(0, stack(1, POTION, 10))], Gold(1000));
    let mark = s.mark();
    // The client names a falchion in the potion's slot (anti-spoof).
    s.sell(&[(FALCHION, 0, 1)]);
    assert_eq!(
        s.selling_errors(mark),
        [SellingErrorCode::SlotHoldsAnotherItem]
    );
    assert_eq!(s.violations("unexpected_message"), 1.0);
    s.no_job();
    assert_eq!(s.gold(), 1000);
    // A slot named twice is malformed: refused before anything else.
    s.sell(&[(POTION, 0, 5), (POTION, 0, 5)]);
    assert_eq!(s.violations("malformed_packet"), 1.0);
    s.no_job();
}

#[tokio::test]
async fn full_price_items_buy_and_sell_equal() {
    let mut s = shop().await;
    s.set(&[], Gold(100_000));
    s.buy(&[(STILETTO, 1)]);
    s.commit();
    assert_eq!(s.gold(), 58_000);
    s.sell(&[(STILETTO, 0, 1)]);
    s.commit();
    assert_eq!(
        s.gold(),
        100_000,
        "a SellPrice-1 item sells at its BuyPrice"
    );
}

#[tokio::test]
async fn test_shop_item_sale_is_refused_and_recorded() {
    let mut s = shop().await;
    s.set(
        &[(
            0,
            ItemInstance {
                is_test_shop_item: true,
                ..ItemInstance::plain(ItemSerial(1), SWORD, 1, 0)
            },
        )],
        Gold(1000),
    );
    let mark = s.mark();
    s.sell(&[(SWORD, 0, 1)]);
    assert_eq!(s.selling_errors(mark), [SellingErrorCode::NotSellable]);
    assert_eq!(s.violations("unexpected_message"), 1.0);
    s.no_job();
    assert_eq!(s.state(), [(0, SWORD.0, 1)]);
}

#[tokio::test]
async fn gold_at_the_cap_refuses_a_sale() {
    let mut s = shop().await;
    s.set(&[(0, stack(1, POTION, 10))], CAP);
    let mark = s.mark();
    s.sell(&[(POTION, 0, 1)]);
    assert_eq!(s.selling_errors(mark), [SellingErrorCode::GoldAboveCap]);
    s.no_job();
    assert_eq!(s.gold(), CAP.0, "refused, never clamped");
}

#[tokio::test]
async fn sale_that_would_carry_gold_above_the_cap_answers_code_4() {
    let mut s = shop().await;
    s.set(
        &[(0, ItemInstance::plain(ItemSerial(1), KNIFE, 1, 0))],
        Gold(CAP.0 - 7679),
    );
    let mark = s.mark();
    s.sell(&[(KNIFE, 0, 1)]);
    assert_eq!(s.selling_errors(mark), [SellingErrorCode::GoldAboveCap]);
    s.no_job();
    // One gold less and the knife's 7680 fit exactly.
    s.player_mut().gold = Gold(CAP.0 - 7680);
    s.sell(&[(KNIFE, 0, 1)]);
    s.commit();
    assert_eq!(s.gold(), CAP.0);
}

/// Anti-dupe (spec 11.4, K145) on a sale: a refused commit changes nothing and answers
/// `SellingError(112)`; an unknown outcome disconnects the player; a pending sale holds the
/// handover and makes the player busy for a second sale of the same slot.
#[tokio::test]
async fn a_sale_keeps_the_anti_dupe_rules() {
    let items = [(0, stack(1, POTION, 10))];
    // A refused commit.
    let mut s = shop().await;
    s.set(&items, Gold(1000));
    let mark = s.mark();
    s.sell(&[(POTION, 0, 10)]);
    let job = s.next_job();
    // The pending sale: a second sale of the same pieces is refused (busy), never doubled.
    s.sell(&[(POTION, 0, 10)]);
    s.no_job();
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    s.h.tick();
    assert_eq!(s.state(), [(0, POTION.0, 10)]);
    assert_eq!(s.gold(), 1000);
    assert!(!s.player().inventory.has_locks());
    assert_eq!(
        s.selling_errors(mark),
        [SellingErrorCode::SellerBusy, SellingErrorCode::SellerBusy]
    );
    assert!(s.calls::<pawn::ChangeGoldClinetSendParams>(mark).is_empty());

    // An unknown outcome: disconnected, nothing announced.
    let mut s = shop().await;
    s.set(&items, Gold(1000));
    let mark = s.mark();
    s.sell(&[(POTION, 0, 10)]);
    s.next_job().done.send(Err(ItemTxnFailure::Lost)).unwrap();
    s.h.tick();
    assert_eq!(s.h.instance.player_count(), 0, "disconnected");
    assert!(s.names(mark).is_empty());

    // A pending sale holds the handover.
    let mut s = shop().await;
    s.set(&items, Gold(1000));
    s.sell(&[(POTION, 0, 10)]);
    let sale = s.next_job();
    s.h.input(InstanceInput::PlayerLeave {
        character: s.h.character,
        admission: s.h.admission,
        reason: LeaveReason::Transfer,
    });
    assert_eq!(s.h.instance.player_count(), 1, "the handover waits");
    sale.done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!(s.h.instance.player_count(), 0);
}

/// The official shop values of the session 2026-12-12 (`official-session-mining.md` §11; gold and
/// item numbers are game data): 1 arrow for 2 from 1,663,868; 100 more onto the stack; 1 arrow sold
/// for nothing (the amount is not sent); a `Falchion (+1)` sold for 129,600.
#[tokio::test]
async fn official_shop_values_are_reproduced() {
    let mut s = shop().await;
    s.set(
        &[(1, ItemInstance::plain(ItemSerial(9), FALCHION, 1, 7922))],
        Gold(1_663_868),
    );
    let mark = s.mark();
    s.buy(&[(ARROW, 1)]);
    s.commit();
    assert_eq!(s.gold_changes(mark), [(1, 2, 1_663_866)]);
    let mark = s.mark();
    s.buy(&[(ARROW, 100)]);
    s.commit();
    assert_eq!(s.gold_changes(mark), [(1, 200, 1_663_666)]);
    let loot = s.calls::<pawn::ClientReceiveLootParams>(mark);
    assert_eq!(
        loot[0].new_item.as_ref().unwrap().amount,
        101,
        "the stack of 101"
    );
    let mark = s.mark();
    s.sell(&[(ARROW, 0, 1)]);
    s.commit();
    let changes = s.calls::<pawn::ChangeGoldClinetSendParams>(mark);
    assert_eq!(changes[0].type_value, Some(2));
    assert_eq!(
        changes[0].new_gold, None,
        "a sale worth nothing: newGold not sent"
    );
    let robbed = s.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark);
    assert_eq!(robbed[0].amount, Some(100));
    let mark = s.mark();
    s.sell(&[(FALCHION, 1, 1)]);
    s.commit();
    assert_eq!(s.gold_changes(mark), [(2, 129_600, 1_793_266)]);
}

#[tokio::test]
async fn a_malformed_shop_call_is_a_violation() {
    let mut s = shop().await;
    // A SendServerShopBuying whose element array is cut 40 bits short.
    let npc = s.npc(MERCHANT);
    let field = call(
        &buying(npc, &[(POTION, 1), (ARROW, 2)]),
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    let bits = field.num_bits();
    let bytes = field.finish(false);
    let mut cut = ro_bitstream::BitWriter::new();
    let mut r = ro_bitstream::BitReader::new(&bytes, bits);
    for _ in 0..bits.saturating_sub(40) {
        cut.write_bit(r.read_bit().unwrap());
    }
    s.pawn_rpcs(&[cut]);
    assert!(s.violations("malformed_packet") >= 1.0);
    s.no_job();
    assert!(s.state().is_empty());
}

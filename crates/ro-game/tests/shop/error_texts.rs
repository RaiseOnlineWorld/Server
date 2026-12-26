//! The code of every shop refusal against the text the client shows for it (P9-148): the shop window
//! `NpcSellTablo` renders `BuyingError(ErrorLog)` and `SellingError(ErrorLog)` through its event
//! `ShopError(ErrorCode)`, whose Select takes the raw code as its index
//! (`docs/phase-9/re-r3-p9-148-shop-error-text.md`). A refusal whose reason one of those texts names
//! answers that text's code; a refusal no text names answers a code the window has no text for (it
//! shows its default `UnkNow`), never a text that tells the player a false reason.

use super::*;
use ro_game::effect::Effect;
use ro_game::item::{ItemCall, TxnError};
use ro_game::shop::{ShopSide, refused};
use ro_game::unit::PlayerId;
use std::collections::BTreeSet;

/// The purchase texts of `NpcSellTablo.ShopError` by code (buy mode), the ship build's source
/// strings with their typos.
const BUY_TEXTS: [(i32, &str); 6] = [
    (1, "You can't carry more than 9999 of this item. "),
    (3, "You can't buy multiple amount of this item"),
    (4, "You can not exceed max weight"),
    (5, "You can not exceed max gold"),
    (6, "You don't have enough gold"),
    (7, "Your inventory is full"),
];

/// The sale texts of `NpcSellTablo.ShopError` by code (sell mode).
const SELL_TEXTS: [(i32, &str); 5] = [
    (1, "You can't carry more than 9999 of this item. "),
    (2, "You don't have enough amount"),
    (3, "You can't buy multiple amount of this item"),
    (4, "Max Gold "),
    (5, "You can't sell this item."),
];

/// The purchase codes the window has no text for (its default `UnkNow`).
const BUY_WITHOUT_TEXT: [i32; 2] = [111, 112];

/// The sale codes the window has no text for.
const SELL_WITHOUT_TEXT: [i32; 3] = [11, 111, 112];

/// Every inventory slot holds a sword.
fn full_inventory() -> Vec<(u16, ItemInstance)> {
    (0..Container::Inventory.slot_count())
        .map(|i| {
            (
                i,
                ItemInstance::plain(ItemSerial(i64::from(i) + 1), SWORD, 1, 0),
            )
        })
        .collect()
}

/// The raw purchase codes on the wire after `mark`.
fn buy_codes(s: &Shop, mark: usize) -> Vec<i32> {
    s.buying_errors(mark).into_iter().map(i32::from).collect()
}

/// The raw sale codes on the wire after `mark`.
fn sell_codes(s: &Shop, mark: usize) -> Vec<i32> {
    s.selling_errors(mark).into_iter().map(i32::from).collect()
}

/// The text the client shows for the raw `code`, `None` for its default.
fn text_of(texts: &[(i32, &'static str)], code: i32) -> Option<&'static str> {
    texts
        .iter()
        .find(|(listed, _)| *listed == code)
        .map(|(_, text)| *text)
}

// covers: rpc:ModularPlayerCharacter_C.BuyingError
#[tokio::test]
async fn every_purchase_refusal_answers_the_code_whose_text_names_its_reason() {
    let mut s = shop().await;
    let mut seen = BTreeSet::new();
    let mut step = |s: &mut Shop, lines: &[(ItemId, i32)], want: i32, reason: &str| {
        let mark = s.mark();
        s.buy(lines);
        assert_eq!(buy_codes(s, mark), [want], "{reason}");
        s.no_job();
        seen.insert(want);
    };

    // 1 "You can't carry more than 9999 of this item.": a count above 9999.
    s.set(&[], Gold(1000));
    step(&mut s, &[(POTION, 10_000)], 1, "a count above 9999");
    // 3 "You can't buy multiple amount of this item": two swords, which do not stack.
    s.set(&[], Gold(100_000));
    step(&mut s, &[(SWORD, 2)], 3, "several pieces of a single item");
    // 4 "You can not exceed max weight": a sword of 30 with 20 left.
    s.set(&[], Gold(100_000));
    s.player_mut().weight.maximum = 20;
    step(&mut s, &[(SWORD, 1)], 4, "the weight");
    // 5 "You can not exceed max gold": two lines of 1,500,000,000 pass 2,100,000,000 together.
    s.set(&[], CAP);
    step(
        &mut s,
        &[(INGOT, 2), (INGOT, 2)],
        5,
        "a total above the carry cap",
    );
    // 6 "You don't have enough gold": a potion of 200 with 199.
    s.set(&[], Gold(199));
    step(&mut s, &[(POTION, 1)], 6, "not enough gold");
    // 7 "Your inventory is full": every slot holds a sword.
    s.set(&full_inventory(), Gold(1000));
    s.player_mut().weight.maximum = i32::MAX;
    step(&mut s, &[(POTION, 1)], 7, "no free slot");
    // 112, no text: a busy buyer (a merchant stall) and a dead one.
    s.set(&[], Gold(1000));
    s.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
    step(&mut s, &[(POTION, 1)], 112, "a busy buyer");
    s.player_mut().activity.merchant = MerchantState::MerchantStateNone;
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    step(&mut s, &[(POTION, 1)], 112, "a dead buyer");
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserStanding;

    // Vacuum guard: every code the window has a text for was answered, and each answer was a
    // listed code (R-TEST-3).
    let texted: BTreeSet<i32> = BUY_TEXTS.iter().map(|(code, _)| *code).collect();
    assert_eq!(texted.len(), 6);
    let answered: BTreeSet<i32> = seen
        .iter()
        .copied()
        .filter(|c| texted.contains(c))
        .collect();
    assert_eq!(answered, texted);
    for code in &seen {
        assert!(
            texted.contains(code) || BUY_WITHOUT_TEXT.contains(code),
            "code {code} is not a client code"
        );
        assert!(BuyingErrorCode::try_from(*code).is_ok(), "code {code}");
    }
    assert_eq!(text_of(&BUY_TEXTS, 112), None);
    assert_eq!(text_of(&BUY_TEXTS, 6), Some("You don't have enough gold"));
}

// covers: rpc:ModularPlayerCharacter_C.SellingError
#[tokio::test]
async fn every_sale_refusal_answers_the_code_whose_text_names_its_reason() {
    let mut s = shop().await;
    let mut seen = BTreeSet::new();
    let mut step = |s: &mut Shop, lines: &[(ItemId, i32, i32)], want: i32, reason: &str| {
        let mark = s.mark();
        s.sell(lines);
        assert_eq!(sell_codes(s, mark), [want], "{reason}");
        s.no_job();
        seen.insert(want);
    };
    let potions = [(0, stack(1, POTION, 5))];

    // 1 "You can't carry more than 9999 of this item.": a count above 9999.
    s.set(&potions, Gold(1000));
    step(&mut s, &[(POTION, 0, 10_000)], 1, "a count above 9999");
    // 2 "You don't have enough amount": six of five potions.
    s.set(&potions, Gold(1000));
    step(
        &mut s,
        &[(POTION, 0, 6)],
        2,
        "more pieces than the slot holds",
    );
    // ... and the slot named twice, whose lines together ask for more than it holds.
    s.set(&potions, Gold(1000));
    step(
        &mut s,
        &[(POTION, 0, 3), (POTION, 0, 3)],
        2,
        "a slot named twice",
    );
    // 3 "You can't buy multiple amount of this item" (the sell mode's own copy): two of a knife held
    // as three pieces, which does not stack.
    s.set(
        &[(0, ItemInstance::plain(ItemSerial(1), KNIFE, 3, 0))],
        Gold(1000),
    );
    step(
        &mut s,
        &[(KNIFE, 0, 2)],
        3,
        "several pieces of a single item",
    );
    // 4 "Max Gold ": the gold at the carry cap.
    s.set(&potions, CAP);
    step(&mut s, &[(POTION, 0, 1)], 4, "the gold above the carry cap");
    // 5 "You can't sell this item.": a NotSelling flag, and a test-shop item (K59).
    s.set(
        &[(
            0,
            ItemInstance {
                flag: ItemFlag::ItemFlagNotSelling,
                ..stack(1, ARROW, 10)
            },
        )],
        Gold(1000),
    );
    step(&mut s, &[(ARROW, 0, 1)], 5, "a flag that never sells");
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
    step(&mut s, &[(SWORD, 0, 1)], 5, "a test-shop item");
    // 11, no text: the slot holds another item (a falchion named in the potions' slot).
    s.set(&potions, Gold(1000));
    step(
        &mut s,
        &[(FALCHION, 0, 1)],
        11,
        "the slot holds another item",
    );
    // 112, no text: a busy seller.
    s.set(&potions, Gold(1000));
    s.player_mut().activity.merchant = MerchantState::MerchantStateSelling;
    step(&mut s, &[(POTION, 0, 1)], 112, "a busy seller");
    s.player_mut().activity.merchant = MerchantState::MerchantStateNone;

    // Vacuum guard: every code the window has a text for was answered (R-TEST-3).
    let texted: BTreeSet<i32> = SELL_TEXTS.iter().map(|(code, _)| *code).collect();
    assert_eq!(texted.len(), 5);
    let answered: BTreeSet<i32> = seen
        .iter()
        .copied()
        .filter(|c| texted.contains(c))
        .collect();
    assert_eq!(answered, texted);
    for code in &seen {
        assert!(
            texted.contains(code) || SELL_WITHOUT_TEXT.contains(code),
            "code {code} is not a client code"
        );
        assert!(SellingErrorCode::try_from(*code).is_ok(), "code {code}");
    }
    assert_eq!(text_of(&SELL_TEXTS, 11), None);
}

/// A refusal of the item core that the shop checks do not name is a server fault: no text of the
/// window names it, so it answers 112 (the window's default text), as a refused commit of the same
/// Exchange does, never "9999" or "cannot sell" for an item that may well be sold.
#[test]
fn a_server_fault_answers_a_code_the_window_has_no_text_for() {
    let (player, _) = lone_player(&[], Gold(1000));
    let faults = [
        TxnError::ReasonMismatch,
        TxnError::InvalidSerial,
        TxnError::ForbiddenFlag,
        TxnError::StackOverflow,
    ];
    let mut checked = 0;
    for fault in faults {
        let refusal = ShopRefusal::of_planner(fault);
        assert_eq!(refusal, ShopRefusal::Planner(fault));
        for side in [ShopSide::Buy, ShopSide::Sell] {
            let codes: Vec<i32> = refused(&player, PlayerId::default(), side, refusal)
                .into_iter()
                .filter_map(|effect| match effect {
                    Effect::SendItemRpc {
                        call: ItemCall::BuyingError(params),
                        ..
                    } => params.error_log.map(i32::from),
                    Effect::SendItemRpc {
                        call: ItemCall::SellingError(params),
                        ..
                    } => params.error_log.map(i32::from),
                    _ => None,
                })
                .collect();
            assert_eq!(codes, [112], "{fault} on {side:?}");
            match side {
                ShopSide::Buy => assert_eq!(text_of(&BUY_TEXTS, codes[0]), None),
                ShopSide::Sell => assert_eq!(text_of(&SELL_TEXTS, codes[0]), None),
            }
            checked += 1;
        }
    }
    // Vacuum guard: both sides of every fault were answered.
    assert_eq!(checked, faults.len() * 2);
}

/// The texts the client shows name the reasons of the refusals mapped to them: each refusal of the
/// shop checks against its code, both sides (the causes no wire test above reaches included).
#[test]
fn each_refusal_cause_maps_to_the_code_of_its_text() {
    let at = inv(0);
    let buy = |r: ShopRefusal| r.buying_code().map(i32::from);
    let sell = |r: ShopRefusal| r.selling_code().map(i32::from);
    let cases: [(ShopRefusal, Option<i32>, Option<i32>); 26] = [
        // The client's own causes of 1 (its check sends 1 for every bad line).
        (ShopRefusal::BadCount(10_000), Some(1), Some(1)),
        (ShopRefusal::BadCount(0), Some(1), Some(1)),
        (ShopRefusal::EmptyRequest, Some(1), Some(1)),
        (ShopRefusal::UnknownItem(POTION), Some(1), Some(5)),
        (ShopRefusal::NotInList(POTION), Some(1), Some(5)),
        (ShopRefusal::NoPrice(POTION), Some(1), Some(5)),
        (ShopRefusal::WrongList(LIST), Some(1), Some(5)),
        // "not enough amount" (sale only).
        (ShopRefusal::NotEnoughPieces(at), Some(1), Some(2)),
        (ShopRefusal::DuplicateSlot(at), Some(1), Some(2)),
        (ShopRefusal::TooManyLines(99), Some(7), Some(2)),
        // "multiple amount".
        (ShopRefusal::NotCountable(SWORD), Some(3), Some(3)),
        // "max weight" (purchase only).
        (ShopRefusal::NoWeight, Some(4), Some(5)),
        // "max gold".
        (ShopRefusal::OverCap, Some(5), Some(4)),
        (ShopRefusal::Overflow, Some(5), Some(4)),
        (ShopRefusal::GoldCap, Some(5), Some(4)),
        // "not enough gold" (purchase only).
        (ShopRefusal::NoGold, Some(6), Some(5)),
        // "inventory full" (purchase only).
        (ShopRefusal::NoFreeSlot, Some(7), Some(5)),
        // "cannot sell this item" (sale only).
        (ShopRefusal::NotSellable(POTION), Some(1), Some(5)),
        (ShopRefusal::TestShopItem, Some(1), Some(5)),
        // No text: busy, dead, a pending exchange, the owner controller's flag, another item.
        (ShopRefusal::Busy, Some(112), Some(112)),
        (ShopRefusal::Dead, Some(112), Some(112)),
        (ShopRefusal::Locked(at), Some(112), Some(112)),
        (ShopRefusal::OwnerControllerBlocked, Some(111), Some(111)),
        (ShopRefusal::SlotHoldsAnotherItem(at), Some(1), Some(11)),
        (ShopRefusal::BadSlot(-1), Some(1), Some(11)),
        // A server fault: no text names it.
        (
            ShopRefusal::Planner(TxnError::ReasonMismatch),
            Some(112),
            Some(112),
        ),
    ];
    for (refusal, want_buy, want_sell) in cases {
        assert_eq!(buy(refusal), want_buy, "{refusal} (purchase)");
        assert_eq!(sell(refusal), want_sell, "{refusal} (sale)");
        if let Some(code) = want_buy {
            assert!(
                text_of(&BUY_TEXTS, code).is_some() || BUY_WITHOUT_TEXT.contains(&code),
                "{refusal}: purchase code {code}"
            );
        }
        if let Some(code) = want_sell {
            assert!(
                text_of(&SELL_TEXTS, code).is_some() || SELL_WITHOUT_TEXT.contains(&code),
                "{refusal}: sale code {code}"
            );
        }
    }
    // Vacuum guard: every code of both windows is reached by some cause.
    let bought: BTreeSet<i32> = cases.iter().filter_map(|(_, b, _)| *b).collect();
    let sold: BTreeSet<i32> = cases.iter().filter_map(|(_, _, s)| *s).collect();
    let all_buy: BTreeSet<i32> = BUY_TEXTS
        .iter()
        .map(|(code, _)| *code)
        .chain(BUY_WITHOUT_TEXT)
        .collect();
    let all_sell: BTreeSet<i32> = SELL_TEXTS
        .iter()
        .map(|(code, _)| *code)
        .chain(SELL_WITHOUT_TEXT)
        .collect();
    assert_eq!(bought, all_buy);
    assert_eq!(sold, all_sell);
}

//! The ported prices (`fpl` §6.5) and the checks of the client's bodies, and the interaction gate.

use super::*;

// ---------------------------------------------------------------- the ported prices (fpl §6.5)

#[test]
fn sell_unit_matches_the_client_examples() {
    assert_eq!(
        SELL_DIVISOR, 5,
        "the immediate of 0x1457CA9B0, never HDKO's 6"
    );
    // Carving Knife (+8): 38400 / 5.
    assert_eq!(sell_unit(38_400, 0), Some(7680));
    // ... with a premium ItemSellPercent of 10: 7680 + (10 × 7680) / 100.
    assert_eq!(sell_unit(38_400, 10), Some(8448));
    // Priest Leather Pants (+2), BuyPrice 880, premium 15: 176 + (15 × 176) / 100 = 176 + 26.
    assert_eq!(sell_unit(880, 15), Some(202));
    // Stiletto (+4), SellPrice 1: the full BuyPrice.
    assert_eq!(sell_unit_of(42_000, true, 0), Some(42_000));
    // The integer division truncates: an arrow (BuyPrice 2) sells for 0 (official session).
    assert_eq!(sell_unit(2, 0), Some(0));
    // Falchion (+1): 648000 / 5 = 129,600 (official session, durability 7922 of 8000).
    assert_eq!(sell_unit_of(648_000, false, 0), Some(129_600));
}

#[test]
fn buy_price_is_buy_price_times_pieces() {
    assert_eq!(buy_price(38_400, 3), Some(115_200));
    // The official purchases: 1 and 100 arrows at 2.
    assert_eq!(buy_price(2, 1), Some(2));
    assert_eq!(buy_price(2, 100), Some(200));
}

#[test]
fn product_that_wraps_in_32_bits_is_refused_not_copied() {
    // E-5: the client forms 1,400,000 × 3,068 in 32 bits and gets 232,704.
    let wrapped = 1_400_000_i32.wrapping_mul(3068);
    assert_eq!(wrapped, 232_704);
    assert_eq!(buy_price(1_400_000, 3068), None);
    assert_eq!(line_price(1_400_000, 3068), None);
    // The largest product that fits is taken.
    assert_eq!(line_price(i32::MAX, 1), Some(i64::from(i32::MAX)));
    // A purchase of it is refused before anything is planned.
    let (player, content) = lone_player(&[], Gold(2_000_000_000));
    let list = content.shops.list(LIST).unwrap();
    let lines = [ro_game::shop::BuyLine {
        item: SCROLL,
        count: 3068,
    }];
    assert_eq!(
        buy::check(&player, list, &lines, &content),
        Err(ShopRefusal::Overflow)
    );
}

#[test]
fn purchase_whose_total_exceeds_the_cap_is_refused() {
    // Two lines of 2 × 750,000,000 = 1,500,000,000 each fit 32 bits; their sum passes the
    // 2,100,000,000 bound of the client's check (E-5, code 5), whatever the gold.
    let (player, content) = lone_player(&[], Gold(2_100_000_000));
    let list = content.shops.list(LIST).unwrap();
    let line = ro_game::shop::BuyLine {
        item: INGOT,
        count: 2,
    };
    assert_eq!(
        buy::check(&player, list, &[line], &content),
        Ok(1_500_000_000)
    );
    let refused = buy::check(&player, list, &[line, line], &content);
    assert_eq!(refused, Err(ShopRefusal::OverCap));
    assert_eq!(
        refused.unwrap_err().buying_code(),
        Some(BuyingErrorCode::TotalAboveCap)
    );
}

/// WP-2.2, K412 (7): the kingdom's tax is paid on top of the price. The client's own check sums the price only (RE
/// 1c69bafcb), so gold that covers the price but not the tax passes it and is refused here with the answer of any
/// purchase the gold does not cover (`BuyingErrorCode` 6); with the tax covered the check names price and tax apart.
#[test]
fn the_kingdom_tax_is_paid_on_top_and_refused_as_too_little_gold() {
    use ro_game::world::ranking::kingdom::TaxRate;
    let line = ro_game::shop::BuyLine {
        item: INGOT,
        count: 2,
    };
    let three = TaxRate::new(3).unwrap();
    let (short, content) = lone_player(&[], Gold(1_544_999_999));
    let list = content.shops.list(LIST).unwrap();
    assert_eq!(
        buy::check(&short, list, &[line], &content),
        Ok(1_500_000_000),
        "the price alone is covered"
    );
    let refused = buy::check_taxed(&short, list, &[line], &content, three);
    assert_eq!(refused, Err(ShopRefusal::NoGold));
    assert_eq!(
        refused.unwrap_err().buying_code(),
        ShopRefusal::NoGold.buying_code(),
        "the same answer as any purchase without the gold"
    );
    let (paying, content) = lone_player(&[], Gold(1_545_000_000));
    let list = content.shops.list(LIST).unwrap();
    assert_eq!(
        buy::check_taxed(&paying, list, &[line], &content, three),
        Ok((1_500_000_000, 45_000_000))
    );
    assert_eq!(
        buy::check_taxed(&paying, list, &[line], &content, TaxRate::default()),
        Ok((1_500_000_000, 0))
    );
}

#[test]
fn sell_check_returns_the_client_codes_in_the_body_order() {
    let items = [
        (0, stack(1, POTION, 5)),
        (1, ItemInstance::plain(ItemSerial(2), SWORD, 1, 0)),
        (
            2,
            ItemInstance {
                flag: ItemFlag::ItemFlagNotSelling,
                ..stack(3, ARROW, 10)
            },
        ),
        // A single item stored as three pieces (not a stack): only code 3 refuses it.
        (3, ItemInstance::plain(ItemSerial(4), KNIFE, 3, 0)),
    ];
    let code = |player: &Player, content: &Content, lines: &[SellLine]| {
        sell::check(player, lines, content)
            .map_err(|r| r.selling_code().unwrap())
            .err()
    };
    let line = |item: ItemId, slot: u16, count: i32| SellLine {
        item,
        at: inv(slot),
        count,
    };
    let (mut player, content) = lone_player(&items, Gold(100));
    // 112: a busy seller (a merchant stall), before every line check.
    player.activity.merchant = MerchantState::MerchantStateSelling;
    assert_eq!(
        code(&player, &content, &[line(SWORD, 0, 0)]),
        Some(SellingErrorCode::SellerBusy)
    );
    // ... and a dead one.
    player.activity.merchant = MerchantState::MerchantStateNone;
    player.activity.posture = PlayerResHpType::PlayerUserDead;
    assert_eq!(
        code(&player, &content, &[line(POTION, 0, 1)]),
        Some(SellingErrorCode::SellerBusy)
    );
    player.activity.posture = PlayerResHpType::PlayerUserStanding;
    // 111: the owner controller's flag is an input of value 0 (porting rule 7): its cause maps to
    // the body's code.
    assert_eq!(
        ShopRefusal::OwnerControllerBlocked.selling_code(),
        Some(SellingErrorCode::OwnerControllerBlocked)
    );
    // 11 before 5 and 1: the slot holds another item (a sword named in the potion's slot, count 0).
    assert_eq!(
        code(&player, &content, &[line(SWORD, 0, 0)]),
        Some(SellingErrorCode::SlotHoldsAnotherItem)
    );
    // 5 before 1: a NotSelling flag with a count of 0.
    assert_eq!(
        code(&player, &content, &[line(ARROW, 2, 0)]),
        Some(SellingErrorCode::NotSellable)
    );
    // 1 before 2: a count of 0, and one above 9999.
    assert_eq!(
        code(&player, &content, &[line(POTION, 0, 0)]),
        Some(SellingErrorCode::BadCount)
    );
    assert_eq!(
        code(&player, &content, &[line(POTION, 0, 10_000)]),
        Some(SellingErrorCode::BadCount)
    );
    // 2 before 3: more pieces than the slot holds (two of the one sword).
    assert_eq!(
        code(&player, &content, &[line(POTION, 0, 6)]),
        Some(SellingErrorCode::NotEnoughPieces)
    );
    assert_eq!(
        code(&player, &content, &[line(SWORD, 1, 2)]),
        Some(SellingErrorCode::NotEnoughPieces)
    );
    // 3: several pieces of an item that does not stack.
    assert_eq!(
        code(&player, &content, &[line(KNIFE, 3, 2)]),
        Some(SellingErrorCode::NotCountable)
    );
    // 4: the gold after the sale above the cap; the running total of the earlier lines counts.
    player.gold = Gold(CAP.0 - 7680);
    assert_eq!(
        sell::check(&player, &[line(KNIFE, 3, 1)], &content),
        Ok(7680)
    );
    assert_eq!(
        code(&player, &content, &[line(POTION, 0, 1), line(KNIFE, 3, 1)]),
        Some(SellingErrorCode::GoldAboveCap)
    );
    // A valid sale: 40 for a potion (200 / 5), 7680 for the knife.
    player.gold = Gold(100);
    assert_eq!(
        sell::check(&player, &[line(POTION, 0, 1), line(KNIFE, 3, 1)], &content),
        Ok(7720)
    );
}

#[test]
fn each_refusal_cause_has_its_own_variant() {
    let at = inv(0);
    let all = [
        ShopRefusal::EmptyRequest,
        ShopRefusal::TooManyLines(99),
        ShopRefusal::BadSlot(-1),
        ShopRefusal::DuplicateSlot(at),
        ShopRefusal::UnknownNpc,
        ShopRefusal::NotAMerchant(0),
        ShopRefusal::OutOfRange {
            distance_cm: 1200.0,
            range_cm: 1100,
        },
        ShopRefusal::Busy,
        ShopRefusal::Dead,
        ShopRefusal::OwnerControllerBlocked,
        ShopRefusal::WrongList(LIST),
        ShopRefusal::UnknownItem(POTION),
        ShopRefusal::NotInList(POTION),
        ShopRefusal::NoPrice(POTION),
        ShopRefusal::BadCount(0),
        ShopRefusal::NotCountable(SWORD),
        ShopRefusal::Overflow,
        ShopRefusal::NoWeight,
        ShopRefusal::OverCap,
        ShopRefusal::NoGold,
        ShopRefusal::NoFreeSlot,
        ShopRefusal::SlotHoldsAnotherItem(at),
        ShopRefusal::NotSellable(POTION),
        ShopRefusal::TestShopItem,
        ShopRefusal::Locked(at),
        ShopRefusal::NotEnoughPieces(at),
        ShopRefusal::GoldCap,
        ShopRefusal::TestShopClosed,
        ShopRefusal::NotInTestShop(POTION),
        ShopRefusal::Planner(ro_game::item::TxnError::ReasonMismatch),
    ];
    // Every cause logs its own text: none hides behind another (HDKO's one "busy" code).
    let texts: std::collections::BTreeSet<String> = all.iter().map(ToString::to_string).collect();
    assert_eq!(texts.len(), all.len());
    // The client codes of the bodies.
    let buy = |r: ShopRefusal| r.buying_code().map(i32::from);
    let sell = |r: ShopRefusal| r.selling_code().map(i32::from);
    assert_eq!(buy(ShopRefusal::Busy), Some(112));
    assert_eq!(buy(ShopRefusal::OwnerControllerBlocked), Some(111));
    assert_eq!(buy(ShopRefusal::NotInList(POTION)), Some(1));
    assert_eq!(buy(ShopRefusal::NotCountable(SWORD)), Some(3));
    assert_eq!(buy(ShopRefusal::NoWeight), Some(4));
    assert_eq!(buy(ShopRefusal::OverCap), Some(5));
    assert_eq!(buy(ShopRefusal::NoGold), Some(6));
    assert_eq!(buy(ShopRefusal::NoFreeSlot), Some(7));
    assert_eq!(sell(ShopRefusal::Dead), Some(112));
    assert_eq!(sell(ShopRefusal::SlotHoldsAnotherItem(at)), Some(11));
    assert_eq!(sell(ShopRefusal::TestShopItem), Some(5));
    assert_eq!(sell(ShopRefusal::BadCount(0)), Some(1));
    assert_eq!(sell(ShopRefusal::NotEnoughPieces(at)), Some(2));
    assert_eq!(sell(ShopRefusal::NotCountable(SWORD)), Some(3));
    assert_eq!(sell(ShopRefusal::GoldCap), Some(4));
    // A far player hears NpcMesafeError, a request that names no merchant nothing.
    for silent in [
        ShopRefusal::OutOfRange {
            distance_cm: 1200.0,
            range_cm: 1100,
        },
        ShopRefusal::UnknownNpc,
        ShopRefusal::NotAMerchant(0),
    ] {
        assert_eq!(buy(silent), None);
        assert_eq!(sell(silent), None);
    }
}

#[test]
fn a_sale_of_an_item_with_a_negative_buy_price_is_refused() {
    // Task 23 review M-2: the client's body refuses only a `BuyPrice` of 0; a negative one would make
    // a "sale" that takes gold (`sell_unit(-500, 0)` is -100). The port refuses it like the purchase
    // does, with the body's code 5.
    let (player, content) = lone_player(&[(0, stack(1, NEGATIVE_PRICE, 5))], Gold(1000));
    let line = SellLine {
        item: NEGATIVE_PRICE,
        at: inv(0),
        count: 1,
    };
    assert_eq!(
        sell::check(&player, &[line], &content).map_err(|r| r.selling_code()),
        Err(Some(SellingErrorCode::NotSellable))
    );
    // The same player sells a potion of the list: the check itself is live.
    let (player, content) = lone_player(&[(0, stack(2, POTION, 5))], Gold(1000));
    let line = SellLine {
        item: POTION,
        at: inv(0),
        count: 1,
    };
    assert_eq!(sell::check(&player, &[line], &content), Ok(40));
}

// ---------------------------------------------------------------- the interaction gate

#[tokio::test]
async fn interaction_gate_refuses_a_dead_or_busy_player_an_unknown_npc_and_a_non_merchant() {
    let mut s = shop().await;
    let merchant = NpcActorRef(s.npc(MERCHANT));
    let quest = NpcActorRef(s.npc(QUEST));
    let unknown = NpcActorRef(ObjectRef::new(999_999));
    let check = |s: &Shop, npc: &NpcActorRef| {
        gate(
            s.instance_player(),
            npc,
            NpcFunction::Shop,
            &s.h.instance.view(),
            &s.content.mechanics,
        )
    };
    let placed = check(&s, &merchant).unwrap();
    assert_eq!(placed.npc, NpcId(MERCHANT_NPC));
    assert_eq!(placed.selling_group, LIST);
    assert_eq!(placed.position, MERCHANT_AT);
    assert_eq!(check(&s, &unknown), Err(InteractionRefusal::UnknownNpc));
    assert_eq!(
        check(&s, &quest),
        Err(InteractionRefusal::WrongFunction { npc_type: 0 })
    );
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    assert_eq!(check(&s, &merchant), Err(InteractionRefusal::Dead));
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserIsFish;
    assert_eq!(check(&s, &merchant), Err(InteractionRefusal::Busy));
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserStanding;
    s.player_mut().activity.merchant = MerchantState::MerchantStateBuying;
    assert_eq!(check(&s, &merchant), Err(InteractionRefusal::Busy));
    s.player_mut().activity.merchant = MerchantState::MerchantStateNone;

    // On the wire: the unknown NPC and the quest NPC are recorded and not answered; the dead
    // player hears code 112.
    let mark = s.mark();
    s.buy_from(unknown.0.clone(), &[(POTION, 1)]);
    s.buy_from(quest.0.clone(), &[(POTION, 1)]);
    assert!(s.names(mark).is_empty(), "{:?}", s.names(mark));
    assert_eq!(s.violations("unexpected_message"), 2.0);
    s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead;
    s.buy(&[(POTION, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::BuyerBusy]);
    s.no_job();
}

// covers: rpc:ModularPlayerCharacter_C.NpcMesafeError
#[tokio::test]
async fn buy_beyond_the_shop_distance_answers_npc_mesafe_error() {
    let mut s = shop().await;
    // 11.01 m from the merchant: NpcMesafeError, nothing planned, no violation.
    s.place(MERCHANT_AT + Vec3::new(0.0, 1101.0, 0.0));
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    assert_eq!(s.names(mark), ["NpcMesafeError"]);
    s.no_job();
    assert_eq!(s.violations("unexpected_message"), 0.0);
    // At 11 m the purchase is planned.
    s.place(MERCHANT_AT + Vec3::new(0.0, 1100.0, 0.0));
    s.buy(&[(POTION, 1)]);
    s.next_job();
}

#[tokio::test]
async fn buy_and_sell_share_the_interaction_gate() {
    let mut s = shop().await;
    s.set(&[(0, stack(1, POTION, 5))], Gold(1000));
    let quest = s.npc(QUEST);
    s.place(MERCHANT_AT + Vec3::new(0.0, 2000.0, 0.0));
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    s.sell(&[(POTION, 0, 1)]);
    assert_eq!(s.names(mark), ["NpcMesafeError", "NpcMesafeError"]);
    s.place(VIEWER);
    let mark = s.mark();
    s.buy_from(quest.clone(), &[(POTION, 1)]);
    s.sell_to(quest, &[(POTION, 0, 1)]);
    assert!(s.names(mark).is_empty());
    assert_eq!(s.violations("unexpected_message"), 2.0);
    s.no_job();
}

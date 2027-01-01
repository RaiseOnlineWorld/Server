//! The orders of the marketplace as a player makes them (Phase 6 Task 17): several at once, their figure in
//! the world, their limits, and the stalls the window lists beside them. The steps of a single order are in
//! `market.rs`.

use ro_game::social::market::{Alive, Merchant, MerchantLine};

use super::*;

fn sells(goods: &[(ItemInstance, u32, i64)], open_limit: usize) -> MarketCommand {
    let terms = OrderTerms {
        open_limit,
        ..TERMS
    };
    offer(NewLines::Sells(goods.to_vec()), terms)
}

fn wants(goods: &[(ItemId, u32, i64)]) -> MarketCommand {
    let terms = OrderTerms {
        open_limit: 16,
        ..TERMS
    };
    offer(NewLines::Buys(goods.to_vec()), terms)
}

/// One payment for all of them. The figure stands where they were made, shows what is left, stays when its
/// owner leaves, and is gone with the last piece.
#[tokio::test(start_paused = true)]
async fn orders_are_made_at_once_and_stand_in_the_world() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack, sword(7)], &[], &[]], [true; 3]).await;
    let made = b
        .does(SELLER, sells(&[(stack, 30, 10), (sword(7), 1, 500)], 8))
        .await;
    assert!(matches!(made, Ok(MarketAnswer::Listed(_))), "{made:?}");
    assert_eq!(b.stages[SELLER].state(), (START_GOLD, vec![(0, 1, 10)]));
    let orders = MerchantKind::Orders;
    assert_eq!(b.seen_as(SELLER, orders), Some(vec![(30, 10), (1, 500)]));
    assert_eq!(b.seen_as(SELLER, MerchantKind::Hired), None);
    {
        let owner = b.who[SELLER];
        let all = b.merchants.borrow();
        let figure = &all[&MerchantKey {
            owner,
            kind: orders,
        }];
        assert_eq!(figure.spot, spot("seller"));
        assert_eq!((figure.is_buying, figure.since), (false, at()));
    }
    b.is_whole(ALL_GOLD, 41).await;

    b.stages.remove(SELLER);
    let own = b.own(SELLER).await;
    let lines: Vec<ListingId> = own
        .orders(ro_db::market::ListingKind::Sale)
        .map(|row| row.id)
        .collect();
    b.does(BUYER, buy(lines[0], 12, 10)).await.unwrap();
    // The goods wait in the box of the buyer, as the window says.
    assert_eq!(b.in_box(BUYER).await.len(), 1);
    assert_eq!(b.seen_as(SELLER, orders), Some(vec![(18, 10), (1, 500)]));

    // A new start of the server finds the figure where it stood.
    b.restart_owner().await;
    assert_eq!(b.seen_as(SELLER, orders), Some(vec![(18, 10), (1, 500)]));
    assert_eq!(b.own(SELLER).await.place, own.place);
    b.does(BUYER, buy(lines[0], 18, 10)).await.unwrap();
    b.does(OTHER, buy(lines[1], 1, 500)).await.unwrap();
    assert_eq!(b.seen_as(SELLER, orders), None);
    // 3 %: 120, 180 and 500.
    b.is_whole(ALL_GOLD - 4 - 6 - 15, 41).await;
}

/// Sweep A (P11-029, P11 follow-ups): the seller's `UnixTime` on the auction socket is the time of its last sale:
/// the official one moved to the second of a purchase (recording of 2026-12-10, 463 s old before; ours was the
/// oldest order). Without a sale it is the newest order (`guessed`); a new order later than the sale moves it too.
#[tokio::test(start_paused = true)]
async fn a_sellers_time_is_its_last_sale() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack, sword(7)], &[], &[]], [true; 3]).await;
    let made = b.does(SELLER, sells(&[(stack, 30, 10)], 8)).await;
    let Ok(MarketAnswer::Listed(listing)) = made else {
        panic!("not listed: {made:?}");
    };
    let key = MerchantKey {
        owner: b.who[SELLER],
        kind: MerchantKind::Orders,
    };
    let since = |b: &Bazaar| b.merchants.borrow()[&key].since.as_second();
    let listed = since(&b);
    assert_eq!(listed, at().as_second());
    b.clock.advance(Duration::from_secs(463));
    b.does(BUYER, buy(listing, 1, 10)).await.unwrap();
    assert_eq!(since(&b) - listed, 463, "the second of the purchase");
    // A second order after the sale is newer still.
    b.clock.advance(Duration::from_secs(60));
    b.does(SELLER, sells(&[(sword(7), 1, 500)], 8))
        .await
        .unwrap();
    assert_eq!(since(&b) - listed, 463 + 60, "the newest order");
}

#[tokio::test(start_paused = true)]
async fn buy_orders_pay_from_their_deposit_and_return_the_rest() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack], &[], &[]], [true; 3]).await;
    b.does(BUYER, wants(&[(POTION, 20, 10), (SWORD, 2, 500)]))
        .await
        .unwrap();
    assert_eq!(b.stages[BUYER].state().0, START_GOLD - 1_200);
    let orders = MerchantKind::Orders;
    assert_eq!(b.seen_as(BUYER, orders), Some(vec![(20, 10), (2, 500)]));
    let own = b.own(BUYER).await;
    let line = own.listings.values().next().unwrap().id;
    let fill = MarketCommand::Fill {
        listing: line,
        item: stack,
        count: 15,
        unit_price: 10,
    };
    b.does(SELLER, fill).await.unwrap();
    assert_eq!(b.seen_as(BUYER, orders), Some(vec![(5, 10), (2, 500)]));
    // The restart keeps them: nobody has to stand behind a buy order.
    b.restart_owner().await;
    b.sweeps().await;
    assert_eq!(b.own(BUYER).await.listings.len(), 2);
    for listing in own.listings.keys() {
        let cancel = MarketCommand::Cancel { listing: *listing };
        b.does(BUYER, cancel).await.unwrap();
    }
    let gold: i64 = b.in_box(BUYER).await[1..].iter().map(|e| e.1.0).sum();
    assert_eq!(gold, 1_050);
    assert_eq!(b.seen_as(BUYER, orders), None);
    // 3 % of 150, out of what the giver gets.
    b.is_whole(ALL_GOLD - 5, 40).await;
}

/// `limit_by_premium_kind` as the owner sees it: the limit it is given counts the open ones too, and one
/// order too many makes none.
#[tokio::test(start_paused = true)]
async fn orders_that_may_not_stand_take_nothing() {
    let stack = potions(1, 40);
    let goods = [stack, sword(7), sword(8), sword(9)];
    let mut b = Bazaar::new([&goods, &[], &[]], [true; 3]).await;
    let three = [(sword(7), 1, 5), (sword(8), 1, 5), (sword(9), 1, 5)];
    for (command, reason) in [
        (sells(&three, 2), SocialRefusal::TooManyOrders),
        (sells(&[], 8), SocialRefusal::Invalid),
        // C10 inside of one list, and one stack in two lines.
        (
            sells(&[(sword(7), 1, 5), (sword(8), 1, 6)], 8),
            SocialRefusal::OtherPrice,
        ),
        (
            sells(&[(stack, 30, 5), (stack, 30, 5)], 8),
            SocialRefusal::Invalid,
        ),
        (
            sells(
                &[(sword(7), 1, 1_100_000_000), (sword(8), 1, 1_100_000_000)],
                8,
            ),
            SocialRefusal::PriceLimit,
        ),
        (wants(&[(NOT_ORDERED, 1, 5)]), SocialRefusal::NotOrdered),
        (
            wants(&[(POTION, 1, 5), (NOT_ORDERED, 1, 5)]),
            SocialRefusal::NotOrdered,
        ),
        (
            wants(&[(POTION, 1, START_GOLD + 1)]),
            SocialRefusal::NotEnoughGold,
        ),
        (wants(&[(SWORD, 257, 1)]), SocialRefusal::BoxFull),
    ] {
        let answer = b.does(SELLER, command.clone()).await;
        assert_eq!(answer, Err(reason), "{command:?}");
    }
    assert!(b.own(SELLER).await.is_empty());
    b.does(SELLER, sells(&three[..2], 2)).await.unwrap();
    // `premium_end_keeps_orders`: a lower limit now refuses new ones and touches no open one.
    let more = b.does(SELLER, sells(&three[2..], 1)).await;
    assert_eq!(more, Err(SocialRefusal::TooManyOrders));
    assert_eq!(b.own(SELLER).await.listings.len(), 2);
    b.is_whole(ALL_GOLD, 43).await;
}

/// `an_item_nobody_may_order_can_still_be_sold`: the list is about buy orders.
#[tokio::test(start_paused = true)]
async fn an_item_nobody_may_order_can_still_be_sold() {
    let gem = ItemInstance::plain(ItemSerial(5), NOT_ORDERED, 1, 0);
    let mut b = Bazaar::new([&[gem], &[], &[]], [true; 3]).await;
    let listing = b.sells(gem, 1, 50).await;
    b.does(BUYER, buy(listing, 1, 50)).await.unwrap();
    b.is_whole(ALL_GOLD - 2, 1).await;
}

/// Stalls players stand behind, as their instances tell of them.
impl Bazaar {
    fn sign(&self, who: usize) -> Box<Merchant> {
        Box::new(Merchant {
            key: MerchantKey {
                owner: self.who[who],
                kind: MerchantKind::Attended,
            },
            spot: spot("seller"),
            is_buying: false,
            since: at(),
            lines: vec![MerchantLine {
                listing: None,
                item: sword(7),
                price: 9,
            }],
        })
    }

    async fn shows(&mut self, who: usize, stall: Option<Box<Merchant>>, instance: &Arc<()>) {
        let alive = Alive::of(instance);
        let shows = MarketCommand::ShowStall { stall, alive };
        assert_eq!(self.does(who, shows).await, Ok(MarketAnswer::Done));
    }
}

/// The word of an instance about a stall its player stands behind: beside a running step, for nobody but
/// the player itself, and gone when it says so.
#[tokio::test(start_paused = true)]
async fn an_attended_stall_is_listed_while_it_stands() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let attended = MerchantKind::Attended;
    let instance = Arc::new(());
    let running = b.ask(SELLER, sell(sword(7), 1, 50));
    tokio::time::sleep(SETTLED).await;
    let sign = b.sign(SELLER);
    b.shows(SELLER, Some(sign.clone()), &instance).await;
    running.await.unwrap().unwrap();
    assert_eq!(b.seen_as(SELLER, attended), Some(vec![(1, 9)]));
    // Not in the name of somebody else.
    b.shows(OTHER, Some(sign), &instance).await;
    assert_eq!(b.seen_as(OTHER, attended), None);
    b.shows(SELLER, None, &instance).await;
    assert_eq!(b.seen_as(SELLER, attended), None);
    assert!(b.seen_as(SELLER, MerchantKind::Orders).is_some());
}

/// A crashed instance takes its stalls with it, and the late word of one that was left takes nothing away
/// that stands in the next.
#[tokio::test(start_paused = true)]
async fn a_stall_of_a_crashed_instance_leaves_the_list() {
    let mut b = Bazaar::new([&[], &[], &[]], [true; 3]).await;
    let attended = MerchantKind::Attended;
    let (first, second) = (Arc::new(()), Arc::new(()));
    for who in [SELLER, OTHER] {
        let sign = b.sign(who);
        b.shows(who, Some(sign), &first).await;
    }
    let sign = b.sign(SELLER);
    b.shows(SELLER, Some(sign), &second).await;
    b.shows(SELLER, None, &first).await;
    b.sweeps().await;
    assert!(b.seen_as(SELLER, attended).is_some());
    assert!(b.seen_as(OTHER, attended).is_some(), "vacuum guard");
    drop(first);
    b.run().await;
    assert_eq!(b.seen_as(OTHER, attended), None);
    assert!(
        b.seen_as(SELLER, attended).is_some(),
        "the second still runs"
    );
    drop(second);
    b.run().await;
    assert_eq!(b.seen_as(SELLER, attended), None);
}

/// Two buyers of the whole order at once, and a third who takes it back meanwhile: one sale, one end.
#[tokio::test(start_paused = true)]
async fn an_order_is_sold_once_beside_its_owner_taking_it_back() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 500).await;
    let first = b.ask(BUYER, buy(listing, 1, 500));
    let second = b.ask(OTHER, buy(listing, 1, 500));
    tokio::time::sleep(SETTLED).await;
    let back = b.ask(SELLER, MarketCommand::Cancel { listing });
    b.run().await;
    let mut ends = Vec::new();
    for ask in [first, second, back] {
        ends.push(ask.await.unwrap());
    }
    assert_eq!(ends.iter().filter(|end| end.is_ok()).count(), 1, "{ends:?}");
    let lost = ends.into_iter().filter_map(Result::err);
    for reason in lost {
        assert_eq!(reason, SocialRefusal::NoListing);
    }
    assert_eq!(b.seen_as(SELLER, MerchantKind::Orders), None);
    b.is_whole(ALL_GOLD - 15, 1).await;
}

//! The hired merchant of the market's owner (Phase 6 Task 16b): opened, sold out, sent away and over, with every end of a commit, and what the world is told of them. How they look
//! and sell in an instance is in the `trade` binary (`trade/merchant.rs`).

use ro_game::social::market::{Ended, Ending, NewMerchant};

use super::*;

const HOURS: i64 = 8;

fn hires(goods: &[(ItemInstance, u32, i64)]) -> MarketCommand {
    MarketCommand::Open(Box::new(NewMerchant {
        goods: goods.to_vec(),
        spot: spot("seller"),
        lasts: SignedDuration::from_hours(HOURS),
    }))
}

/// 40 potions, of which 30 are for sale at 10, and a sword for 1,000.
async fn with_a_merchant() -> (Bazaar, [ListingId; 2]) {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack, sword(7)], &[], &[]], [true; 3]).await;
    let opened = b
        .does(SELLER, hires(&[(stack, 30, 10), (sword(7), 1, 1_000)]))
        .await;
    assert_eq!(opened, Ok(MarketAnswer::Done));
    let own = b.own(SELLER).await;
    let lines: Vec<ListingId> = own.stall_lines().map(|row| row.id).collect();
    (b, lines.try_into().unwrap())
}

impl Bazaar {
    /// What the world sees of the merchant of `who`: the pieces and the price of every line.
    fn seen(&self, who: usize) -> Option<Vec<(u32, i64)>> {
        self.seen_as(who, MerchantKind::Hired)
    }

    pub(super) fn seen_as(&self, who: usize, kind: MerchantKind) -> Option<Vec<(u32, i64)>> {
        let owner = self.who[who];
        let all = self.merchants.borrow();
        let merchant = all.get(&MerchantKey { owner, kind })?;
        let lines = merchant.lines.iter();
        Some(lines.map(|line| (line.item.amount, line.price)).collect())
    }

    /// The clock of the market runs from now on.
    pub(super) async fn sweeps(&mut self) {
        spawn_sweep(self.handle.clone(), Duration::from_millis(1));
        self.run().await;
    }
}

/// Opened in one payment for several kinds of goods; sold while its owner is away; gone once nothing is
/// left.
#[tokio::test(start_paused = true)]
async fn a_merchant_sells_without_its_owner() {
    let (mut b, [potion_line, sword_line]) = with_a_merchant().await;
    assert_eq!(b.stages[SELLER].state(), (START_GOLD, vec![(0, 1, 10)]));
    assert_eq!(b.seen(SELLER), Some(vec![(30, 10), (1, 1_000)]));
    b.is_whole(ALL_GOLD, 41).await;
    let stall = b.own(SELLER).await.stall.clone().unwrap();
    assert_eq!((stall.zone_id, stall.channel), (common::DORION, 2));
    let hours = SignedDuration::from_hours(HOURS);
    assert_eq!(stall.closes_at, at().checked_add(hours).unwrap());

    b.stages.remove(SELLER);
    // The goods are in the bag at once, not in the box.
    b.does(OTHER, buy(potion_line, 12, 10)).await.unwrap();
    let (gold, bag) = b.stored(OTHER).await;
    assert_eq!((gold, bag.len(), bag[0].1), (START_GOLD - 120, 1, 12));
    assert!(b.in_box(OTHER).await.is_empty());
    let paid = b.own(SELLER).await.claims.values().next().unwrap().clone();
    let sold = paid.sold.unwrap();
    assert_eq!(
        (sold.item_id, sold.amount, sold.partner.as_str()),
        (POTION.0, 12, "other_hero")
    );
    assert_eq!(b.seen(SELLER), Some(vec![(18, 10), (1, 1_000)]));

    b.does(OTHER, buy(sword_line, 1, 1_000)).await.unwrap();
    // The sword keeps its serial (the bag is listed by serial, so it need not come last).
    assert!(b.stored(OTHER).await.1.contains(&(7, 1)));
    b.does(OTHER, buy(potion_line, 18, 10)).await.unwrap();
    // Nothing is left: the world sees none any more, and the sweep ends it.
    assert_eq!(b.seen(SELLER), None);
    assert!(b.own(SELLER).await.stall.is_some(), "vacuum guard");
    b.sweeps().await;
    assert_eq!(b.own(SELLER).await.stall, None);
    // 2 %, rounded up for each purchase.
    let tax = 3 + 20 + 4;
    b.is_whole(ALL_GOLD - tax, 41).await;
}

/// K412 (8) (official, F 18550): the Trader pays no tax at its hired merchant, also while it is offline. A title that
/// spares only the marketplace's tax, or none, leaves the 2 % as before.
#[tokio::test(start_paused = true)]
async fn the_trader_pays_no_tax_at_its_merchant() {
    let (mut b, [potion_line, sword_line]) = with_a_merchant().await;
    b.stages.remove(SELLER);
    let tax = |gold| CollectedTax::of_committed_sale(Gold(gold)).unwrap();
    b.titled(&[(SELLER, AUCTION_ONLY)]);
    b.does(OTHER, buy(potion_line, 10, 10)).await.unwrap();
    // 2 % of 100.
    assert_eq!(b.taxes_told(), [tax(2)], "a title for the marketplace only");
    b.titled(&[(SELLER, TRADER)]);
    b.does(OTHER, buy(sword_line, 1, 1_000)).await.unwrap();
    assert_eq!(
        b.taxes_told(),
        [],
        "the Trader's sale of 1,000 would pay 20"
    );
    b.titled(&[]);
    b.does(OTHER, buy(potion_line, 5, 10)).await.unwrap();
    // 2 % of 50 rounded up.
    assert_eq!(b.taxes_told(), [tax(1)], "without a title");
    // Vacuum guard: the three sales happened, and only the Trader's kept all its gold.
    assert_eq!(b.seen(SELLER), Some(vec![(15, 10)]));
    b.is_whole(ALL_GOLD - 3, 41).await;
}

#[tokio::test(start_paused = true)]
async fn a_merchant_that_is_sent_away_returns_every_line() {
    let (mut b, [potion_line, sword_line]) = with_a_merchant().await;
    b.does(BUYER, buy(potion_line, 5, 10)).await.unwrap();
    // One at a time, and nobody else's.
    let second = b.does(SELLER, hires(&[(potions(1, 10), 1, 10)])).await;
    assert_eq!(second, Err(SocialRefusal::HasMerchant));
    let foreign = b.does(BUYER, MarketCommand::Dismiss).await;
    assert_eq!(foreign, Err(SocialRefusal::NoMerchant));

    // A buyer in the same moment is judged on what is left: nothing.
    let away = b.ask(SELLER, MarketCommand::Dismiss);
    tokio::time::sleep(SETTLED).await;
    let late = b.ask(BUYER, buy(sword_line, 1, 1_000));
    b.run().await;
    assert_eq!(away.await.unwrap(), Ok(MarketAnswer::Done));
    assert_eq!(late.await.unwrap(), Err(SocialRefusal::NoListing));

    let back = b.in_box(SELLER).await;
    let returned: Vec<_> = back
        .iter()
        .map(|(reason, held)| (*reason, held.1))
        .collect();
    assert_eq!(
        returned,
        [
            (ClaimReason::Sold, 1),
            (ClaimReason::Cancelled, 25),
            (ClaimReason::Cancelled, 1)
        ]
    );
    assert_eq!(b.seen(SELLER), None);
    let again = b.does(SELLER, MarketCommand::Dismiss).await;
    assert_eq!(again, Err(SocialRefusal::NoMerchant));
    b.is_whole(ALL_GOLD - 1, 41).await;
    // The next one may come.
    let next = b.does(SELLER, hires(&[(potions(1, 10), 10, 10)])).await;
    assert_eq!(next, Ok(MarketAnswer::Done));
    b.is_whole(ALL_GOLD - 1, 41).await;
}

/// `merchant_closes_at_its_time_across_a_restart`, `offline_stall_survives_a_restart`.
#[tokio::test(start_paused = true)]
async fn a_merchant_closes_at_its_time_across_a_restart() {
    let (mut b, [potion_line, _]) = with_a_merchant().await;
    let known = b.own(SELLER).await;
    b.restart_owner().await;
    assert_eq!(b.own(SELLER).await, known);
    assert_eq!(b.seen(SELLER), Some(vec![(30, 10), (1, 1_000)]));
    b.sweeps().await;
    let ending = Ending {
        owner: b.who[SELLER],
        what: Ended::Merchant,
    };
    let early = b.does(OTHER, MarketCommand::End(ending)).await;
    assert_eq!(early, Err(SocialRefusal::Invalid));
    b.does(BUYER, buy(potion_line, 1, 10)).await.unwrap();

    // Its time passes while the server is down.
    b.handle.stop().await;
    b.clock.advance(Duration::from_secs(8 * 3_600));
    b.restart_owner().await;
    let late = b.does(BUYER, buy(potion_line, 1, 10)).await;
    assert_eq!(
        late,
        Err(SocialRefusal::NoListing),
        "over, though not swept"
    );
    b.sweeps().await;
    let reasons: Vec<_> = b.in_box(SELLER).await.iter().map(|e| e.0).collect();
    assert_eq!(
        reasons,
        [
            ClaimReason::Sold,
            ClaimReason::Expired,
            ClaimReason::Expired
        ]
    );
    b.is_whole(ALL_GOLD - 1, 41).await;
}

/// Goods of several kinds are in the bag or at the merchant, all of them, however the commit ends.
#[tokio::test(start_paused = true)]
async fn a_merchant_opens_and_ends_whole_however_it_ends() {
    let stack = potions(1, 40);
    let goods = [(stack, 30, 10), (sword(7), 1, 1_000)];
    for end in ENDS {
        let mut b = Bazaar::new([&[stack, sword(7)], &[], &[]], [true; 3]).await;
        b.end_with(end);
        let answer = b.does(SELLER, hires(&goods)).await;
        assert_eq!(answer.is_ok(), end == End::Commits, "{end:?}");
        b.run().await;
        let opened = matches!(end, End::Commits | End::LosesTheAnswer);
        let own = b.own(SELLER).await;
        let lines = own.stall_lines().count();
        assert_eq!(
            (own.stall.is_some(), lines),
            (opened, if opened { 2 } else { 0 })
        );
        assert_eq!(b.seen(SELLER).is_some(), opened, "{end:?}");
        b.is_whole(ALL_GOLD, 41).await;
    }
    for end in ENDS {
        // The step of the server has no writer's record to lose.
        if end == End::LosesTheRecord {
            continue;
        }
        let (mut b, _) = with_a_merchant().await;
        b.end_with(end);
        let answer = b.does(SELLER, MarketCommand::Dismiss).await;
        assert_eq!(answer.is_ok(), end == End::Commits, "{end:?}");
        b.run().await;
        let ended = matches!(end, End::Commits | End::LosesTheAnswer);
        let own = b.own(SELLER).await;
        let entries = own.claims.len();
        assert_eq!(
            (own.stall.is_none(), entries),
            (ended, if ended { 2 } else { 0 })
        );
        b.is_whole(ALL_GOLD, 41).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_merchant_that_may_not_open_takes_nothing() {
    let stack = potions(1, 40);
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..sword(8)
    };
    let mut b = Bazaar::new([&[stack, bound, sword(9), sword(10)], &[], &[]], [true; 3]).await;
    for (goods, reason) in [
        (vec![], SocialRefusal::Invalid),
        (vec![(stack, 0, 5)], SocialRefusal::Invalid),
        (vec![(stack, 41, 5)], SocialRefusal::NotEnoughItems),
        (vec![(stack, 1, 0)], SocialRefusal::PriceLimit),
        (vec![(bound, 1, 5)], SocialRefusal::Untradeable),
        // One stack in two lines would be sold twice.
        (vec![(stack, 30, 5), (stack, 30, 5)], SocialRefusal::Invalid),
        // C10, and C9 over all lines together.
        (
            vec![(sword(9), 1, 5), (sword(10), 1, 6)],
            SocialRefusal::OtherPrice,
        ),
        (
            vec![(sword(9), 1, 1_100_000_000), (sword(10), 1, 1_100_000_000)],
            SocialRefusal::PriceLimit,
        ),
        // One line is right, the other names a stack the bag does not hold like that.
        (
            vec![(sword(9), 1, 5), (potions(1, 39), 1, 5)],
            SocialRefusal::Busy,
        ),
    ] {
        let answer = b.does(SELLER, hires(&goods)).await;
        assert_eq!(answer, Err(reason), "{goods:?}");
    }
    assert!(b.own(SELLER).await.is_empty());
    b.is_whole(ALL_GOLD, 43).await;
}

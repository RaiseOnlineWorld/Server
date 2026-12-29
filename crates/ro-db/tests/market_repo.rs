//! The market repository (Phase 6 Task 3; spec 11.4): one step of the market is one database transaction,
//! goods and gold are never made, lost or paid twice. The same steps run on Postgres and in memory, which
//! must agree; the races need Postgres. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod social_support;

use ro_db::market::{
    BoxEntry, ClaimContent, ClaimId, ClaimReason, Destination, Goods, ListingId, ListingKind,
    MarketChange, MarketRecord, MarketRows, NewListing, Offer, PlaceRow, SaleReasons, StallRow,
};
use ro_db::{
    CharacterRepo, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord, MARKET_CLAIM_CONTAINER,
    MARKET_ESCROW_CONTAINER, MarketRepo, PgCharacterDeletion, PgEconomyLog, PgMarketRepo, Place,
    SocialRepoError, TxnFault,
};
use ro_util::CharacterId;
use social_support::*;

/// What is left of every item of [`item`].
const DURATION: i32 = 7;
const L1: ListingId = ListingId(501);
const L2: ListingId = ListingId(502);

/// The economy reasons of a sale (the game's `EGoldLossType::Pazar` and `ServerEconomyReason::MarketTax`).
fn sold() -> SaleReasons {
    SaleReasons {
        sold: reason(4),
        tax: reason(1022),
    }
}

fn sale(
    id: ListingId,
    item_id: i32,
    price: i64,
    amount: i32,
    serial: i64,
    slot: i32,
) -> NewListing {
    NewListing {
        id,
        item_id,
        unit_price: price,
        amount,
        offer: Offer::Sale {
            serial,
            slot,
            duration: DURATION,
            flag: 0,
        },
        expires_at: Some(at(1_000)),
    }
}

fn order(id: ListingId, item_id: i32, price: i64, amount: i32) -> NewListing {
    NewListing {
        id,
        item_id,
        unit_price: price,
        amount,
        offer: Offer::BuyOrder,
        expires_at: Some(at(1_000)),
    }
}

fn record(actor: ItemTxnRecord, change: MarketChange) -> MarketRecord {
    MarketRecord {
        actor: Some(actor),
        change,
        at: at(10),
    }
}

fn server(change: MarketChange) -> MarketRecord {
    MarketRecord {
        actor: None,
        change,
        at: at(10),
    }
}

fn list(actor: ItemTxnRecord, lines: Vec<NewListing>) -> MarketRecord {
    record(
        actor,
        MarketChange::List {
            stall: None,
            place: None,
            lines,
        },
    )
}

fn buy(
    actor: ItemTxnRecord,
    listing: ListingId,
    unit_price: i64,
    amount: i32,
    tax: i64,
    to: Destination,
) -> MarketRecord {
    record(
        actor,
        MarketChange::Buy {
            listing,
            unit_price,
            amount,
            tax,
            to,
            reasons: sold(),
        },
    )
}

fn close(listing: ListingId, owner: CharacterId, slot: i32) -> MarketRecord {
    server(MarketChange::Close {
        listing,
        owner,
        reason: ClaimReason::Cancelled,
        slot,
    })
}

fn collect(actor: ItemTxnRecord, claim: ClaimId) -> MarketRecord {
    record(actor, MarketChange::Collect { claim })
}

/// A box as (reason, serial and pieces or gold and tax).
async fn in_box(
    market: &impl MarketRepo,
    owner: CharacterId,
) -> Vec<(ClaimId, ClaimReason, (i64, i64))> {
    let claims = market.claims(owner).await.unwrap();
    claims
        .into_iter()
        .map(|c| {
            let holds = match c.content {
                ClaimContent::Item(item) => {
                    assert_eq!(item.container, MARKET_CLAIM_CONTAINER.0);
                    (item.serial, i64::from(item.amount))
                }
                ClaimContent::Gold { gold, tax } => (gold, tax),
            };
            (c.id, c.reason, holds)
        })
        .collect()
}

/// Everything there is: the gold of the four characters, in deposits and in boxes, and the pieces of the
/// three items wherever they lie.
async fn everything(
    market: &impl MarketRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) -> (i64, i64) {
    let MarketRows {
        listings,
        claims,
        strays,
        ..
    } = market.load_all().await.unwrap();
    assert!(strays.is_empty(), "{strays:?}");
    let (mut gold, mut pieces) = (0, 0);
    for listing in &listings {
        gold += listing.escrow_gold;
        if let Some(item) = &listing.item {
            assert_eq!(item.amount, listing.amount_left);
            pieces += i64::from(item.amount);
        }
    }
    for claim in &claims {
        match &claim.content {
            ClaimContent::Item(item) => pieces += i64::from(item.amount),
            ClaimContent::Gold { gold: waiting, .. } => gold += waiting,
        }
    }
    for who in [&cast.a, &cast.b, &cast.c, &cast.foreigner] {
        let (carried, items) = entry(characters, who.id).await;
        gold += carried;
        pieces += items.iter().map(|i| i64::from(i.3)).sum::<i64>();
    }
    (gold, pieces)
}

/// A stack goes on sale whole and in parts, is bought in the marketplace and at a merchant, and what is
/// left comes back.
async fn sale_steps(
    market: &impl MarketRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let (seller, buyer) = (cast.a.id, cast.b.id);
    stock(
        items,
        seller,
        vec![
            create(bag(0), item(11, POTION, 40)),
            create(bag(1), item(12, SWORD, 1)),
        ],
    )
    .await;
    let start = everything(market, characters, cast).await;
    assert_eq!(start, (4 * GOLD, 41));

    // 30 of 40 potions as a new stack, the sword whole.
    let ops = vec![set(bag(0), 11, 40, 10), delete(bag(1), 12, 1)];
    let mut giving = side(seller, ops, POTION, 0);
    if let ro_db::EconomyLogEntry::Item { item_id, .. } = &mut giving.log[1] {
        *item_id = SWORD;
    }
    let lines = vec![
        sale(L1, POTION, 1_000, 30, 21, 0),
        sale(L2, SWORD, 38_850_000, 1, 12, 1),
    ];
    let listed = list(giving, lines);
    market.commit(&listed).await.unwrap();
    // On sale is not in the bag: a load does not see it.
    assert_eq!(
        entry(characters, seller).await,
        (GOLD, vec![(11, INVENTORY, 0, 10)])
    );
    let row = market.listing(L1).await.unwrap().unwrap();
    assert_eq!(
        (row.kind, row.owner, row.amount_left, row.in_stall),
        (ListingKind::Sale, seller, 30, false)
    );
    let goods = row.item.unwrap();
    assert_eq!(
        (
            goods.serial,
            goods.container,
            goods.slot_number,
            goods.amount,
            goods.duration
        ),
        (21, MARKET_ESCROW_CONTAINER.0, 0, 30, 7),
        "the part keeps what the stack was"
    );
    conflict(market.commit(&listed).await);

    // The marketplace: 12 of 30 into the buyer's box, the seller gets the price without the tax.
    let to = Destination::Box {
        slot: 0,
        serial: 31,
    };
    let bought = buy(side(buyer, vec![], POTION, -12_000), L1, 1_000, 12, 360, to);
    let made = market.commit(&bought).await.unwrap();
    assert_eq!(entry(characters, buyer).await, (GOLD - 12_000, vec![]));
    // The entry of the seller says what was sold to whom.
    let paid = market.claims(seller).await.unwrap().remove(0);
    let sold = paid.sold.unwrap();
    assert_eq!((sold.item_id, sold.amount), (POTION, 12));
    assert_eq!(Some(sold.partner), made.partner);
    assert!(made.partner.is_some_and(|name| !name.is_empty()));
    let box_of_buyer = in_box(market, buyer).await;
    assert_eq!(box_of_buyer.len(), 1);
    assert_eq!(
        (box_of_buyer[0].1, box_of_buyer[0].2),
        (ClaimReason::Bought, (31, 12))
    );
    let box_of_seller = in_box(market, seller).await;
    assert_eq!(
        (box_of_seller[0].1, box_of_seller[0].2),
        (ClaimReason::Sold, (11_640, 360))
    );
    // Written twice: the goods' serial stands in the box already, so the whole record is refused and nothing
    // is paid again. (The listing has pieces left, so lowering it again is no conflict by itself; the serial
    // the record carries is drawn once and is the guard.)
    let again = market.commit(&bought).await;
    assert!(
        matches!(again, Err(SocialRepoError::SerialTaken(31))),
        "expected the taken serial, got {again:?}"
    );
    assert_eq!(entry(characters, buyer).await.0, GOLD - 12_000);

    // P9-437: the goods of a marketplace listing never go into the bag, whatever the record says (a
    // merchant's go only there).
    stock(items, buyer, vec![create(bag(4), item(41, POTION, 95))]).await;
    let into = vec![
        set(bag(4), 41, 95, 100),
        create(bag(5), item(42, POTION, 3)),
    ];
    let to_bag = buy(
        side(buyer, into, POTION, -8_000),
        L1,
        1_000,
        8,
        0,
        Destination::Bag,
    );
    conflict(market.commit(&to_bag).await);
    // 8 more as a part, then the whole rest, which keeps its serial; both into the box.
    let boxed = |slot, serial| Destination::Box { slot, serial };
    let part = buy(
        side(buyer, vec![], POTION, -8_000),
        L1,
        1_000,
        8,
        0,
        boxed(1, 32),
    );
    market.commit(&part).await.unwrap();
    let rest = buy(
        side(buyer, vec![], POTION, -10_000),
        L1,
        1_000,
        10,
        0,
        boxed(2, 21),
    );
    market.commit(&rest).await.unwrap();
    let bought: Vec<_> = in_box(market, buyer)
        .await
        .into_iter()
        .map(|e| e.2)
        .collect();
    assert_eq!(bought, [(31, 12), (32, 8), (21, 10)]);
    assert!(market.listing(L1).await.unwrap().is_none());
    // K357 (6), P9-428: the gold of one listing collects in one open entry, as goods do: the three sales of
    // L1 are one entry of their sums, with the newest buyer's name.
    let sold: Vec<_> = in_box(market, seller)
        .await
        .into_iter()
        .filter(|entry| entry.1 == ClaimReason::Sold)
        .collect();
    assert_eq!(sold.len(), 1);
    assert_eq!(sold[0].2, (29_640, 360));
    let paid = market.claims(seller).await.unwrap();
    let paid = paid
        .iter()
        .find(|row| row.reason == ClaimReason::Sold)
        .unwrap();
    let pieces = paid.sold.as_ref().map(|sold| (sold.item_id, sold.amount));
    assert_eq!(pieces, Some((POTION, 30)));

    // The sword comes back unsold and is taken out of the box, once.
    market.commit(&close(L2, seller, 9)).await.unwrap();
    conflict(market.commit(&close(L2, seller, 10)).await);
    let back = in_box(market, seller).await;
    let sword = back.iter().find(|c| c.2.0 == 12).unwrap();
    assert_eq!(sword.1, ClaimReason::Cancelled);
    let taken = side(seller, vec![create(bag(1), item(12, SWORD, 1))], SWORD, 0);
    let taken = collect(taken, sword.0);
    market.commit(&taken).await.unwrap();
    conflict(market.commit(&taken).await);
    // The gold, once; another's entry never.
    let sold = in_box(market, seller).await[0];
    conflict(
        market
            .commit(&collect(side(buyer, vec![], POTION, 29_640), sold.0))
            .await,
    );
    conflict(
        market
            .commit(&collect(side(seller, vec![], POTION, 30_000), sold.0))
            .await,
    );
    let gold = collect(side(seller, vec![], POTION, 29_640), sold.0);
    market.commit(&gold).await.unwrap();
    conflict(market.commit(&gold).await);
    assert_eq!(
        entry(characters, seller).await,
        (
            GOLD + 29_640,
            vec![(11, INVENTORY, 0, 10), (12, INVENTORY, 1, 1)]
        )
    );
    // Only the tax left the world; the 95 potions came from the test.
    assert_eq!(
        everything(market, characters, cast).await,
        (4 * GOLD - 360, 41 + 95)
    );
}

/// Records that do not fit the stored rows, and records that are none, change nothing.
async fn refusals(
    market: &impl MarketRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let (seller, buyer) = (cast.a.id, cast.b.id);
    stock(items, seller, vec![create(bag(0), item(11, POTION, 40))]).await;
    let give = || side(seller, vec![delete(bag(0), 11, 40)], POTION, 0);
    // The stored item is another one, or the ops give another number of pieces.
    conflict(
        market
            .commit(&list(give(), vec![sale(L1, SWORD, 10, 40, 11, 0)]))
            .await,
    );
    conflict(
        market
            .commit(&list(give(), vec![sale(L1, POTION, 10, 39, 11, 0)]))
            .await,
    );
    // A buy order without its deposit.
    let unpaid = side(seller, vec![], POTION, -99);
    conflict(
        market
            .commit(&list(unpaid, vec![order(L2, POTION, 10, 10)]))
            .await,
    );
    market
        .commit(&list(give(), vec![sale(L1, POTION, 10, 40, 11, 0)]))
        .await
        .unwrap();
    let before = everything(market, characters, cast).await;
    let boxed = |slot, serial| Destination::Box { slot, serial };
    let pay = |gold| side(buyer, vec![], POTION, gold);
    let tries = [
        ("another price", buy(pay(-90), L1, 9, 10, 0, boxed(0, 31))),
        ("too many", buy(pay(-410), L1, 10, 41, 0, boxed(0, 11))),
        (
            "too little gold",
            buy(pay(-99), L1, 10, 10, 0, boxed(0, 31)),
        ),
        (
            "a negative tax",
            buy(pay(-100), L1, 10, 10, -1, boxed(0, 31)),
        ),
        (
            "a tax above the price",
            buy(pay(-100), L1, 10, 10, 101, boxed(0, 31)),
        ),
        (
            "a part under the old serial",
            buy(pay(-100), L1, 10, 10, 0, boxed(0, 11)),
        ),
        (
            "the whole under a new serial",
            buy(pay(-400), L1, 10, 40, 0, boxed(0, 31)),
        ),
        (
            "no such listing",
            buy(pay(-100), L2, 10, 10, 0, boxed(0, 31)),
        ),
        (
            "the seller itself",
            buy(
                side(seller, vec![], POTION, -100),
                L1,
                10,
                10,
                0,
                boxed(0, 31),
            ),
        ),
        (
            "more pieces into the bag than bought",
            buy(
                side(
                    buyer,
                    vec![create(bag(0), item(31, POTION, 11))],
                    POTION,
                    -100,
                ),
                L1,
                10,
                10,
                0,
                Destination::Bag,
            ),
        ),
        ("another's listing closed", close(L1, buyer, 0)),
        (
            "goods with time left",
            server(MarketChange::ExpireGoods {
                goods: Goods::Listing(L1),
                returned: reason(1021),
                ended: reason(14),
            }),
        ),
        (
            "no actor",
            server(MarketChange::Collect { claim: ClaimId(1) }),
        ),
    ];
    for (what, refused) in tries {
        let result = market.commit(&refused).await;
        assert!(
            matches!(result, Err(SocialRepoError::Conflict(_))),
            "{what}: {result:?}"
        );
        assert_eq!(everything(market, characters, cast).await, before, "{what}");
    }
    // P9-548, P9-549 (mutations P9-427-M1, M2): a buy of more pieces than the listing has left, or at another price, is
    // refused by the purchase check itself, before a later step could refuse it for another reason (or not at all).
    for (what, refused) in [
        (
            "one piece too many",
            buy(pay(-410), L1, 10, 41, 0, boxed(0, 31)),
        ),
        ("another price", buy(pay(-90), L1, 9, 10, 0, boxed(0, 31))),
    ] {
        let result = market.commit(&refused).await;
        assert!(
            matches!(
                result,
                Err(SocialRepoError::Conflict(
                    "the listing has another price or too few pieces"
                ))
            ),
            "{what}: {result:?}"
        );
        assert_eq!(everything(market, characters, cast).await, before, "{what}");
    }
    // A listing whose time has passed cannot be bought.
    let mut late = buy(pay(-100), L1, 10, 10, 0, boxed(0, 31));
    late.at = at(1_000);
    conflict(market.commit(&late).await);
    late.at = at(999);
    market.commit(&late).await.unwrap();
    // Nobody but the market reaches its places.
    let escrow = Place {
        container: MARKET_ESCROW_CONTAINER.0,
        slot_number: 0,
    };
    let stolen = txn(
        seller,
        vec![ItemOpRecord::Move {
            serial: 11,
            from: escrow,
            to: bag(3),
        }],
    );
    assert!(matches!(
        items.apply_txn(&stolen).await,
        Err(ItemRepoError::Conflict(_))
    ));
    // A sale of 1 gold with a tax of 1 leaves no empty entry.
    let penny = list(
        side(buyer, vec![], POTION, -1),
        vec![order(L2, PLANK, 1, 1)],
    );
    market.commit(&penny).await.unwrap();
    stock(items, seller, vec![create(bag(7), item(51, PLANK, 1))]).await;
    let boxes = in_box(market, seller).await.len();
    let given = side(seller, vec![delete(bag(7), 51, 1)], PLANK, 0);
    let fill = MarketChange::Fill {
        listing: L2,
        unit_price: 1,
        amount: 1,
        tax: 1,
        to: BoxEntry::New {
            slot: 1,
            serial: 51,
            duration: DURATION,
        },
        reasons: sold(),
        flag: 0,
    };
    // P9-437: a stack whose stored flag is not the one the game judged sellable is refused.
    let mut flagged = fill.clone();
    if let MarketChange::Fill { flag, .. } = &mut flagged {
        *flag = 1;
    }
    conflict(market.commit(&record(given.clone(), flagged)).await);
    market.commit(&record(given, fill)).await.unwrap();
    assert_eq!(in_box(market, seller).await.len(), boxes);
}

/// A buy order is filled piece by piece, grows one entry, and gives its deposit back.
async fn order_steps(
    market: &impl MarketRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let (buyer, seller) = (cast.a.id, cast.b.id);
    stock(items, seller, vec![create(bag(0), item(11, POTION, 60))]).await;
    let placed = list(
        side(buyer, vec![], POTION, -100_000),
        vec![order(L1, POTION, 1_000, 100)],
    );
    market.commit(&placed).await.unwrap();
    // Written twice the number of the listing is taken: the deposit is not paid twice.
    conflict(market.commit(&placed).await);
    assert_eq!(entry(characters, buyer).await.0, GOLD - 100_000);

    let fill = |ops, amount, tax, to| {
        record(
            side(seller, ops, POTION, 0),
            MarketChange::Fill {
                listing: L1,
                unit_price: 1_000,
                amount,
                tax,
                to,
                reasons: sold(),
                flag: 0,
            },
        )
    };
    let first = BoxEntry::New {
        slot: 0,
        serial: 21,
        duration: DURATION,
    };
    let first = fill(vec![set(bag(0), 11, 60, 50)], 10, 300, first);
    market.commit(&first).await.unwrap();
    let claim = in_box(market, buyer).await[0].0;
    let join = |from| BoxEntry::Join {
        claim,
        slot: 0,
        serial: 21,
        from,
    };
    // The stack in the box holds another number, or the entry is another's: refused.
    conflict(
        market
            .commit(&fill(vec![set(bag(0), 11, 50, 45)], 5, 0, join(9)))
            .await,
    );
    market
        .commit(&fill(vec![set(bag(0), 11, 50, 45)], 5, 0, join(10)))
        .await
        .unwrap();
    // The whole stack joins too, and its serial ends.
    market
        .commit(&fill(vec![delete(bag(0), 11, 45)], 45, 0, join(15)))
        .await
        .unwrap();
    assert_eq!(in_box(market, buyer).await.len(), 1);
    assert_eq!(in_box(market, buyer).await[0].2, (21, 60));
    assert_eq!(entry(characters, seller).await, (GOLD, vec![]));
    let row = market.listing(L1).await.unwrap().unwrap();
    assert_eq!((row.amount_left, row.escrow_gold), (40, 40_000));
    assert!(row.item.is_none());
    // Another item never fills it.
    stock(items, seller, vec![create(bag(1), item(12, SWORD, 1))]).await;
    let sword = BoxEntry::New {
        slot: 1,
        serial: 12,
        duration: DURATION,
    };
    let mut wrong = fill(vec![delete(bag(1), 12, 1)], 1, 0, sword);
    if let Some(actor) = &mut wrong.actor
        && let ro_db::EconomyLogEntry::Item { item_id, .. } = &mut actor.log[0]
    {
        *item_id = SWORD;
    }
    conflict(market.commit(&wrong).await);
    // The end gives back what the row holds.
    market.commit(&close(L1, buyer, 5)).await.unwrap();
    let left = in_box(market, buyer).await;
    assert_eq!(
        (left[1].1, left[1].2),
        (ClaimReason::Cancelled, (40_000, 0))
    );
    assert_eq!(
        everything(market, characters, cast).await,
        (4 * GOLD - 300, 61)
    );
}

fn stall(owner: CharacterId) -> StallRow {
    StallRow {
        owner,
        zone_id: ZONE,
        channel: 2,
        position: glam::IVec3::new(10, -20, 30),
        yaw: 90.0,
        title: "cheap".to_owned(),
        name: String::new(),
        race: 0,
        opened_at: at(10),
        closes_at: at(500),
    }
}

/// A hired merchant opens with its lines, is loaded again, and ends with what is left.
async fn stall_steps(
    market: &impl MarketRepo,
    items: &impl ItemRepo,
    characters: &impl CharacterRepo,
    cast: &Cast,
) {
    let owner = cast.a.id;
    stock(
        items,
        owner,
        vec![
            create(bag(0), item(11, POTION, 40)),
            create(bag(1), item(12, POTION, 5)),
        ],
    )
    .await;
    let line = |id, amount, serial, slot| NewListing {
        expires_at: Some(at(500)),
        ..sale(id, POTION, 100, amount, serial, slot)
    };
    let opens = |ends| {
        let give = side(
            owner,
            vec![delete(bag(0), 11, 40), delete(bag(1), 12, 5)],
            POTION,
            0,
        );
        let mut lines = vec![line(L1, 40, 11, 0), line(L2, 5, 12, 1)];
        lines[1].expires_at = Some(at(ends));
        let stall = Some(stall(owner));
        record(
            give,
            MarketChange::List {
                stall,
                place: None,
                lines,
            },
        )
    };
    // A line that would outlive the merchant is none.
    conflict(market.commit(&opens(501)).await);
    market.commit(&opens(500)).await.unwrap();
    let rows = market.load_all().await.unwrap();
    let [stands] = &rows.stalls[..] else {
        panic!("one merchant: {:?}", rows.stalls);
    };
    let name = stands.name.clone();
    assert!(!name.is_empty(), "the row comes with who it is");
    let race = stands.race;
    let as_opened = StallRow {
        name,
        race,
        ..stall(owner)
    };
    assert_eq!(*stands, as_opened);
    assert_eq!(rows.listings.len(), 2);
    assert!(rows.listings.iter().all(|l| l.in_stall && l.item.is_some()));
    // The end needs a slot for every line that sells: all or nothing.
    let end = |slots| {
        server(MarketChange::CloseStall {
            owner,
            reason: ClaimReason::Expired,
            slots,
        })
    };
    conflict(market.commit(&end(vec![(L1, 0)])).await);
    assert_eq!(market.load_all().await.unwrap().listings.len(), 2);
    let made = market.commit(&end(vec![(L1, 0), (L2, 1)])).await.unwrap();
    let ended: Vec<ListingId> = made.closed.iter().map(|(line, _)| *line).collect();
    assert_eq!(ended, [L1, L2], "an entry for every line");
    conflict(market.commit(&end(vec![])).await);
    let rows = market.load_all().await.unwrap();
    assert!(rows.stalls.is_empty() && rows.listings.is_empty());
    assert!(rows.claims.iter().all(|c| c.reason == ClaimReason::Expired));
    let entries: Vec<_> = rows
        .claims
        .iter()
        .map(|c| (c.listing.unwrap(), c.id))
        .collect();
    assert_eq!(entries, made.closed);
    assert_eq!(everything(market, characters, cast).await, (4 * GOLD, 45));
}

/// The place of the orders' figure is written with them, moved by the next ones, and never by orders that
/// are refused.
async fn place_steps(market: &impl MarketRepo, characters: &impl CharacterRepo, cast: &Cast) {
    let owner = cast.a.id;
    let at_x = |x| PlaceRow {
        owner,
        zone_id: ZONE,
        channel: 3,
        position: glam::IVec3::new(x, -20, 30),
        yaw: 45.0,
        name: String::new(),
        race: 0,
    };
    let orders = |id, gold: i64, place| {
        record(
            side(owner, vec![], POTION, -gold),
            MarketChange::List {
                stall: None,
                place: Some(place),
                lines: vec![order(id, POTION, gold, 1)],
            },
        )
    };
    let stands = async || {
        let rows = market.holdings(owner).await.unwrap();
        assert_eq!(market.load_all().await.unwrap().places, rows.places);
        rows.places.into_iter().next()
    };
    assert_eq!(stands().await, None);
    market.commit(&orders(L1, 100, at_x(10))).await.unwrap();
    let first = stands().await.unwrap();
    assert!(!first.name.is_empty(), "the row comes with who it is");
    let expected = |x| PlaceRow {
        name: first.name.clone(),
        race: first.race,
        ..at_x(x)
    };
    assert_eq!(first, expected(10));
    // The same number again, and the place of somebody else.
    conflict(market.commit(&orders(L1, 100, at_x(20))).await);
    let foreign = PlaceRow {
        owner: cast.b.id,
        ..at_x(20)
    };
    conflict(market.commit(&orders(L2, 100, foreign)).await);
    assert_eq!(stands().await, Some(expected(10)));
    market.commit(&orders(L2, 50, at_x(20))).await.unwrap();
    assert_eq!(stands().await, Some(expected(20)));
    assert_eq!(everything(market, characters, cast).await, (4 * GOLD, 0));
}

#[tokio::test]
async fn the_place_of_the_orders_is_written_with_them() {
    let world = pg().await;
    place_steps(&world.market, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn the_place_of_the_orders_is_written_with_them_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    place_steps(&*world.market, &*world.characters, &world.cast).await;
}

/// Goods whose own time passes end with their listing or entry, once, and cannot be bought before that.
async fn expiry_steps(market: &impl MarketRepo, items: &impl ItemRepo, cast: &Cast) {
    let (seller, buyer) = (cast.a.id, cast.b.id);
    let mut timed = item(11, SWORD, 1);
    timed.expires_at = Some(at(100));
    stock(items, seller, vec![create(bag(0), timed)]).await;
    let give = side(seller, vec![delete(bag(0), 11, 1)], SWORD, 0);
    market
        .commit(&list(give, vec![sale(L1, SWORD, 10, 1, 11, 0)]))
        .await
        .unwrap();
    let to = Destination::Box {
        slot: 0,
        serial: 11,
    };
    let mut late = buy(side(buyer, vec![], SWORD, -10), L1, 10, 1, 0, to);
    late.at = at(100);
    conflict(market.commit(&late).await);
    let mut end = server(MarketChange::ExpireGoods {
        goods: Goods::Listing(L1),
        returned: reason(1021),
        ended: reason(14),
    });
    end.at = at(99);
    conflict(market.commit(&end).await);
    end.at = at(100);
    market.commit(&end).await.unwrap();
    conflict(market.commit(&end).await);
    let rows = market.load_all().await.unwrap();
    assert!(rows.listings.is_empty() && rows.claims.is_empty() && rows.strays.is_empty());
}

#[tokio::test]
async fn a_sale_moves_goods_and_gold_once() {
    let world = pg().await;
    sale_steps(&world.market, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn a_sale_moves_goods_and_gold_once_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    sale_steps(
        &*world.market,
        &*world.characters,
        &*world.characters,
        &world.cast,
    )
    .await;
}

#[tokio::test]
async fn a_record_that_does_not_fit_changes_nothing() {
    let world = pg().await;
    refusals(&world.market, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn a_record_that_does_not_fit_changes_nothing_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    refusals(
        &*world.market,
        &*world.characters,
        &*world.characters,
        &world.cast,
    )
    .await;
}

#[tokio::test]
async fn a_buy_order_is_filled_and_returned_once() {
    let world = pg().await;
    order_steps(&world.market, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn a_buy_order_is_filled_and_returned_once_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    order_steps(
        &*world.market,
        &*world.characters,
        &*world.characters,
        &world.cast,
    )
    .await;
}

#[tokio::test]
async fn a_hired_merchant_ends_with_all_its_lines() {
    let world = pg().await;
    stall_steps(&world.market, &world.items, &world.characters, &world.cast).await;
}

#[tokio::test]
async fn a_hired_merchant_ends_with_all_its_lines_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    stall_steps(
        &*world.market,
        &*world.characters,
        &*world.characters,
        &world.cast,
    )
    .await;
}

#[tokio::test]
async fn timed_goods_end_with_their_listing() {
    let world = pg().await;
    expiry_steps(&world.market, &world.items, &world.cast).await;
}

#[tokio::test]
async fn timed_goods_end_with_their_listing_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    expiry_steps(&*world.market, &*world.characters, &world.cast).await;
}

/// Puts `amount` potions of the first character on sale for 10 each as the listing `L1`.
async fn on_sale(world: &Pg, amount: i32) {
    let seller = world.cast.a.id;
    let potions = item(11, POTION, amount);
    stock(&world.items, seller, vec![create(bag(0), potions)]).await;
    let give = side(seller, vec![delete(bag(0), 11, amount)], POTION, 0);
    let line = sale(L1, POTION, 10, amount, 11, 0);
    world.market.commit(&list(give, vec![line])).await.unwrap();
}

/// Runs `records` at the same time on connections of their own; how many were committed, the others being
/// refused by a check.
async fn race(world: &Pg, records: Vec<MarketRecord>) -> usize {
    let mut tasks = Vec::new();
    for record in records {
        let repo = PgMarketRepo::new(world.db.pool().clone());
        tasks.push(tokio::spawn(async move { repo.commit(&record).await }));
    }
    let mut committed = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => committed += 1,
            refused => conflict(refused),
        }
    }
    committed
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_buyers_race_for_the_last_piece() {
    let world = pg().await;
    on_sale(&world, 1).await;
    let records = [world.cast.b.id, world.cast.c.id, world.cast.foreigner.id]
        .into_iter()
        .map(|buyer| {
            let to = Destination::Box {
                slot: 0,
                serial: 11,
            };
            buy(side(buyer, vec![], POTION, -10), L1, 10, 1, 0, to)
        })
        .collect();
    assert_eq!(race(&world, records).await, 1);
    let left = everything(&world.market, &world.characters, &world.cast).await;
    assert_eq!(left, (4 * GOLD, 1), "one sold, the others keep their gold");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn buyer_and_cancel_race() {
    let world = pg().await;
    on_sale(&world, 5).await;
    let to = Destination::Box {
        slot: 0,
        serial: 11,
    };
    let bought = buy(side(world.cast.b.id, vec![], POTION, -50), L1, 10, 5, 0, to);
    let cancelled = close(L1, world.cast.a.id, 0);
    assert_eq!(race(&world, vec![bought, cancelled]).await, 1);
    let left = everything(&world.market, &world.characters, &world.cast).await;
    assert_eq!(left, (4 * GOLD, 5));
}

/// The table's own guards: a place for every item, one place only, the slots of each container.
#[tokio::test]
async fn escrowed_item_has_one_place() {
    let world = pg().await;
    on_sale(&world, 5).await;
    let pool = world.db.pool();
    let places: Vec<(i64, i16)> =
        sqlx::query_as("SELECT item_serial, container FROM game.inventory_slot")
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(places, [(11, MARKET_ESCROW_CONTAINER.0)]);
    // The goods cannot go while the listing names them.
    let gone = sqlx::query(
        "WITH s AS (DELETE FROM game.inventory_slot WHERE item_serial = 11)
         DELETE FROM game.item_instance WHERE item_serial = 11",
    )
    .execute(pool)
    .await;
    assert!(gone.is_err());
    let row = world.market.listing(L1).await.unwrap().unwrap();
    assert_eq!(row.item.unwrap().amount, 5);
}

/// `market_claim_sold_check`: item and pieces of a sale come with the buyer and with gold; a name alone may
/// stand on every entry, as the client's box shows items with one.
#[tokio::test]
async fn a_name_may_stand_on_every_entry() {
    let world = pg().await;
    on_sale(&world, 5).await;
    for (gold, item, sold_item, pieces, name, fits) in [
        (9i64, None, Some(POTION), Some(3), Some("Buyer"), true),
        (9, None, None, None, None, true),
        (9, None, None, None, Some("Somebody"), true),
        (0, Some(11i64), None, None, Some("Somebody"), true),
        (9, None, Some(POTION), Some(3), None, false),
        (9, None, Some(POTION), None, Some("Buyer"), false),
        (9, None, None, Some(3), Some("Buyer"), false),
        (9, None, Some(POTION), Some(0), Some("Buyer"), false),
        (0, Some(11), Some(POTION), Some(3), Some("Buyer"), false),
    ] {
        let mut tx = world.db.pool().begin().await.unwrap();
        if item.is_some() {
            // An item has one place: it leaves the escrow for the box.
            sqlx::query("DELETE FROM game.market_listing WHERE item_serial = 11")
                .execute(&mut *tx)
                .await
                .unwrap();
        }
        let entry = sqlx::query(
            "INSERT INTO game.market_claim (character_id, reason, gold, tax, item_serial,
                                            sold_item_id, sold_amount, partner_name, created_at)
             VALUES ($1, 1, $2, 0, $3, $4, $5, $6, now())",
        )
        .bind(world.cast.a.id.0)
        .bind(gold)
        .bind(item)
        .bind(sold_item)
        .bind(pieces)
        .bind(name)
        .execute(&mut *tx)
        .await;
        let violated = entry
            .as_ref()
            .err()
            .and_then(|error| error.as_database_error()?.constraint());
        let expected = (!fits).then_some("market_claim_sold_check");
        assert_eq!(
            violated, expected,
            "{sold_item:?} {pieces:?} {name:?}: {entry:?}"
        );
        tx.rollback().await.unwrap();
    }
}

#[tokio::test]
async fn bank_and_bag_slot_checks_are_unchanged() {
    let world = pg().await;
    let (character, account) = (world.cast.a.id.0, world.cast.a.account.0);
    // (container, slots): the last one fits, the next does not.
    let sizes: [(i16, i32); 6] = [(2, 32), (3, 40), (4, 100), (5, 160), (100, 128), (101, 256)];
    for (serial, (container, size)) in (900i64..).zip(sizes) {
        for (slot, fits) in [(size - 1, true), (size, false), (-1, false)] {
            let (who, bank) = if container == 5 {
                (None, Some(account))
            } else {
                (Some(character), None)
            };
            let mut tx = world.db.pool().begin().await.unwrap();
            sqlx::query(
                "INSERT INTO game.item_instance (item_serial, item_id, amount) VALUES ($1, $2, 1)",
            )
            .bind(serial)
            .bind(POTION)
            .execute(&mut *tx)
            .await
            .unwrap();
            let placed = sqlx::query(
                "INSERT INTO game.inventory_slot
                     (item_serial, container, character_id, account_id, slot_number)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(serial)
            .bind(container)
            .bind(who)
            .bind(bank)
            .bind(slot)
            .execute(&mut *tx)
            .await;
            assert_eq!(placed.is_ok(), fits, "container {container} slot {slot}");
            tx.rollback().await.unwrap();
        }
    }
    // 103 belongs to a clan (game/0510), never to a character.
    let slots = "inventory_slot_slot_number_check";
    let owner = "inventory_slot_owner_check";
    for (container, refusal) in [
        (1i16, slots),
        (6, slots),
        (99, slots),
        (102, slots),
        (103, owner),
    ] {
        let placed = sqlx::query(
            "INSERT INTO game.inventory_slot (item_serial, container, character_id, slot_number)
             VALUES (1, $1, $2, 0)",
        )
        .bind(container)
        .bind(character)
        .execute(world.db.pool())
        .await;
        let error = placed.unwrap_err();
        assert_eq!(
            error.as_database_error().and_then(|e| e.constraint()),
            Some(refusal),
            "container {container}"
        );
    }
}

/// An answer that is lost leaves the caller with one thing to do: read again. Both cases are readable.
#[tokio::test]
async fn an_unknown_outcome_is_read_back() {
    let world = mem().await;
    let seller = world.cast.a.id;
    stock(
        &*world.characters,
        seller,
        vec![create(bag(0), item(11, POTION, 5))],
    )
    .await;
    let give = || side(seller, vec![delete(bag(0), 11, 5)], POTION, 0);
    let listed = list(give(), vec![sale(L1, POTION, 10, 5, 11, 0)]);
    world.characters.inject_txn_fault(TxnFault::Refuse);
    conflict(world.market.commit(&listed).await);
    assert!(world.market.listing(L1).await.unwrap().is_none());
    world.characters.inject_txn_fault(TxnFault::LoseAnswer);
    let lost = world.market.commit(&listed).await;
    assert!(matches!(lost, Err(SocialRepoError::OutcomeUnknown(_))));
    assert!(world.market.listing(L1).await.unwrap().is_some());
    assert!(entry(&*world.characters, seller).await.1.is_empty());
}

/// The rows of the economy log are what each character carries, and expired goods end with a pair.
#[tokio::test]
async fn the_log_names_what_each_side_carries() {
    let world = pg().await;
    let mut timed = item(11, POTION, 5);
    timed.expires_at = Some(at(100));
    let seller = world.cast.a.id;
    stock(&world.items, seller, vec![create(bag(0), timed)]).await;
    let give = side(seller, vec![delete(bag(0), 11, 5)], POTION, 0);
    let line = sale(L1, POTION, 10, 5, 11, 0);
    world.market.commit(&list(give, vec![line])).await.unwrap();
    let mut end = server(MarketChange::ExpireGoods {
        goods: Goods::Listing(L1),
        returned: reason(1021),
        ended: reason(14),
    });
    end.at = at(100);
    world.market.commit(&end).await.unwrap();
    let log = PgEconomyLog::new(world.db.pool().clone());
    let rows = log.rows_of(seller).await.unwrap();
    let rows: Vec<_> = rows.iter().map(|r| (r.reason, r.amount)).collect();
    assert_eq!(rows, [(20, Some(-5)), (1021, Some(5)), (14, Some(-5))]);
}

#[tokio::test]
async fn deleting_a_seller_closes_the_listings() {
    let world = pg().await;
    on_sale(&world, 5).await;
    let seller = world.cast.a.id;
    let deposit = side(seller, vec![], POTION, -100);
    let wanted = order(L2, PLANK, 10, 10);
    world
        .market
        .commit(&list(deposit, vec![wanted]))
        .await
        .unwrap();
    let deletion = PgCharacterDeletion::new(world.db.pool().clone());
    deletion.delete(seller, at(20)).await.unwrap();
    let rows = world.market.load_all().await.unwrap();
    assert!(rows.listings.is_empty() && rows.strays.is_empty());
    let waiting = in_box(&world.market, seller).await;
    let waiting: Vec<_> = waiting.iter().map(|c| (c.1, c.2)).collect();
    assert_eq!(
        waiting,
        [
            (ClaimReason::Cancelled, (11, 5)),
            (ClaimReason::Cancelled, (100, 0))
        ]
    );
    assert!(world.characters.load(seller).await.unwrap().is_none());
    conflict(deletion.delete(seller, at(21)).await);
}

/// Uses and wear stay in memory until a save writes them; goods that change hands take what memory knows,
/// or a used item would come back from the market as good as it was at the last save.
async fn duration_steps(market: &impl MarketRepo, items: &impl ItemRepo, cast: &Cast) {
    let (seller, buyer) = (cast.a.id, cast.b.id);
    let stored = vec![
        create(bag(0), item(11, SWORD, 1)),
        create(bag(1), item(12, SWORD, 1)),
    ];
    stock(items, seller, stored).await;
    let give = |slot, serial| side(seller, vec![delete(bag(slot), serial, 1)], SWORD, 0);
    let mut worn = sale(L1, SWORD, 10, 1, 11, 0);
    worn.offer = Offer::Sale {
        serial: 11,
        slot: 0,
        duration: 2,
        flag: 0,
    };
    market.commit(&list(give(0, 11), vec![worn])).await.unwrap();
    let row = market.listing(L1).await.unwrap().unwrap();
    assert_eq!(row.item.unwrap().duration, 2);

    let deposit = side(buyer, vec![], SWORD, -10);
    let wanted = order(L2, SWORD, 10, 1);
    market.commit(&list(deposit, vec![wanted])).await.unwrap();
    let fill = MarketChange::Fill {
        listing: L2,
        unit_price: 10,
        amount: 1,
        tax: 1,
        to: BoxEntry::New {
            slot: 0,
            serial: 12,
            duration: 3,
        },
        reasons: sold(),
        flag: 0,
    };
    let made = market.commit(&record(give(1, 12), fill)).await.unwrap();
    // The numbers a step answers are those of the entries it made, each in its owner's box.
    let goods = market.holdings(buyer).await.unwrap();
    assert!(goods.listings.is_empty() && goods.stalls.is_empty());
    assert_eq!(made.goods, Some(goods.claims[0].id));
    match &goods.claims[0].content {
        ClaimContent::Item(item) => assert_eq!((item.serial, item.duration), (12, 3)),
        gold => panic!("goods expected: {gold:?}"),
    }
    let sold = market.holdings(seller).await.unwrap();
    assert_eq!((sold.listings.len(), sold.claims.len()), (1, 1));
    assert_eq!(made.gold, Some(sold.claims[0].id));
    assert_eq!(
        sold.claims[0].content,
        ClaimContent::Gold { gold: 9, tax: 1 }
    );
}

#[tokio::test]
async fn goods_keep_the_duration_memory_knows() {
    let world = pg().await;
    duration_steps(&world.market, &world.items, &world.cast).await;
}

#[tokio::test]
async fn goods_keep_the_duration_memory_knows_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    duration_steps(&*world.market, &*world.characters, &world.cast).await;
}

/// P9-604: a sale lists only the stored item the game judged: with the judged flag, unexpired and not of the test
/// shop; the database refuses any other, whatever the game sent.
async fn judged_sale_steps(market: &impl MarketRepo, items: &impl ItemRepo, cast: &Cast) {
    let seller = cast.a.id;
    let mut flagged = item(11, SWORD, 1);
    flagged.item_flag = 3;
    let mut test_shop = item(12, SWORD, 1);
    test_shop.is_test_shop_item = true;
    let mut expired = item(13, SWORD, 1);
    // The listing runs at `at(10)`.
    expired.expires_at = Some(at(10));
    let stored = vec![
        create(bag(0), flagged),
        create(bag(1), test_shop),
        create(bag(2), expired),
        create(bag(3), item(14, SWORD, 1)),
    ];
    stock(items, seller, stored).await;
    let give = |slot, serial| side(seller, vec![delete(bag(slot), serial, 1)], SWORD, 0);
    for (slot, serial) in [(0, 11), (1, 12), (2, 13)] {
        let line = sale(L1, SWORD, 10, 1, serial, 0);
        conflict(market.commit(&list(give(slot, serial), vec![line])).await);
        assert!(market.listing(L1).await.unwrap().is_none(), "{serial}");
    }
    // Vacuum guard: the plain sword with the judged flag is listed.
    let line = sale(L1, SWORD, 10, 1, 14, 0);
    market.commit(&list(give(3, 14), vec![line])).await.unwrap();
    assert!(market.listing(L1).await.unwrap().is_some());
}

#[tokio::test]
async fn a_sale_lists_only_the_judged_item() {
    let world = pg().await;
    judged_sale_steps(&world.market, &world.items, &world.cast).await;
}

#[tokio::test]
async fn a_sale_lists_only_the_judged_item_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    judged_sale_steps(&*world.market, &*world.characters, &world.cast).await;
}

/// P9-605: delivered pieces join a stack in the box only when the whole stored item matches: the flag, the test
/// shop mark, the end of a timed item and the runes, not the item number alone; another stack of the same item
/// stays apart.
async fn joined_stack_steps(market: &impl MarketRepo, items: &impl ItemRepo, cast: &Cast) {
    let (buyer, seller) = (cast.a.id, cast.b.id);
    let mut timed = item(12, POTION, 5);
    timed.expires_at = Some(at(1_000));
    let mut test_shop = item(13, POTION, 5);
    test_shop.is_test_shop_item = true;
    let mut runed = item(14, POTION, 5);
    runed.runes[0].value = 3;
    let mut flagged = item(15, POTION, 5);
    flagged.item_flag = 3;
    let stored = vec![
        create(bag(0), item(11, POTION, 10)),
        create(bag(1), timed),
        create(bag(2), test_shop),
        create(bag(3), runed),
        create(bag(4), flagged),
        create(bag(5), item(16, POTION, 5)),
    ];
    stock(items, seller, stored).await;
    let placed = list(
        side(buyer, vec![], POTION, -100_000),
        vec![order(L1, POTION, 1_000, 100)],
    );
    market.commit(&placed).await.unwrap();
    let fill = |ops, amount, to, flag| {
        record(
            side(seller, ops, POTION, 0),
            MarketChange::Fill {
                listing: L1,
                unit_price: 1_000,
                amount,
                tax: 0,
                to,
                reasons: sold(),
                flag,
            },
        )
    };
    let first = BoxEntry::New {
        slot: 0,
        serial: 11,
        duration: DURATION,
    };
    market
        .commit(&fill(vec![delete(bag(0), 11, 10)], 10, first, 0))
        .await
        .unwrap();
    let claim = in_box(market, buyer).await[0].0;
    let join = BoxEntry::Join {
        claim,
        slot: 0,
        serial: 11,
        from: 10,
    };
    for (slot, serial, flag) in [(1, 12, 0), (2, 13, 0), (3, 14, 0), (4, 15, 3)] {
        let other = fill(vec![delete(bag(slot), serial, 5)], 5, join, flag);
        conflict(market.commit(&other).await);
        assert_eq!(in_box(market, buyer).await[0].2, (11, 10), "{serial}");
    }
    // Vacuum guard: the same item joins.
    let same = fill(vec![delete(bag(5), 16, 5)], 5, join, 0);
    market.commit(&same).await.unwrap();
    assert_eq!(in_box(market, buyer).await[0].2, (11, 15));
}

#[tokio::test]
async fn only_the_same_item_joins_a_stack() {
    let world = pg().await;
    joined_stack_steps(&world.market, &world.items, &world.cast).await;
}

#[tokio::test]
async fn only_the_same_item_joins_a_stack_in_memory() {
    let world = mem().await;
    // In memory the characters are the item repository.
    joined_stack_steps(&*world.market, &*world.characters, &world.cast).await;
}

/// The read after a lost answer sees how the record ended: it waits while the record still runs. The
/// record is held between its last statement and its commit by a transaction of the test that has done the
/// same steps.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn holdings_wait_for_a_record_that_still_runs() {
    let world = pg().await;
    on_sale(&world, 5).await;
    let seller = world.cast.a.id;
    let mut running = world.db.pool().begin().await.unwrap();
    sqlx::query("SELECT 1 FROM game.market_listing WHERE market_listing_id = $1 FOR UPDATE")
        .bind(L1.0)
        .execute(&mut *running)
        .await
        .unwrap();
    sqlx::query("UPDATE game.market_listing SET unit_price = 11 WHERE market_listing_id = $1")
        .bind(L1.0)
        .execute(&mut *running)
        .await
        .unwrap();
    let repo = PgMarketRepo::new(world.db.pool().clone());
    let mut reading = tokio::spawn(async move { repo.holdings(seller).await });
    let early = tokio::time::timeout(std::time::Duration::from_millis(300), &mut reading).await;
    assert!(
        early.is_err(),
        "it does not answer what may be over in a moment"
    );
    running.commit().await.unwrap();
    let rows = reading.await.unwrap().unwrap();
    assert_eq!(rows.listings[0].unit_price, 11);
}

/// P9-427-M3, M4: the write's own guard. Under the row lock the purchase check refuses a stale sale first (P9-548), so
/// the SQL guard of the write is reached only by a write that read another number of pieces than the row holds: the
/// last-piece delete and the part-sale update then touch nothing and name that guard (`PIECES_MOVED`).
#[tokio::test]
async fn a_write_that_read_another_number_of_pieces_touches_nothing() {
    let world = pg().await;
    on_sale(&world, 40).await;
    let pool = world.db.pool();
    let left = || async {
        sqlx::query_scalar::<_, i32>(
            "SELECT amount_left FROM game.market_listing WHERE market_listing_id = $1",
        )
        .bind(L1.0)
        .fetch_optional(pool)
        .await
        .unwrap()
    };
    assert_eq!(left().await, Some(40), "vacuum guard: the listing holds 40");
    let guard = "the locked listing does not hold the pieces the check saw";
    // The last pieces as a write that read 41 left: the delete finds no row with 41.
    let last = ro_db::market::lower_for_test(pool, L1, 41, 41).await;
    assert!(
        matches!(last, Err(SocialRepoError::Conflict(why)) if why == guard),
        "{last:?}"
    );
    assert_eq!(left().await, Some(40), "the delete touched nothing");
    // A part as a write that read 50 left: the update finds no row with more than 45.
    let part = ro_db::market::lower_for_test(pool, L1, 50, 45).await;
    assert!(
        matches!(part, Err(SocialRepoError::Conflict(why)) if why == guard),
        "{part:?}"
    );
    assert_eq!(left().await, Some(40), "the update touched nothing");
}

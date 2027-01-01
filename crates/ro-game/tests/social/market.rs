//! The market's owner (Phase 6 Task 15): the whole way of every step through World's place, the instances
//! and the persistence writer, the races, the lost answers, the box and the ends. The proof under random
//! faults is in the `anti_dupe` binary.

use jiff::SignedDuration;
use ro_content::king_title::KingTitleRow;
use ro_content::{KingTitleId, KingTitleTable, Nation, TitleBonus};
use ro_db::market::{
    ClaimContent, ClaimId, ClaimReason, ListingId, ListingRow, MarketCommitted, MarketError,
    MarketRecord, MarketRows,
};
use ro_db::{ItemOpRecord, ItemRepo, MarketRepo, Place, ReasonCode};
use ro_game::event::castle_war::tax::CollectedTax;
use ro_game::social::market::{
    Market, MarketRules, MerchantKey, MerchantKind, Merchants, NewLines, NewOrders, OrderTerms,
    Shelf, Spot, spawn_sweep,
};
use ro_game::social::{MarketAnswer, MarketCommand, MarketHandle};
use ro_game::world::ranking::title::KingTitles;
use ro_protocol::enums::EExternalBonusTypes;

use super::*;

#[path = "merchant.rs"]
mod merchant;
#[path = "orders.rs"]
mod orders;

/// The market, whose reads of one character the test can hold.
#[derive(Debug)]
struct HeldReads {
    market: Arc<MemMarketRepo>,
    open: Arc<Semaphore>,
}

impl MarketRepo for HeldReads {
    async fn load_all(&self) -> Result<MarketRows, DbError> {
        self.market.load_all().await
    }

    async fn listing(&self, id: ListingId) -> Result<Option<ListingRow>, DbError> {
        self.market.listing(id).await
    }

    async fn claims(
        &self,
        character: CharacterId,
    ) -> Result<Vec<ro_db::market::ClaimRow>, DbError> {
        self.market.claims(character).await
    }

    async fn holdings(&self, character: CharacterId) -> Result<MarketRows, DbError> {
        let _permit = self.open.acquire().await.unwrap();
        self.market.holdings(character).await
    }

    async fn commit(&self, record: &MarketRecord) -> Result<MarketCommitted, MarketError> {
        self.market.commit(record).await
    }
}

const TERMS: OrderTerms = OrderTerms {
    open_limit: 3,
    lasts: SignedDuration::from_hours(24),
};

/// A seller and two buyers, each in an instance of its own, the writer and the owner.
struct Bazaar {
    clock: Arc<ManualClock>,
    characters: Arc<MemCharacterRepo>,
    market: Arc<MemMarketRepo>,
    commits: Arc<Gate>,
    reads: Arc<Semaphore>,
    handle: MarketHandle,
    wire: mpsc::UnboundedReceiver<Sent>,
    merchants: watch::Receiver<Merchants>,
    /// What the owner tells the castle's ledger of the tax (P9-491).
    taxes: mpsc::UnboundedReceiver<CollectedTax>,
    /// The book of the king's titles, as the ranking service publishes it to the owner (K412 (8)).
    kings: watch::Sender<Arc<KingTitles>>,
    stages: Vec<Stage>,
    who: [CharacterId; 3],
}

type Ask = tokio::task::JoinHandle<Result<MarketAnswer, SocialRefusal>>;

const SELLER: usize = 0;
const BUYER: usize = 1;
const OTHER: usize = 2;

fn sword(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), SWORD, 1, 0)
}

impl Bazaar {
    /// The three with these items in their first slots; a character without a stage does not play.
    async fn new(items: [&[ItemInstance]; 3], plays: [bool; 3]) -> Self {
        let clock = Arc::new(ManualClock::new(START_MS));
        let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
        let characters = Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone()));
        let market = Arc::new(MemMarketRepo::new(characters.clone()));
        let clans = Arc::new(MemClanRepo::new(characters.clone(), market.clone()));
        let mut who = Vec::new();
        for name in ["seller", "buyer", "other"] {
            who.push(character(&accounts, &characters, name).await);
        }
        let who: [CharacterId; 3] = who.try_into().unwrap();
        for (owner, held) in who.iter().zip(items) {
            let ops = (0..).zip(held).map(|(slot, item)| ItemOpRecord::Create {
                at: Place {
                    container: 2,
                    slot_number: slot,
                },
                item: item.to_row().unwrap(),
            });
            let stock = ItemTxnRecord {
                ops: ops.collect(),
                ..side(*owner)
            };
            characters.apply_txn(&stock).await.unwrap();
        }
        let commits = Arc::new(Gate {
            repos: SocialRepos::new(clans, market.clone()),
            open: Arc::new(Semaphore::new(Semaphore::MAX_PERMITS)),
            loses: Arc::default(),
        });
        let (persist, _writer) = spawn_writer_with(
            characters.clone(),
            characters.clone(),
            commits.clone(),
            PersistConfig::default(),
            clock.clone() as Arc<dyn Clock>,
        );
        let mut stages = Vec::new();
        for ((owner, held), plays) in who.iter().zip(items).zip(plays) {
            if plays {
                let held: Vec<(u16, ItemInstance)> = (0..).zip(held.iter().copied()).collect();
                let (persist, clock) = (persist.clone(), clock.clone());
                let out = Arc::new(NoTransfers);
                stages.push(Stage::new(persist, clock, *owner, &held, out));
            }
        }
        let reads = Arc::new(Semaphore::new(Semaphore::MAX_PERMITS));
        let kings = watch::Sender::new(Arc::new(KingTitles::default()));
        let (handle, wire, merchants, taxes) =
            open(&market, &reads, &commits, &clock, 100_000, &kings).await;
        Self {
            clock,
            characters,
            market,
            commits,
            reads,
            handle,
            wire,
            merchants,
            taxes,
            kings,
            stages,
            who,
        }
    }

    /// Who holds which king's title of Lunaskar from now on, as (character, title); nobody else holds one.
    pub(super) fn titled(&self, holders: &[(usize, KingTitleId)]) {
        let book = holders
            .iter()
            .map(|(who, title)| (Nation::Karus, *title, self.who[*who]));
        self.kings.send_replace(Arc::new(KingTitles::new(book)));
    }

    /// The process starts again: the owner loads what the database holds.
    async fn restart_owner(&mut self) {
        let (handle, wire, merchants, taxes) = open(
            &self.market,
            &self.reads,
            &self.commits,
            &self.clock,
            200_000,
            &self.kings,
        )
        .await;
        self.handle = handle;
        self.wire = wire;
        self.merchants = merchants;
        self.taxes = taxes;
    }

    fn ask(&self, by: usize, command: MarketCommand) -> Ask {
        let (handle, by) = (self.handle.clone(), self.who[by]);
        tokio::spawn(async move { handle.ask(by, command).await })
    }

    /// Lets everything happen that can.
    async fn run(&mut self) {
        for _ in 0..8 {
            tokio::time::sleep(SETTLED).await;
            while let Ok(sent) = self.wire.try_recv() {
                let stage = self.stages.iter().find(|stage| {
                    stage.who == sent.to && stage.instance.player(stage.hero).is_some()
                });
                match stage {
                    Some(stage) => stage.give(sent.admission.unwrap_or(ADMISSION), sent.input),
                    None => sent.input.absent(),
                }
            }
            for stage in &mut self.stages {
                stage.tick();
            }
        }
    }

    /// Asks and runs to the end.
    async fn does(
        &mut self,
        by: usize,
        command: MarketCommand,
    ) -> Result<MarketAnswer, SocialRefusal> {
        let asked = self.ask(by, command);
        self.run().await;
        assert!(asked.is_finished(), "every command has an end");
        asked.await.unwrap()
    }

    async fn sells(&mut self, item: ItemInstance, count: u32, unit_price: i64) -> ListingId {
        let command = sell(item, count, unit_price);
        match self.does(SELLER, command).await {
            Ok(MarketAnswer::Listed(id)) => id,
            other => panic!("not listed: {other:?}"),
        }
    }

    /// The taxes told to the castle's ledger since the last look.
    fn taxes_told(&mut self) -> Vec<CollectedTax> {
        std::iter::from_fn(|| self.taxes.try_recv().ok()).collect()
    }

    async fn own(&self, who: usize) -> Arc<Shelf> {
        match self.handle.ask(self.who[who], MarketCommand::Own).await {
            Ok(MarketAnswer::Own(shelf)) => shelf,
            other => panic!("no shelf: {other:?}"),
        }
    }

    /// The box as (reason, serial and pieces, or gold and tax).
    async fn in_box(&self, who: usize) -> Vec<(ClaimReason, (i64, i64))> {
        let shelf = self.own(who).await;
        let holds = |content: &ClaimContent| match content {
            ClaimContent::Item(item) => (item.serial, i64::from(item.amount)),
            ClaimContent::Gold { gold, tax } => (*gold, *tax),
        };
        shelf
            .claims
            .values()
            .map(|claim| (claim.reason, holds(&claim.content)))
            .collect()
    }

    async fn first_entry(&self, who: usize) -> ClaimId {
        *self.own(who).await.claims.keys().next().unwrap()
    }

    /// The stored gold and the stored bag (serial, pieces).
    async fn stored(&self, who: usize) -> (i64, Vec<(i64, i32)>) {
        let row = self.characters.load(self.who[who]).await.unwrap().unwrap();
        let mut items: Vec<(i64, i32)> = self
            .characters
            .held_items(self.who[who])
            .iter()
            .map(|item| (item.serial, item.amount))
            .collect();
        items.sort_unstable();
        (row.gold, items)
    }

    /// What the owner knows of everybody is what the database holds, and the gold and the pieces of the
    /// world are what they were, less the tax.
    async fn is_whole(&self, gold: i64, pieces: i64) {
        let (mut all_gold, mut all_pieces) = (0, 0);
        for who in 0..3 {
            let shelf = self.own(who).await;
            let rows = self.market.holdings(self.who[who]).await.unwrap();
            assert_eq!(shelf.stall.as_ref(), rows.stalls.first());
            assert_eq!(
                shelf.listings.values().cloned().collect::<Vec<_>>(),
                rows.listings
            );
            assert_eq!(
                shelf.claims.values().cloned().collect::<Vec<_>>(),
                rows.claims
            );
            let (carried, items) = self.stored(who).await;
            all_gold += carried;
            all_pieces += items.iter().map(|i| i64::from(i.1)).sum::<i64>();
            for row in rows.listings {
                all_gold += row.escrow_gold;
                all_pieces += row.item.map_or(0, |item| i64::from(item.amount));
            }
            for claim in rows.claims {
                match claim.content {
                    ClaimContent::Item(item) => all_pieces += i64::from(item.amount),
                    ClaimContent::Gold { gold, .. } => all_gold += gold,
                }
            }
        }
        assert_eq!((all_gold, all_pieces), (gold, pieces));
    }
}

async fn open(
    market: &Arc<MemMarketRepo>,
    reads: &Arc<Semaphore>,
    commits: &Arc<Gate>,
    clock: &Arc<ManualClock>,
    first_serial: i64,
    kings: &watch::Sender<Arc<KingTitles>>,
) -> (
    MarketHandle,
    mpsc::UnboundedReceiver<Sent>,
    watch::Receiver<Merchants>,
    mpsc::UnboundedReceiver<CollectedTax>,
) {
    let repo = Arc::new(HeldReads {
        market: market.clone(),
        open: reads.clone(),
    });
    let (tx, wire) = mpsc::unbounded_channel();
    let serials = Box::new(CountingSerials::starting_at(first_serial));
    let (taxes, told) = mpsc::unbounded_channel();
    let owner = Market::load(
        repo,
        Arc::new(with_titles(content())),
        MarketRules::default(),
        serials,
    )
    .await
    .unwrap()
    .refusing_orders_for([NOT_ORDERED])
    .reporting_tax(taxes)
    .sparing_tax_by_title(kings.subscribe());
    let deps = ActorDeps {
        route: Arc::new(Wire(tx)),
        commits: commits.clone(),
        clock: clock.clone(),
        queue: number(8),
    };
    let merchants = owner.merchants();
    (spawn(owner, deps).0, wire, merchants, told)
}

/// The Trader, as content 1005 seeds it (K412 (8), F 18550): no tax in the marketplace nor at a hired merchant.
pub(super) const TRADER: KingTitleId = match KingTitleId::new(13) {
    Some(title) => title,
    None => KingTitleId::KING,
};
/// A title of the test's own without a privilege.
pub(super) const PLAIN: KingTitleId = match KingTitleId::new(2) {
    Some(title) => title,
    None => KingTitleId::KING,
};
/// A title of the test's own that spares the tax of the marketplace only.
pub(super) const AUCTION_ONLY: KingTitleId = match KingTitleId::new(3) {
    Some(title) => title,
    None => KingTitleId::KING,
};
/// A title of the test's own that spares the tax of a hired merchant only.
pub(super) const MERCHANT_ONLY: KingTitleId = match KingTitleId::new(4) {
    Some(title) => title,
    None => KingTitleId::KING,
};

/// `content` with the four titles above.
fn with_titles(mut content: Content) -> Content {
    let row = |title: KingTitleId| KingTitleRow {
        title: i16::from(title.get()),
        name: format!("Title {}", title.get()),
        required_class: None,
        required_gender: None,
    };
    let privilege = |title: KingTitleId, kind| {
        let bonus = TitleBonus {
            kind,
            value: 1,
            is_percent: false,
        };
        (i16::from(title.get()), bonus)
    };
    content.king_titles = KingTitleTable::new(
        [TRADER, PLAIN, AUCTION_ONLY, MERCHANT_ONLY].map(row),
        [
            privilege(TRADER, EExternalBonusTypes::FreeAhTax),
            privilege(TRADER, EExternalBonusTypes::FreeMerchantTax),
            privilege(AUCTION_ONLY, EExternalBonusTypes::FreeAhTax),
            privilege(MERCHANT_ONLY, EExternalBonusTypes::FreeMerchantTax),
        ],
        [],
    )
    .unwrap();
    content
}

/// Orders made in the middle of the zone's second channel.
fn offer(lines: NewLines, terms: OrderTerms) -> MarketCommand {
    MarketCommand::Offer(Box::new(NewOrders {
        lines,
        spot: spot("seller"),
        terms,
    }))
}

fn spot(who: &str) -> Spot {
    Spot {
        zone: ZoneId(common::DORION),
        channel: 2,
        position: glam::IVec3::new(100, -200, 30),
        yaw: 90.0,
        name: format!("{who}_hero"),
        race: 12,
    }
}

fn sell(item: ItemInstance, count: u32, unit_price: i64) -> MarketCommand {
    offer(NewLines::Sells(vec![(item, count, unit_price)]), TERMS)
}

fn order(item: ItemId, count: u32, unit_price: i64) -> MarketCommand {
    offer(NewLines::Buys(vec![(item, count, unit_price)]), TERMS)
}

/// [`order`] of the player whose name starts with `who`: the instance names the figure after the player, and
/// the repository reads the name of the character.
fn order_of(who: &str, item: ItemId, count: u32, unit_price: i64) -> MarketCommand {
    MarketCommand::Offer(Box::new(NewOrders {
        lines: NewLines::Buys(vec![(item, count, unit_price)]),
        spot: spot(who),
        terms: TERMS,
    }))
}

fn buy(listing: ListingId, count: u32, unit_price: i64) -> MarketCommand {
    MarketCommand::Buy {
        listing,
        count,
        unit_price,
    }
}

/// An item of the content nobody may order here.
const NOT_ORDERED: ItemId = building::PLANK;

const ALL_GOLD: i64 = 3 * START_GOLD;

/// A part of a stack goes on sale, a part of that is bought, both sides take their entries out of the box.
#[tokio::test(start_paused = true)]
async fn a_sale_goes_the_whole_way() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack], &[], &[]], [true; 3]).await;
    let listing = b.sells(stack, 30, 10).await;
    assert_eq!(b.stages[SELLER].state().1, [(0, 1, 10)]);
    let row = b.own(SELLER).await.listings[&listing].clone();
    assert_eq!((row.amount_left, row.unit_price), (30, 10));
    assert_eq!(row.expires_at, at().checked_add(TERMS.lasts).ok());

    // The buyer pays the listed price and nothing more; the tax, rounded up, is the seller's.
    assert_eq!(
        b.does(BUYER, buy(listing, 12, 10)).await,
        Ok(MarketAnswer::Done)
    );
    assert_eq!(b.stages[BUYER].state(), (START_GOLD - 120, Vec::new()));
    let bought = b.in_box(BUYER).await;
    assert_eq!((bought.len(), bought[0].0), (1, ClaimReason::Bought));
    assert_eq!(bought[0].1.1, 12);
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (116, 4))]);
    b.is_whole(ALL_GOLD - 4, 40).await;

    let claim = b.first_entry(BUYER).await;
    let took = b.does(BUYER, MarketCommand::Collect { claim }).await;
    assert_eq!(took, Ok(MarketAnswer::Done));
    assert_eq!(b.stages[BUYER].state().1.len(), 1);
    let again = b.does(BUYER, MarketCommand::Collect { claim }).await;
    assert_eq!(again, Err(SocialRefusal::NoClaim));
    let claim = b.first_entry(SELLER).await;
    b.does(SELLER, MarketCommand::Collect { claim })
        .await
        .unwrap();
    assert_eq!(b.stages[SELLER].state().0, START_GOLD + 116);
    // The rows of the log: the price and the tax apart, together what the seller got.
    let log = b.characters.economy_log(b.who[SELLER]);
    let gold: Vec<_> = log
        .iter()
        .filter_map(|r| Some((r.reason, r.gold_delta?)))
        .collect();
    assert_eq!(gold, [(4, 120), (1022, -4)]);

    // The rest comes back under the serial it had on sale, and a taken back listing is gone.
    let cancel = MarketCommand::Cancel { listing };
    assert_eq!(b.does(SELLER, cancel.clone()).await, Ok(MarketAnswer::Done));
    let back = b.in_box(SELLER).await;
    assert_eq!((back[0].0, back[0].1.1), (ClaimReason::Cancelled, 18));
    assert_eq!(b.does(SELLER, cancel).await, Err(SocialRefusal::NoListing));
    b.is_whole(ALL_GOLD - 4, 40).await;
}

/// P9-491 (Phase 7 Task 23b): the tax of a committed sale, bought from a listing or given to a buy order, is told
/// to the castle's ledger once, after the commit; a listing and a refused purchase tell nothing.
#[tokio::test(start_paused = true)]
async fn a_committed_sale_tells_its_tax_once() {
    let stack = potions(1, 40);
    let more = potions(2, 20);
    let mut b = Bazaar::new([&[stack, more], &[], &[]], [true; 3]).await;
    let listing = b.sells(stack, 30, 10).await;
    let too_many = b.does(BUYER, buy(listing, 31, 10)).await;
    assert!(too_many.is_err(), "{too_many:?}");
    assert_eq!(
        b.taxes_told(),
        [],
        "a listing and a refused purchase tell nothing"
    );

    b.does(BUYER, buy(listing, 12, 10)).await.unwrap();
    // Vacuum guard: the sale took its tax, 3 % of 120 rounded up.
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (116, 4))]);
    b.does(OTHER, order_of("other", POTION, 20, 10))
        .await
        .unwrap();
    let line = *b.own(OTHER).await.listings.keys().next().unwrap();
    let fill = MarketCommand::Fill {
        listing: line,
        item: more,
        count: 15,
        unit_price: 10,
    };
    b.does(SELLER, fill).await.unwrap();
    let tax = |gold| CollectedTax::of_committed_sale(Gold(gold)).unwrap();
    // 3 % of 150 rounded up.
    assert_eq!(b.taxes_told(), [tax(4), tax(5)]);
    b.is_whole(ALL_GOLD - 9, 60).await;
}

/// K412 (8) (official, F 18550): the Trader pays no tax in the marketplace, neither for goods bought from its listing
/// nor for goods it gives to a buy order. Without a title, with a title without the privilege, or with the privilege
/// of the hired merchant only, the seller pays the 3 % as before. Who ordered the goods holding the title spares the
/// giver nothing: the seller pays the tax.
#[tokio::test(start_paused = true)]
async fn the_trader_sells_in_the_marketplace_without_tax() {
    let stack = potions(1, 40);
    let more = potions(2, 20);
    let mut b = Bazaar::new([&[stack, more], &[], &[]], [true; 3]).await;
    let listing = b.sells(stack, 30, 10).await;
    let tax = |gold| CollectedTax::of_committed_sale(Gold(gold)).unwrap();
    // 3 % of 50 rounded up, for each title but the Trader's.
    let paying: [&[(usize, KingTitleId)]; 3] =
        [&[], &[(SELLER, PLAIN)], &[(SELLER, MERCHANT_ONLY)]];
    for holders in paying {
        b.titled(holders);
        b.does(BUYER, buy(listing, 5, 10)).await.unwrap();
        assert_eq!(b.taxes_told(), [tax(2)], "{holders:?}");
    }
    b.titled(&[(SELLER, TRADER)]);
    b.does(BUYER, buy(listing, 5, 10)).await.unwrap();
    assert_eq!(b.taxes_told(), [], "the Trader's sale");
    // K357 (6): the gold of one listing collects in its one open entry; the three taxed sales gave 48 and 2 of tax
    // each, the Trader's adds the whole 50 and no tax.
    assert_eq!(
        b.in_box(SELLER).await,
        [(ClaimReason::Sold, (3 * 48 + 50, 3 * 2))],
        "the whole price"
    );

    b.does(OTHER, order_of("other", POTION, 20, 10))
        .await
        .unwrap();
    let line = *b.own(OTHER).await.listings.keys().next().unwrap();
    // The stack in the bag exactly as it is: 20 pieces, then the 10 left of them under the same serial.
    let fill = |item, count| MarketCommand::Fill {
        listing: line,
        item,
        count,
        unit_price: 10,
    };
    b.does(SELLER, fill(more, 10)).await.unwrap();
    assert_eq!(b.taxes_told(), [], "the Trader gives to a buy order");
    b.titled(&[(OTHER, TRADER)]);
    b.does(SELLER, fill(potions(2, 10), 5)).await.unwrap();
    assert_eq!(b.taxes_told(), [tax(2)], "the order's owner is the Trader");
    // Vacuum guard: four sales of the listing and two to the order, four of them taxed.
    b.is_whole(ALL_GOLD - 8, 60).await;
}

/// Both see the last piece. One gets it; the other keeps the gold and hears that it is sold.
#[tokio::test(start_paused = true)]
async fn two_buyers_race_for_the_last_piece() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 1_000).await;
    let first = b.ask(BUYER, buy(listing, 1, 1_000));
    let second = b.ask(OTHER, buy(listing, 1, 1_000));
    b.run().await;
    let ends = [first.await.unwrap(), second.await.unwrap()];
    assert_eq!(
        ends,
        [Ok(MarketAnswer::Done), Err(SocialRefusal::NoListing)]
    );
    assert_eq!(b.stored(OTHER).await.0, START_GOLD);
    assert_eq!(b.in_box(BUYER).await, [(ClaimReason::Bought, (7, 1))]);
    assert!(b.in_box(OTHER).await.is_empty());
    b.is_whole(ALL_GOLD - 30, 1).await;
}

/// The seller takes the goods back in the moment they are bought, both ways round.
#[tokio::test(start_paused = true)]
async fn buyer_and_cancel_race() {
    for buyer_first in [true, false] {
        let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
        let listing = b.sells(sword(7), 1, 1_000).await;
        let cancel = MarketCommand::Cancel { listing };
        let (bought, back) = if buyer_first {
            let bought = b.ask(BUYER, buy(listing, 1, 1_000));
            tokio::time::sleep(SETTLED).await;
            (bought, b.ask(SELLER, cancel))
        } else {
            let back = b.ask(SELLER, cancel);
            tokio::time::sleep(SETTLED).await;
            (b.ask(BUYER, buy(listing, 1, 1_000)), back)
        };
        b.run().await;
        let (bought, back) = (bought.await.unwrap(), back.await.unwrap());
        assert_eq!(bought.is_ok(), buyer_first);
        assert_eq!(back.is_ok(), !buyer_first);
        let tax = if buyer_first { 30 } else { 0 };
        b.is_whole(ALL_GOLD - tax, 1).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_purchase_that_does_not_fit_is_refused() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack], &[], &[]], [true; 3]).await;
    let listing = b.sells(stack, 40, 200).await;
    for (by, command, reason) in [
        // The own order.
        (SELLER, buy(listing, 1, 200), SocialRefusal::OwnListing),
        // Another price than the one that was seen.
        (BUYER, buy(listing, 1, 199), SocialRefusal::PriceChanged),
        (BUYER, buy(listing, 41, 200), SocialRefusal::TooFewLeft),
        (
            BUYER,
            buy(listing, u32::MAX, 200),
            SocialRefusal::TooFewLeft,
        ),
        (BUYER, buy(listing, 0, 200), SocialRefusal::Invalid),
        // 5,200 of 5,000 gold.
        (BUYER, buy(listing, 26, 200), SocialRefusal::NotEnoughGold),
        (BUYER, buy(ListingId(1), 1, 200), SocialRefusal::NoListing),
        (
            BUYER,
            MarketCommand::Cancel { listing },
            SocialRefusal::NoListing,
        ),
    ] {
        assert_eq!(
            b.does(by, command.clone()).await,
            Err(reason),
            "{command:?}"
        );
    }
    b.is_whole(ALL_GOLD, 40).await;
    assert_eq!(b.own(SELLER).await.listings[&listing].amount_left, 40);
    // Refused is free again.
    b.does(BUYER, buy(listing, 25, 200)).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_order_has_its_price_and_its_place() {
    let stack = potions(1, 40);
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..sword(8)
    };
    let mut b = Bazaar::new([&[stack, bound, sword(9)], &[], &[]], [true; 3]).await;
    for (command, reason) in [
        (sell(stack, 1, 0), SocialRefusal::PriceLimit),
        (sell(stack, 1, -5), SocialRefusal::PriceLimit),
        (sell(stack, 1, 2_100_000_001), SocialRefusal::PriceLimit),
        (sell(stack, 40, 52_500_001), SocialRefusal::PriceLimit),
        (sell(stack, 2, i64::MAX), SocialRefusal::PriceLimit),
        (sell(stack, 0, 5), SocialRefusal::Invalid),
        (sell(stack, 41, 5), SocialRefusal::NotEnoughItems),
        (sell(bound, 1, 5), SocialRefusal::Untradeable),
        // Another stack than the one the bag holds.
        (sell(potions(1, 41), 1, 5), SocialRefusal::Busy),
        (order(ItemId(5), 1, 5), SocialRefusal::Invalid),
    ] {
        assert_eq!(
            b.does(SELLER, command.clone()).await,
            Err(reason),
            "{command:?}"
        );
    }
    assert!(b.own(SELLER).await.is_empty());
    b.sells(stack, 10, 100).await;
    let rest = potions(1, 30);
    // C10, then C9 over all open orders together, then the number of orders.
    for (command, reason) in [
        (sell(rest, 1, 101), SocialRefusal::OtherPrice),
        (sell(sword(9), 1, 2_099_999_001), SocialRefusal::PriceLimit),
    ] {
        assert_eq!(b.does(SELLER, command).await, Err(reason));
    }
    b.sells(sword(9), 1, 2_099_999_000).await;
    let cheap = b.does(SELLER, sell(rest, 1, 100)).await;
    assert_eq!(cheap, Err(SocialRefusal::PriceLimit));
    // Buy orders are counted by themselves.
    for item in [POTION, SWORD] {
        b.does(SELLER, order(item, 1, 7)).await.unwrap();
    }
    b.does(SELLER, order(SWORD, 1, 7)).await.unwrap();
    let fourth = b.does(SELLER, order(SWORD, 1, 7)).await;
    assert_eq!(fourth, Err(SocialRefusal::TooManyOrders));
    b.is_whole(ALL_GOLD, 42).await;
}

/// How a commit ends (as in `whole`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Commits,
    Refuses,
    LosesTheAnswer,
    LosesTheRecord,
}

const ENDS: [End; 4] = [
    End::Commits,
    End::Refuses,
    End::LosesTheAnswer,
    End::LosesTheRecord,
];

impl Bazaar {
    fn end_with(&self, end: End) {
        match end {
            End::Commits => {}
            End::Refuses => self.characters.inject_txn_fault(TxnFault::Refuse),
            End::LosesTheAnswer => self.characters.inject_txn_fault(TxnFault::LoseAnswer),
            End::LosesTheRecord => self.commits.loses.store(true, Ordering::SeqCst),
        }
    }
}

fn is_unknown(end: End) -> bool {
    matches!(end, End::LosesTheAnswer | End::LosesTheRecord)
}

/// `unknown_purchase_outcome_freezes_the_listing_until_reread` and the known ends: the listing is neither
/// sold again nor given back before the database was read, and then it is what the database says.
#[tokio::test(start_paused = true)]
async fn a_purchase_moves_everything_once_however_it_ends() {
    for end in ENDS {
        let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
        let listing = b.sells(sword(7), 1, 1_000).await;
        b.reads.forget_permits(Semaphore::MAX_PERMITS);
        b.end_with(end);
        let answer = b.does(BUYER, buy(listing, 1, 1_000)).await;
        let bought = matches!(end, End::Commits | End::LosesTheAnswer);
        if end == End::Commits {
            assert_eq!(answer, Ok(MarketAnswer::Done));
        } else {
            assert!(answer.is_err(), "{end:?}");
            // Nobody knows yet, or memory was wrong: nothing moves until the rows were read.
            for (by, command) in [
                (OTHER, buy(listing, 1, 1_000)),
                (SELLER, MarketCommand::Cancel { listing }),
            ] {
                let early = b.does(by, command).await;
                assert_eq!(early, Err(SocialRefusal::BeingChecked), "{end:?}");
            }
        }
        b.reads.add_permits(8);
        b.run().await;
        let tax = if bought { 30 } else { 0 };
        b.is_whole(ALL_GOLD - tax, 1).await;
        let gold = START_GOLD - if bought { 1_000 } else { 0 };
        assert_eq!(b.stored(BUYER).await.0, gold, "{end:?}");
        // K145: who may have paid or not loads the truth.
        let plays = b.stages[BUYER].instance.player_count();
        assert_eq!(plays, usize::from(!is_unknown(end)), "{end:?}");
        let again = b.does(OTHER, buy(listing, 1, 1_000)).await;
        assert_eq!(again.is_ok(), !bought, "{end:?}: free again, or sold");
    }
}

/// `unknown_list_outcome_never_leaves_the_item_in_bag_and_escrow`,
/// `final_save_after_unknown_outcome_does_not_restore_the_item`.
#[tokio::test(start_paused = true)]
async fn a_listing_is_in_one_place_however_it_ends() {
    for end in ENDS {
        let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
        b.end_with(end);
        let answer = b.does(SELLER, sell(sword(7), 1, 50)).await;
        assert_eq!(answer.is_ok(), end == End::Commits, "{end:?}");
        // The final save of a player that was sent away has run too.
        b.run().await;
        let listed = matches!(end, End::Commits | End::LosesTheAnswer);
        let in_bag = b.stored(SELLER).await.1;
        let on_sale = b.own(SELLER).await.listings.len();
        assert_eq!(
            (in_bag.len(), on_sale),
            if listed { (0, 1) } else { (1, 0) },
            "{end:?}"
        );
        b.is_whole(ALL_GOLD, 1).await;
    }
}

/// `unknown_collect_outcome_pays_once`: gold and goods.
#[tokio::test(start_paused = true)]
async fn an_entry_is_taken_once_however_it_ends() {
    for end in ENDS {
        for takes_gold in [true, false] {
            let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
            let listing = b.sells(sword(7), 1, 1_000).await;
            b.does(BUYER, buy(listing, 1, 1_000)).await.unwrap();
            let who = if takes_gold { SELLER } else { BUYER };
            let claim = b.first_entry(who).await;
            b.end_with(end);
            let answer = b.does(who, MarketCommand::Collect { claim }).await;
            assert_eq!(answer.is_ok(), end == End::Commits, "{end:?}");
            b.run().await;
            let taken = matches!(end, End::Commits | End::LosesTheAnswer);
            assert_eq!(b.own(who).await.claims.is_empty(), taken, "{end:?}");
            let (gold, items) = b.stored(who).await;
            if takes_gold {
                assert_eq!(gold, START_GOLD + if taken { 970 } else { 0 }, "{end:?}");
            } else {
                assert_eq!(items.len(), usize::from(taken), "{end:?}");
            }
            b.is_whole(ALL_GOLD - 30, 1).await;
        }
    }
}

/// `crash_before_commit_leaves_both_sides_unchanged`, `crash_after_commit_shows_the_purchase_after_restart`:
/// a new owner knows what the old one knew after every step, and nothing of a step that was not written.
#[tokio::test(start_paused = true)]
async fn a_new_owner_knows_what_the_database_holds() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack], &[], &[]], [true; 3]).await;
    let listing = b.sells(stack, 40, 10).await;
    b.does(OTHER, order_of("other", POTION, 5, 3))
        .await
        .unwrap();
    b.does(BUYER, buy(listing, 4, 10)).await.unwrap();
    let before = [b.own(SELLER).await, b.own(BUYER).await, b.own(OTHER).await];
    assert!(before.iter().all(|shelf| !shelf.is_empty()), "vacuum guard");
    // Asked for and not written when the process dies.
    let lost = b.ask(OTHER, buy(listing, 1, 10));
    tokio::time::sleep(SETTLED).await;
    b.restart_owner().await;
    assert!(!lost.await.unwrap().is_ok(), "its payment found nobody");
    // The times of the last deal are held in memory only (Shelf::last_sold_at / last_filled_at, sweep A P11-029,
    // docs/phase-3/guessed-values.md): a shelf read again from the database has none until the next deal.
    assert!(
        before[SELLER].last_sold_at.is_some(),
        "vacuum guard: the sale set the seller's time"
    );
    for (who, known) in before.iter().enumerate() {
        let stored = Shelf {
            last_sold_at: None,
            last_filled_at: None,
            ..Shelf::clone(known)
        };
        assert_eq!(*b.own(who).await, stored, "{who}");
    }
    b.is_whole(ALL_GOLD - 2, 40).await;
    b.does(BUYER, buy(listing, 36, 10)).await.unwrap();
    b.is_whole(ALL_GOLD - 2 - 11, 40).await;
}

/// The seller does not play: the gold waits in its box.
#[tokio::test(start_paused = true)]
async fn seller_offline_gets_the_gold_in_the_box() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 1_000).await;
    b.stages.remove(SELLER);
    b.does(BUYER, buy(listing, 1, 1_000)).await.unwrap();
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (970, 30))]);
    assert_eq!(b.stored(SELLER).await.0, START_GOLD);
    // It cannot be taken by who does not play, and stays.
    let claim = b.first_entry(SELLER).await;
    let away = b.does(SELLER, MarketCommand::Collect { claim }).await;
    assert_eq!(away, Err(SocialRefusal::NotPlaying));
    // Nor by anybody else.
    let theirs = b.does(BUYER, MarketCommand::Collect { claim }).await;
    assert_eq!(theirs, Err(SocialRefusal::NoClaim));
    b.is_whole(ALL_GOLD - 30, 1).await;
}

/// `full_bag_keeps_the_claim`, `gold_cap_keeps_the_claim`, `a_claim_above_the_gold_cap_stays_whole`: what
/// does not fit stays whole, and the other entries can be taken.
#[tokio::test(start_paused = true)]
async fn an_entry_that_does_not_fit_stays_whole() {
    let full: Vec<ItemInstance> = (100..132).map(sword).collect();
    let mut b = Bazaar::new([&[sword(7), sword(8)], &full, &[]], [true; 3]).await;
    let first = b.sells(sword(7), 1, 1_000).await;
    b.does(BUYER, buy(first, 1, 1_000)).await.unwrap();
    let claim = b.first_entry(BUYER).await;
    let no_room = b.does(BUYER, MarketCommand::Collect { claim }).await;
    assert_eq!(no_room, Err(SocialRefusal::NoRoom));
    assert_eq!(b.in_box(BUYER).await, [(ClaimReason::Bought, (7, 1))]);

    // The seller carries nearly the cap: 970 more do not fit, 9 do.
    let rich = CAP.0 - 100;
    let stage = &mut b.stages[SELLER];
    stage.instance.player_mut(stage.hero).unwrap().gold = Gold(rich);
    let mut gift = side(b.who[SELLER]);
    gift.gold = Some(ro_db::GoldChange {
        delta: std::num::NonZeroI64::new(rich - START_GOLD).unwrap(),
        cap: CAP.0,
    });
    b.characters.apply_txn(&gift).await.unwrap();
    let second = b.sells(sword(8), 1, 10).await;
    b.does(OTHER, buy(second, 1, 10)).await.unwrap();
    let claims: Vec<ClaimId> = b.own(SELLER).await.claims.keys().copied().collect();
    let capped = MarketCommand::Collect { claim: claims[0] };
    assert_eq!(b.does(SELLER, capped).await, Err(SocialRefusal::GoldCap));
    let small = MarketCommand::Collect { claim: claims[1] };
    assert_eq!(b.does(SELLER, small).await, Ok(MarketAnswer::Done));
    assert_eq!(b.stages[SELLER].state().0, rich + 9);
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (970, 30))]);
}

/// `a_sale_of_one_gold_leaves_no_empty_claim`.
#[tokio::test(start_paused = true)]
async fn a_sale_of_one_gold_leaves_no_empty_entry() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 1).await;
    b.does(BUYER, buy(listing, 1, 1)).await.unwrap();
    assert!(b.own(SELLER).await.is_empty());
    b.is_whole(ALL_GOLD - 1, 1).await;
    // P9-430: the gold the tax took is logged at the sale, as a collected entry logs it: the price and the
    // tax apart, together nothing for the seller.
    let log = b.characters.economy_log(b.who[SELLER]);
    let gold: Vec<_> = log
        .iter()
        .filter_map(|r| Some((r.reason, r.gold_delta?)))
        .collect();
    assert_eq!(gold, [(4, 1), (1022, -1)]);
}

/// Many small deliveries fill one entry, and the order gives back what is left of its deposit.
#[tokio::test(start_paused = true)]
async fn an_order_is_filled_and_ends() {
    let stack = potions(1, 40);
    let mut b = Bazaar::new([&[stack], &[], &[]], [true; 3]).await;
    let placed = b.does(BUYER, order(POTION, 30, 100)).await;
    let Ok(MarketAnswer::Listed(listing)) = placed else {
        panic!("not ordered: {placed:?}");
    };
    assert_eq!(b.stored(BUYER).await.0, START_GOLD - 3_000);
    let fill = |item, count| MarketCommand::Fill {
        listing,
        item,
        count,
        unit_price: 100,
    };
    for held in [40, 39, 38] {
        b.does(SELLER, fill(potions(1, held), 1)).await.unwrap();
    }
    let bought = b.in_box(BUYER).await;
    assert_eq!(bought.len(), 1, "one entry: {bought:?}");
    assert_eq!(bought[0].1.1, 3);
    let row = b.own(BUYER).await.listings[&listing].clone();
    assert_eq!((row.amount_left, row.escrow_gold), (27, 2_700));
    let too_many = b.does(SELLER, fill(potions(1, 37), 28)).await;
    assert_eq!(too_many, Err(SocialRefusal::TooFewLeft));
    let own = b.does(BUYER, fill(potions(1, 37), 1)).await;
    assert_eq!(own, Err(SocialRefusal::OwnListing));
    // K357 (6), P9-428: the gold of the three fills of one order collects in one entry.
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (291, 9))]);
    b.does(BUYER, MarketCommand::Cancel { listing })
        .await
        .unwrap();
    assert_eq!(
        b.in_box(BUYER).await[1],
        (ClaimReason::Cancelled, (2_700, 0))
    );
    b.is_whole(ALL_GOLD - 9, 40).await;
}

/// `a_buy_order_of_unstackable_items_books_a_slot_each`,
/// `a_purchase_into_a_full_box_is_refused_before_the_gold_moves`.
#[tokio::test(start_paused = true)]
async fn the_box_is_booked_before_it_is_needed() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 1).await;
    b.does(BUYER, order(SWORD, 200, 1)).await.unwrap();
    let above = b.does(BUYER, order(SWORD, 57, 1)).await;
    assert_eq!(above, Err(SocialRefusal::BoxFull));
    b.does(BUYER, order(SWORD, 56, 1)).await.unwrap();
    // 256 of 256 are booked: not even a stack of potions, nor a purchase.
    let gold = b.stored(BUYER).await.0;
    for command in [order(POTION, 1, 1), buy(listing, 1, 1)] {
        assert_eq!(b.does(BUYER, command).await, Err(SocialRefusal::BoxFull));
    }
    assert_eq!(b.stored(BUYER).await.0, gold);
    // An order that ends frees its slots.
    let first = *b.own(BUYER).await.listings.keys().next().unwrap();
    b.does(BUYER, MarketCommand::Cancel { listing: first })
        .await
        .unwrap();
    b.does(BUYER, buy(listing, 1, 1)).await.unwrap();
}

/// P9-431: the first part delivered to a stackable order takes the slot the order booked for it, also when the
/// rest of the box is booked.
#[tokio::test(start_paused = true)]
async fn a_first_part_uses_the_slot_its_order_booked() {
    let mut b = Bazaar::new([&[potions(1, 40)], &[], &[]], [true; 3]).await;
    let Ok(MarketAnswer::Listed(listing)) = b.does(BUYER, order(POTION, 30, 1)).await else {
        panic!("not ordered");
    };
    // 1 + 255 of 256 booked.
    b.does(BUYER, order(SWORD, 255, 1)).await.unwrap();
    let fill = MarketCommand::Fill {
        listing,
        item: potions(1, 40),
        count: 1,
        unit_price: 1,
    };
    b.does(SELLER, fill).await.unwrap();
    let bought = b.in_box(BUYER).await;
    assert_eq!(bought.len(), 1, "{bought:?}");
    assert_eq!(bought[0].1.1, 1);
}

/// `a_buy_order_of_a_full_box_still_takes_its_goods`: the slot an order booked is there for its goods.
#[tokio::test(start_paused = true)]
async fn an_order_fills_the_slots_it_booked() {
    let mut b = Bazaar::new([&[sword(7), sword(8)], &[], &[]], [true; 3]).await;
    let Ok(MarketAnswer::Listed(listing)) = b.does(BUYER, order(SWORD, 256, 1)).await else {
        panic!("not ordered");
    };
    for serial in [7, 8] {
        let fill = MarketCommand::Fill {
            listing,
            item: sword(serial),
            count: 1,
            unit_price: 1,
        };
        b.does(SELLER, fill).await.unwrap();
    }
    let own = b.own(BUYER).await;
    assert_eq!(
        (own.claims.len(), own.listings[&listing].amount_left),
        (2, 254)
    );
}

/// A use or wear that only memory knows goes with the item (the database learns it with the listing).
#[tokio::test(start_paused = true)]
async fn a_used_item_does_not_come_back_as_new() {
    let stored = ItemInstance {
        duration: 30,
        ..sword(7)
    };
    let mut b = Bazaar::new([&[stored], &[], &[]], [true; 3]).await;
    let used = ItemInstance {
        duration: 2,
        ..stored
    };
    let stage = &mut b.stages[SELLER];
    let player = stage.instance.player_mut(stage.hero).unwrap();
    player.inventory = Inventory::new();
    player.inventory.place(slot(0), used, false).unwrap();
    let listing = b.sells(used, 1, 50).await;
    b.does(SELLER, MarketCommand::Cancel { listing })
        .await
        .unwrap();
    let claim = b.first_entry(SELLER).await;
    b.does(SELLER, MarketCommand::Collect { claim })
        .await
        .unwrap();
    let held = b.characters.held_items(b.who[SELLER]);
    assert_eq!((held[0].serial, held[0].duration), (7, 2));
}

/// The clock ends what is over, also what ended while the server was down; nobody ends anything early.
#[tokio::test(start_paused = true)]
async fn an_ended_listing_goes_back_once() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 50).await;
    b.does(BUYER, order(POTION, 5, 3)).await.unwrap();
    let ending = ro_game::social::market::Ending {
        owner: b.who[SELLER],
        what: ro_game::social::market::Ended::Goods(ro_db::market::Goods::Listing(listing)),
    };
    let early = b.does(OTHER, MarketCommand::End(ending)).await;
    assert_eq!(early, Err(SocialRefusal::Invalid));
    b.clock.advance(Duration::from_secs(24 * 3_600));
    // Over, though nobody has swept it yet.
    let late = b.does(BUYER, buy(listing, 1, 50)).await;
    assert_eq!(late, Err(SocialRefusal::NoListing));

    b.restart_owner().await;
    let sweep = spawn_sweep(b.handle.clone(), Duration::from_millis(1));
    b.run().await;
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Expired, (7, 1))]);
    assert_eq!(b.in_box(BUYER).await, [(ClaimReason::Expired, (15, 0))]);
    assert_eq!(b.own(SELLER).await.listings.len(), 0);
    b.run().await;
    b.is_whole(ALL_GOLD, 1).await;
    b.handle.stop().await;
    tokio::time::sleep(REPAIRED).await;
    assert!(sweep.is_finished(), "it ends with the market");
}

/// `an_item_of_an_offline_seller_expires_with_its_listing`, `an_expired_claim_is_removed_once`: goods with
/// an end of their own. The market takes none today ([`ro_game::social::market::may_not_be_sold`]); one that
/// lies there all the same ends.
#[tokio::test(start_paused = true)]
async fn timed_goods_end_in_the_market() {
    use ro_db::market::{MarketChange, NewListing, Offer};
    let mut b = Bazaar::new([&[], &[], &[]], [false, true, true]).await;
    let seller = b.who[SELLER];
    let end = at().checked_add(SignedDuration::from_secs(60)).unwrap();
    let place = |slot_number| Place {
        container: 2,
        slot_number,
    };
    let reason = ReasonCode::new(1020).unwrap();
    for (slot_number, serial) in [(0, 7), (1, 8)] {
        let timed = ItemInstance {
            expires_at: Some(end),
            ..sword(serial)
        };
        let stock = ItemTxnRecord {
            ops: vec![ItemOpRecord::Create {
                at: place(slot_number),
                item: timed.to_row().unwrap(),
            }],
            ..side(seller)
        };
        b.characters.apply_txn(&stock).await.unwrap();
        let give = ItemTxnRecord {
            ops: vec![ItemOpRecord::Delete {
                at: place(slot_number),
                serial,
                amount: 1,
            }],
            log: vec![ro_db::EconomyLogEntry::Item {
                serial,
                item_id: SWORD.0,
                amount: std::num::NonZeroI32::new(-1).unwrap(),
                reason,
            }],
            ..side(seller)
        };
        let line = NewListing {
            id: ListingId(serial),
            item_id: SWORD.0,
            unit_price: 50,
            amount: 1,
            offer: Offer::Sale {
                serial,
                slot: slot_number,
                duration: 0,
                flag: i16::from(u8::from(sword(serial).flag)),
            },
            expires_at: None,
        };
        let record = MarketRecord {
            actor: Some(give),
            change: MarketChange::List {
                stall: None,
                place: None,
                lines: vec![line],
            },
            at: at(),
        };
        b.market.commit(&record).await.unwrap();
    }
    b.restart_owner().await;
    // One is bought in time and lies in the box; the other stays on sale.
    b.does(BUYER, buy(ListingId(7), 1, 50)).await.unwrap();
    b.clock.advance(Duration::from_secs(60));
    let late = b.does(OTHER, buy(ListingId(8), 1, 50)).await;
    assert_eq!(late, Err(SocialRefusal::NoListing));
    let claim = b.first_entry(BUYER).await;
    let late = b.does(BUYER, MarketCommand::Collect { claim }).await;
    assert_eq!(late, Err(SocialRefusal::NoClaim));
    let sweep = spawn_sweep(b.handle.clone(), Duration::from_millis(1));
    b.run().await;
    sweep.abort();
    assert!(b.own(BUYER).await.is_empty());
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Sold, (48, 2))]);
    b.is_whole(ALL_GOLD - 2, 0).await;
}

/// The refund of a clan is written by the clans' owner; the market hears of it and shows it.
#[tokio::test(start_paused = true)]
async fn an_entry_another_service_made_is_read() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 50).await;
    // Something the owner does not know: another process closed the listing.
    let close = MarketRecord {
        actor: None,
        change: ro_db::market::MarketChange::Close {
            listing,
            owner: b.who[SELLER],
            reason: ClaimReason::Cancelled,
            slot: 0,
        },
        at: at(),
    };
    b.market.commit(&close).await.unwrap();
    assert_eq!(b.own(SELLER).await.listings.len(), 1);
    let who = b.who[SELLER];
    let told = b.does(OTHER, MarketCommand::Reread(who)).await;
    assert_eq!(told, Ok(MarketAnswer::Done));
    assert!(b.own(SELLER).await.listings.is_empty());
    assert_eq!(b.in_box(SELLER).await, [(ClaimReason::Cancelled, (7, 1))]);
    // Without the word it finds out at the next step.
    let second = b.first_entry(SELLER).await;
    b.does(SELLER, MarketCommand::Collect { claim: second })
        .await
        .unwrap();
    b.is_whole(ALL_GOLD, 1).await;
}

/// The instance knows the box of its player and hears every change of it.
#[tokio::test(start_paused = true)]
async fn a_player_sees_what_arrives_in_the_box() {
    let mut b = Bazaar::new([&[sword(7)], &[], &[]], [true; 3]).await;
    let listing = b.sells(sword(7), 1, 1_000).await;
    b.does(BUYER, buy(listing, 1, 1_000)).await.unwrap();
    b.run().await;
    for who in [SELLER, BUYER] {
        let seen = b.stages[who]
            .instance
            .market_of(b.who[who])
            .unwrap()
            .clone();
        assert_eq!(seen, *b.own(who).await);
        assert_eq!(seen.claims.len(), 1, "vacuum guard");
    }
}

/// K319 and official forum F 31073: a claimed item of the item recovery arrives through the Auction House box. The
/// claim's item transaction writes the entry (`RecoveryWrite::Claim`); the market hears of it (the instance's
/// `Reread` after the commit) and the player takes it out like any entry, logged as item recovery
/// (`EGiveItemType::ItemRecoveryModule` 24).
#[tokio::test(start_paused = true)]
async fn a_recovered_item_waits_in_the_box_and_is_collected() {
    use ro_db::{
        ItemTxnRecord, KeptItem, NewItemRow, RecoverableItems, RecoverableSource, RecoveryWrite,
    };
    let mut b = Bazaar::new([&[], &[], &[]], [true; 3]).await;
    let who = b.who[BUYER];
    let kept = sword(7).to_row().unwrap();
    let txn = |recovery| ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character: who,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        recovery: Some(recovery),
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
        skill_unlock: None,
        quest: None,
        occurred_at: at(),
    };
    let sale = RecoveryWrite::Keep(vec![KeptItem {
        source: RecoverableSource::Sold,
        item: kept.clone(),
        sale_price: 0,
        price: 0,
    }]);
    b.characters.apply_txn(&txn(sale)).await.unwrap();
    let month = at().checked_sub(SignedDuration::from_hours(24)).unwrap();
    let rows = b
        .characters
        .kept(who, RecoverableSource::Sold, month, 100)
        .await
        .unwrap();
    let [row] = &rows[..] else {
        panic!("one kept row: {rows:?}");
    };
    let claim = RecoveryWrite::Claim {
        id: row.id,
        kept_since: month,
        item: Box::new(NewItemRow { serial: 70, ..kept }),
    };
    b.characters.apply_txn(&txn(claim)).await.unwrap();
    assert!(
        b.in_box(BUYER).await.is_empty(),
        "not known before the word"
    );
    let told = b.does(OTHER, MarketCommand::Reread(who)).await;
    assert_eq!(told, Ok(MarketAnswer::Done));
    assert_eq!(b.in_box(BUYER).await, [(ClaimReason::Recovered, (70, 1))]);

    let entry = b.first_entry(BUYER).await;
    let took = b.does(BUYER, MarketCommand::Collect { claim: entry }).await;
    assert_eq!(took, Ok(MarketAnswer::Done));
    assert!(b.in_box(BUYER).await.is_empty());
    let bag = b.stages[BUYER].state().1;
    assert_eq!(
        bag.iter()
            .map(|(_, serial, pieces)| (*serial, *pieces))
            .collect::<Vec<_>>(),
        [(70, 1)],
        "the sword in the bag, under the serial of the box"
    );
    let log = b.characters.economy_log(who);
    let items: Vec<_> = log
        .iter()
        .filter_map(|r| Some((r.reason, r.item_serial?, r.amount?)))
        .collect();
    assert_eq!(items, [(24, 70, 1)]);
}

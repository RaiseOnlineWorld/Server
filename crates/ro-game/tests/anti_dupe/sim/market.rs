//! The market in the simulation (Phase 6 Task 15): its owner runs on a runtime of the sim's own with paused
//! time, so that every step first lets it do all it can; the payments it asks for enter the instances as
//! World delivers them; the stub writes them in the character's order, as every other exchange, into the
//! same in-memory database, with the same faults.
//!
//! **The market's part of the invariant** ([`AntiDupeSim::check_market`]): goods and gold in the market are
//! exactly those the log rows say went there and did not come back, no serial lies in the market and in a
//! bag, and once everything is settled the owner's memory is the database.

use ro_db::market::{
    ClaimContent, ClaimId, ListingId, ListingKind, MarketChange, MarketRecord, NewListing, Offer,
    StallRow,
};
use ro_db::{
    EconomyLogEntry, LogCounterpart, MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER, MarketRepo,
    MemClanRepo, MemMarketRepo, Place, ReasonCode, SocialRepoError,
};
use ro_game::item::ItemInstance;
use ro_game::persist::SocialJob;
use ro_game::social::actor::{ActorDeps, spawn};
use ro_game::social::market::{
    Ended, Ending, Market, MarketRules, NewLines, NewMerchant, NewOrders, OrderTerms, Shelf, Spot,
};
use ro_game::social::{
    Asker, MarketAnswer, MarketCommand, MarketHandle, PaymentOutcome, Route, SocialCommitted,
    SocialDelivery, SocialInput, SocialRecord, SocialRefusal, SocialRepos, Ticket,
};
use ro_protocol::enums::ServerEconomyReason;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use super::*;

/// A payment the stub took: both sides, and who else hears the end.
#[derive(Debug)]
pub(super) struct Payment {
    record: SocialRecord,
    ticket: Ticket,
}

/// What the market saw, for the vacuum guards.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarketStats {
    pub listed: usize,
    pub ordered: usize,
    pub bought_to_box: usize,
    pub bought_to_bag: usize,
    pub filled: usize,
    pub joined: usize,
    pub collected: usize,
    /// Steps the owner writes by itself: listings taken back.
    pub closed: usize,
    /// Merchants the owner opened, and merchants that ended with everything on them.
    pub hired: usize,
    /// Orders of the marketplace made with others in one payment.
    pub together: usize,
    pub dismissed: usize,
    /// Commands refused by the owner's judgement or by the instance.
    pub refused: usize,
    /// Commands whose outcome was unknown, and commands refused while their characters were read again.
    pub unknown: usize,
    pub while_frozen: usize,
    pub restarts: usize,
}

/// The way of the owner into the sim.
#[derive(Debug)]
struct Wire(mpsc::UnboundedSender<(CharacterId, Option<AdmissionId>, SocialInput)>);

impl Route for Wire {
    fn deliver(&self, to: CharacterId, admission: Option<AdmissionId>, input: SocialInput) {
        let _ = self.0.send((to, admission, input));
    }
}

type Asked = (
    MarketCommand,
    JoinHandle<Result<MarketAnswer, SocialRefusal>>,
);

/// The market of the sim.
pub struct MarketSide {
    runtime: Runtime,
    pub repo: Arc<MemMarketRepo>,
    handle: MarketHandle,
    wire: mpsc::UnboundedReceiver<(CharacterId, Option<AdmissionId>, SocialInput)>,
    asked: Vec<Asked>,
    pub stats: MarketStats,
}

const TERMS: OrderTerms = OrderTerms {
    open_limit: 6,
    lasts: jiff::SignedDuration::from_hours(24),
};

pub(super) fn paused_runtime() -> Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap()
}

fn owner(
    runtime: &Runtime,
    sim: &AntiDupeSim,
    repo: &Arc<MemMarketRepo>,
    generation: u64,
) -> (
    MarketHandle,
    mpsc::UnboundedReceiver<(CharacterId, Option<AdmissionId>, SocialInput)>,
) {
    let (tx, wire) = mpsc::unbounded_channel();
    // Far from the ranges of the channels, a new one per restart.
    let first = 5_000_000_000 + 10_000_000 * i64::try_from(generation).unwrap();
    // No clans here: only the market's records are written.
    let clans = Arc::new(MemClanRepo::new(sim.repo.clone(), repo.clone()));
    let deps = ActorDeps {
        route: Arc::new(Wire(tx)),
        commits: Arc::new(SocialRepos::new(clans, repo.clone())),
        clock: sim.clock.clone(),
        queue: NonZeroUsize::new(64).unwrap(),
    };
    let market = ready(Market::load(
        repo.clone(),
        sim.content.clone(),
        MarketRules::default(),
        Box::new(CountingSerials::starting_at(first)),
    ))
    .unwrap();
    let handle = runtime.block_on(async move { spawn(market, deps).0 });
    (handle, wire)
}

impl AntiDupeSim {
    /// [`Self::new`] with a market. The last character is a merchant: it stands in no channel, and all its
    /// goods are lines of its hired stall for `price` each. Its record is written directly, because its
    /// owner is away; the players of a run open theirs through the owner ([`Self::new_merchant`]).
    pub fn with_market(starts: &[Start], price: i64) -> Self {
        let mut sim = Self::new(1, starts);
        let merchant = starts.len() - 1;
        sim.send_away(merchant);
        let repo = Arc::new(MemMarketRepo::new(sim.repo.clone()));
        sim.open_stall(&repo, merchant, price);
        let runtime = paused_runtime();
        let (handle, wire) = owner(&runtime, &sim, &repo, 0);
        sim.market = Some(MarketSide {
            runtime,
            repo,
            handle,
            wire,
            asked: Vec::new(),
            stats: MarketStats::default(),
        });
        sim.check();
        sim
    }

    /// `who` leaves the game for good.
    fn send_away(&mut self, who: usize) {
        self.leave(who, LeaveReason::Logout, 0);
        for _ in 0..4 {
            self.step_no += 1;
            self.persist();
            for c in &mut self.channels {
                c.instance.tick(self.clock.now());
            }
            self.clock.advance(TICK);
        }
        let At::In { channel, player } = self.chars[who].at else {
            panic!("it was in a channel");
        };
        assert!(self.channels[channel].instance.player(player).is_none());
        let c = &mut self.chars[who];
        c.at = At::Parked;
        c.leaving_to = None;
        c.left_with = None;
    }

    fn open_stall(&mut self, repo: &MemMarketRepo, who: usize, price: i64) {
        let owner = self.chars[who].id;
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis()).unwrap();
        let ends = at + jiff::SignedDuration::from_hours(1_000);
        let items = self.repo.held_items(owner);
        assert!(!items.is_empty(), "vacuum guard: the merchant has goods");
        let listed = ReasonCode::new(u16::from(ServerEconomyReason::MarketListed)).unwrap();
        let lines = (0..).zip(&items).map(|(slot, item)| NewListing {
            id: ListingId(1 + i64::from(slot)),
            item_id: item.item_id,
            unit_price: price,
            amount: item.amount,
            offer: Offer::Sale {
                serial: item.serial,
                slot,
                duration: item.duration,
                flag: item.item_flag,
            },
            expires_at: Some(ends),
        });
        let actor = ItemTxnRecord {
            character: owner,
            carried: Vec::new(),
            ops: items
                .iter()
                .map(|item| ItemOpRecord::Delete {
                    at: Place {
                        container: item.container,
                        slot_number: item.slot_number,
                    },
                    serial: item.serial,
                    amount: item.amount,
                })
                .collect(),
            gold: None,
            bank_gold: None,
            seal_password: None,
            awake: None,
            animal: None,
            helper: None,
            service: None,
            log: items
                .iter()
                .map(|item| EconomyLogEntry::Item {
                    serial: item.serial,
                    item_id: item.item_id,
                    amount: (-item.amount).try_into().unwrap(),
                    reason: listed,
                })
                .collect(),
            counterpart: Some(LogCounterpart {
                kind: u8::from(EconomyCounterpartKind::Market),
                id: None,
            }),
            occurred_at: at,
            shop_order: None,
            reward: None,
            sign_in: None,
            bingo: None,
            skill_unlock: None,
            quest: None,
            recovery: None,
            broken_pool: None,
        };
        let stall = StallRow {
            owner,
            zone_id: common::DORION,
            channel: 1,
            position: glam::IVec3::ZERO,
            yaw: 0.0,
            title: "everything".to_owned(),
            name: String::new(),
            race: 0,
            opened_at: at,
            closes_at: ends,
        };
        let record = MarketRecord {
            actor: Some(actor),
            change: MarketChange::List {
                lines: lines.collect(),
                stall: Some(stall),
                place: None,
            },
            at,
        };
        ready(repo.commit(&record)).unwrap();
    }

    /// `who` asks the market for `command`, as its instance does.
    pub fn ask_market(&mut self, who: usize, command: MarketCommand) {
        let by = self.chars[who].id;
        let side = self.market.as_mut().unwrap();
        let handle = side.handle.clone();
        let asked = command.clone();
        let task = side
            .runtime
            .spawn(async move { handle.ask(by, asked).await });
        side.asked.push((command, task));
        self.run_market();
    }

    /// The owner does everything it can, and what it sends reaches the channels.
    pub(super) fn run_market(&mut self) {
        let Some(side) = &mut self.market else {
            return;
        };
        // Paused time passes only once every task waits: longer than the clock that repairs.
        side.runtime
            .block_on(async { tokio::time::sleep(Duration::from_millis(1_100)).await });
        while let Ok((to, admission, input)) = side.wire.try_recv() {
            let place = self.chars.iter().find(|c| c.id == to).and_then(|c| {
                let At::In { channel, player } = c.at else {
                    return None;
                };
                let is_here = self.channels[channel].instance.player(player).is_some();
                (is_here && admission.is_none_or(|a| a == c.admission))
                    .then_some((channel, c.admission))
            });
            let Some((channel, admission)) = place else {
                input.absent();
                continue;
            };
            let to = Asker {
                character: to,
                admission,
            };
            let delivery = InstanceInput::Social(Box::new(SocialDelivery { to, input }));
            self.channels[channel].inbound.try_send(delivery).unwrap();
        }
        let (ended, waiting) = std::mem::take(&mut side.asked)
            .into_iter()
            .partition::<Vec<Asked>, _>(|(_, task)| task.is_finished());
        side.asked = waiting;
        for (command, task) in ended {
            let answer = side.runtime.block_on(task).unwrap();
            let stats = &mut side.stats;
            match (command, answer) {
                (_, Err(SocialRefusal::OutcomeUnknown)) => stats.unknown += 1,
                (_, Err(SocialRefusal::BeingChecked)) => stats.while_frozen += 1,
                (_, Err(_)) => stats.refused += 1,
                (MarketCommand::Cancel { .. }, Ok(_)) => stats.closed += 1,
                (MarketCommand::Dismiss | MarketCommand::End(_), Ok(_)) => stats.dismissed += 1,
                (_, Ok(_)) => {}
            }
        }
    }

    /// The command that hires a merchant of `who` for `goods`, as its instance makes it.
    pub fn new_merchant(&self, who: usize, goods: Vec<(ItemInstance, u32, i64)>) -> MarketCommand {
        MarketCommand::Open(Box::new(NewMerchant {
            goods,
            spot: self.spot(who),
            lasts: TERMS.lasts,
        }))
    }

    /// The command that makes orders of `who` in the marketplace, as its instance makes it.
    pub fn new_orders(&self, who: usize, lines: NewLines) -> MarketCommand {
        MarketCommand::Offer(Box::new(NewOrders {
            lines,
            spot: self.spot(who),
            terms: TERMS,
        }))
    }

    fn spot(&self, who: usize) -> Spot {
        let row = ready(self.repo.load(self.chars[who].id)).unwrap().unwrap();
        Spot {
            zone: ro_util::ZoneId(common::DORION),
            channel: 1,
            position: glam::IVec3::ZERO,
            yaw: 0.0,
            name: row.name,
            race: row.race,
        }
    }

    /// The word of the sweep that the merchant of `who` is over.
    pub fn end_of_merchant(&self, who: usize) -> MarketCommand {
        MarketCommand::End(Ending {
            owner: self.chars[who].id,
            what: Ended::Merchant,
        })
    }

    /// What the owner knows of `who`.
    pub fn shelf(&mut self, who: usize) -> Arc<Shelf> {
        let by = self.chars[who].id;
        let side = self.market.as_mut().unwrap();
        let handle = side.handle.clone();
        match side
            .runtime
            .block_on(async move { handle.ask(by, MarketCommand::Own).await })
        {
            Ok(MarketAnswer::Own(shelf)) => shelf,
            other => panic!("no shelf: {other:?}"),
        }
    }

    /// The open listings of `kind` that are not of `who`, by number.
    pub fn listings(&mut self, who: usize, kind: ListingKind) -> Vec<ro_db::market::ListingRow> {
        let mut rows = Vec::new();
        for other in (0..self.chars.len()).filter(|other| *other != who) {
            let shelf = self.shelf(other);
            rows.extend(shelf.listings.values().filter(|l| l.kind == kind).cloned());
        }
        rows.sort_by_key(|row| row.id);
        rows
    }

    /// Takes a payment job.
    pub(super) fn take_social(&mut self, job: SocialJob) {
        let SocialJob {
            character,
            record,
            done,
            mut ticket,
        } = job;
        // The character's side of a step of the market or of a clan (`sim/clan.rs`).
        let side = match &record {
            SocialRecord::Market(market) => market.actor.as_ref(),
            SocialRecord::Clan(clan) => clan.character_side.as_ref(),
        };
        let actor = side.cloned().expect("a payment has the character's side");
        assert_eq!(actor.character, character);
        let presence = self
            .chars
            .iter()
            .find(|ch| ch.id == character)
            .map_or(0, |ch| ch.presence);
        // From here on the database may hold it, as the writer's queue says.
        ticket.sent();
        let items = self.stub.delta_of(&actor);
        let carried = self.stub.decrements_of(&actor.carried);
        let order = self.stub.order();
        let fault = self.stub.faults.pop_front().flatten();
        let seq = self.stub.jobs.len();
        self.stub.stats.jobs += 1;
        self.stub.jobs.push(Job {
            character,
            claim: None,
            presence,
            exchange: true,
            items,
            carried,
            gold: actor.gold.map_or(0, |g| g.delta.get()),
            bank_gold: 0,
            record: actor,
            done: Some(done),
            fault,
            commit_at: None,
            finished: false,
            committed: false,
            result: None,
            reply: Reply::Waiting,
            seq,
            order,
            partner: None,
            trade: None,
            social: Some(Payment { record, ticket }),
        });
    }

    /// Commits the payment of job `index`, whose fault is injected already, and tells both who wait.
    pub(super) fn commit_social(&mut self, index: usize, step: u64) {
        let Some(Payment { record, ticket }) = self.stub.jobs[index].social.take() else {
            return;
        };
        let market = match record {
            SocialRecord::Market(market) => market,
            SocialRecord::Clan(clan) => {
                self.commit_clan(index, step, &clan, ticket);
                return;
            }
        };
        let character = self.stub.jobs[index].character;
        let before = self.db_state(character);
        let rows = self.repo.economy_log(character).len();
        let repo = Arc::clone(&self.market.as_ref().unwrap().repo);
        let answer = ready(repo.commit(&market));
        if self.account(index, &before, rows, answer.is_ok()) {
            self.note_step(&market);
        }
        // The owner hears the writer at once, the instance when the fault lets it.
        match &answer {
            Ok(made) => ticket.end(PaymentOutcome::Committed(SocialCommitted::Market(
                made.clone(),
            ))),
            Err(SocialRepoError::OutcomeUnknown(_)) => {
                if index.is_multiple_of(2) {
                    ticket.end(PaymentOutcome::Unknown);
                } else {
                    // The writer died: the ticket says the same by itself.
                    drop(ticket);
                }
            }
            Err(error) => ticket.refuse(SocialRefusal::from(error)),
        }
        self.answer(index, item_answer(answer), step);
    }

    fn note_step(&mut self, record: &MarketRecord) {
        use ro_db::market::{BoxEntry, Destination};
        let stats = &mut self.market.as_mut().unwrap().stats;
        match &record.change {
            MarketChange::List { stall: Some(_), .. } => stats.hired += 1,
            MarketChange::List { lines, .. } => {
                stats.together += usize::from(lines.len() > 1);
                match lines[0].offer {
                    Offer::Sale { .. } => stats.listed += 1,
                    Offer::BuyOrder => stats.ordered += 1,
                }
            }
            MarketChange::Buy { to, .. } => match to {
                Destination::Bag => stats.bought_to_bag += 1,
                Destination::Box { .. } => stats.bought_to_box += 1,
            },
            MarketChange::Fill { to, .. } => {
                stats.filled += 1;
                stats.joined += usize::from(matches!(to, BoxEntry::Join { .. }));
            }
            MarketChange::Collect { .. } => stats.collected += 1,
            other => panic!("no payment: {other:?}"),
        }
    }

    /// The process died: the owner starts again from what the database holds.
    pub(super) fn restart_market(&mut self) {
        let Some(mut side) = self.market.take() else {
            return;
        };
        // The old tasks end with their runtime: a dead process writes nothing any more.
        side.runtime = paused_runtime();
        let (handle, wire) = owner(&side.runtime, self, &side.repo, self.restarts);
        side.handle = handle;
        side.wire = wire;
        side.asked.clear();
        side.stats.restarts += 1;
        self.market = Some(side);
    }

    /// Whether a command has no answer yet.
    pub(super) fn market_is_busy(&self) -> bool {
        self.market.as_ref().is_some_and(|m| !m.asked.is_empty())
    }

    /// The market's part of the invariant (module documentation); the serials that lie in it.
    pub(super) fn check_market(&self) -> Vec<i64> {
        let Some(side) = &self.market else {
            return Vec::new();
        };
        let rows = ready(side.repo.load_all()).unwrap();
        assert!(rows.strays.is_empty(), "goods nobody names: {rows:?}");
        let mut goods = Vec::new();
        let mut gold = 0;
        let mut places = BTreeSet::new();
        for listing in &rows.listings {
            gold += listing.escrow_gold;
            match &listing.item {
                Some(item) => {
                    assert_eq!(item.container, MARKET_ESCROW_CONTAINER.0);
                    assert_eq!(item.amount, listing.amount_left, "{listing:?}");
                    assert!(places.insert((listing.owner, item.container, item.slot_number)));
                    goods.push(item.clone());
                }
                None => assert_eq!(
                    listing.escrow_gold,
                    listing.unit_price * i64::from(listing.amount_left),
                    "{listing:?}"
                ),
            }
        }
        for claim in &rows.claims {
            match &claim.content {
                ClaimContent::Item(item) => {
                    assert_eq!(item.container, MARKET_CLAIM_CONTAINER.0);
                    assert!(places.insert((claim.owner, item.container, item.slot_number)));
                    let limit = self
                        .content
                        .items
                        .get(ItemId(item.item_id))
                        .and_then(ro_content::ItemDef::stack_limit)
                        .unwrap_or(1);
                    assert!(item.amount > 0 && u32::try_from(item.amount).unwrap() <= limit);
                    goods.push(ro_db::CharacterItem::clone(item));
                }
                ClaimContent::Gold { gold: waits, tax } => {
                    assert!(*waits > 0, "an empty entry: {claim:?}");
                    // The tax is written when the money is taken out.
                    gold += waits + tax;
                }
            }
        }
        // What went there and did not come back, by the rows of the log.
        let market = i16::from(u8::from(EconomyCounterpartKind::Market));
        let tax = i16::try_from(u16::from(ServerEconomyReason::MarketTax)).unwrap();
        let log = self.repo.all_economy_log();
        let with_market = || log.iter().filter(|r| r.counterpart_kind == Some(market));
        let there = totals_of(
            with_market().filter_map(|r| Some((ItemId(r.item_id?), -i64::from(r.amount?)))),
        );
        assert_eq!(
            totals_of(
                goods
                    .iter()
                    .map(|i| (ItemId(i.item_id), i64::from(i.amount)))
            ),
            there,
            "the goods in the market are not those that went there"
        );
        let paid: i64 = with_market()
            .filter(|r| r.reason != tax)
            .filter_map(|r| r.gold_delta)
            .sum();
        assert_eq!(gold, -paid, "the gold in the market is not what went there");
        goods.iter().map(|item| item.serial).collect()
    }

    /// Everything is settled: what the owner knows of everybody is what the database holds.
    pub(super) fn check_market_quiet(&mut self) {
        if self.market.is_none() {
            return;
        }
        for who in 0..self.chars.len() {
            let known = self.shelf(who);
            let repo = Arc::clone(&self.market.as_ref().unwrap().repo);
            let rows = ready(repo.holdings(self.chars[who].id)).unwrap();
            assert_eq!(
                known.stall.as_ref(),
                rows.stalls.first(),
                "the merchant of {who}"
            );
            assert_eq!(
                known.listings.values().cloned().collect::<Vec<_>>(),
                rows.listings,
                "the listings of {who}"
            );
            assert_eq!(
                known.claims.values().cloned().collect::<Vec<_>>(),
                rows.claims,
                "the box of {who}"
            );
        }
    }
}

/// The writer's answer to the character's side of a social record, of the record's answer.
pub(super) fn item_answer<T>(answer: Result<T, SocialRepoError>) -> Result<(), ItemRepoError> {
    answer.map(|_| ()).map_err(|error| match error {
        SocialRepoError::Conflict(what) => ItemRepoError::Conflict(what),
        SocialRepoError::NameTaken => ItemRepoError::NameTaken,
        SocialRepoError::SerialTaken(serial) => ItemRepoError::SerialTaken(serial),
        SocialRepoError::OutcomeUnknown(error) => ItemRepoError::OutcomeUnknown(error),
        SocialRepoError::Db(error) => ItemRepoError::Db(error),
    })
}

/// `CharacterItem::container` of a bag tab's slot.
const BAG_CONTAINER: i16 = 4;

/// Pieces per item and gold in every store that holds them, as the database holds them (Phase 8 Task 31,
/// pulled forward into Task 11; G-P8-73): the characters' inventories and equipment, their bags, the
/// accounts' banks, the market's listings and boxes, the clan's Clan Bank, Warehouse, gold and coins (in a
/// run with clans), and the items and gold that wait in `game.pending_reward`. Party and duel stakes hold
/// nothing: a stake that is not empty is refused until the client's stake fields are read (K304 (3), P9-199;
/// `ro_game::duel`), and the party has no stake of its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stores {
    pub carried: BTreeMap<ItemId, i64>,
    pub bags: BTreeMap<ItemId, i64>,
    pub bank: BTreeMap<ItemId, i64>,
    pub market: BTreeMap<ItemId, i64>,
    /// The Clan Bank's stacks and the Warehouse's materials.
    pub clan: BTreeMap<ItemId, i64>,
    /// The lines of items that wait for their characters.
    pub pending: BTreeMap<ItemId, i64>,
    pub gold: i64,
    pub bank_gold: i64,
    pub market_gold: i64,
    /// The clan's gold and the coins of its Clan Bank.
    pub clan_gold: i64,
    /// The lines of gold that wait for their characters.
    pub pending_gold: i64,
    /// Every serial of every store, sorted.
    pub serials: Vec<i64>,
}

impl Stores {
    /// The pieces of all stores together.
    pub fn items(&self) -> BTreeMap<ItemId, i64> {
        totals_of(
            [
                &self.carried,
                &self.bags,
                &self.bank,
                &self.market,
                &self.clan,
                &self.pending,
            ]
            .into_iter()
            .flat_map(|store| store.iter().map(|(item, n)| (*item, *n))),
        )
    }

    /// The gold of all stores together.
    pub fn all_gold(&self) -> i64 {
        self.gold + self.bank_gold + self.market_gold + self.clan_gold + self.pending_gold
    }

    /// A serial two stores (or two places) hold, if any.
    pub fn twice(&self) -> Option<i64> {
        self.serials
            .windows(2)
            .find(|pair| pair[0] == pair[1])
            .map(|pair| pair[0])
    }
}

fn add_to(store: &mut BTreeMap<ItemId, i64>, item: &CharacterItem) {
    *store.entry(ItemId(item.item_id)).or_default() += i64::from(item.amount);
}

impl AntiDupeSim {
    /// What every store holds now ([`Stores`]).
    pub fn stores(&self) -> Stores {
        let mut stores = Stores::default();
        let mut accounts = BTreeSet::new();
        for c in &self.chars {
            let row = ready(self.repo.load(c.id)).unwrap().unwrap();
            stores.gold += row.gold;
            for item in self.repo.held_items(c.id) {
                if item.container == BAG_CONTAINER {
                    add_to(&mut stores.bags, &item);
                } else {
                    add_to(&mut stores.carried, &item);
                }
                stores.serials.push(item.serial);
            }
            if accounts.insert(c.account) {
                stores.bank_gold += self.repo.bank_gold(c.account).unwrap_or(0);
                for item in self.repo.bank_items(c.account) {
                    add_to(&mut stores.bank, &item);
                    stores.serials.push(item.serial);
                }
            }
        }
        for who in 0..self.chars.len() {
            let (items, gold) = self.waiting_goods(who);
            for (item, n) in items {
                *stores.pending.entry(item).or_default() += n;
            }
            stores.pending_gold += gold;
        }
        if let Some((bank, materials, gold)) = self.clan_holdings() {
            for item in &bank {
                add_to(&mut stores.clan, item);
                stores.serials.push(item.serial);
            }
            for (item, n) in materials {
                *stores.clan.entry(item).or_default() += n;
            }
            stores.clan_gold += gold;
        }
        if let Some(side) = &self.market {
            let rows = ready(side.repo.load_all()).unwrap();
            for listing in &rows.listings {
                stores.market_gold += listing.escrow_gold;
                if let Some(item) = &listing.item {
                    add_to(&mut stores.market, item);
                    stores.serials.push(item.serial);
                }
            }
            for claim in &rows.claims {
                match &claim.content {
                    ClaimContent::Item(item) => {
                        add_to(&mut stores.market, item);
                        stores.serials.push(item.serial);
                    }
                    ClaimContent::Gold { gold, tax } => stores.market_gold += gold + tax,
                }
            }
        }
        for store in [
            &mut stores.carried,
            &mut stores.bags,
            &mut stores.bank,
            &mut stores.market,
            &mut stores.clan,
            &mut stores.pending,
        ] {
            store.retain(|_, n| *n != 0);
        }
        stores.serials.sort_unstable();
        stores
    }
}
/// The entries in a box, by number.
pub fn entries(shelf: &Shelf) -> Vec<ClaimId> {
    shelf.claims.keys().copied().collect()
}

//! The owner of the market (Phase 6 Task 15): goods on sale, buy orders and the My Orders boxes, and
//! every change of them. The hired merchants (Task 16b) and the marketplace (Task 17) are its two faces;
//! the stall its owner stands behind is none of it ([`crate::stall`]).
//!
//! **One acting character.** A step changes the bag and the gold of the character who asks for it, through
//! a payment ([`super`]); the other side only ever gets an entry in its box. So the seller may be offline,
//! in another zone or between two: nothing of it is needed but its rows.
//!
//! | Command | The acting character | The market |
//! |---|---|---|
//! | [`MarketCommand::Offer`] | gives the goods, or pays the whole price | listings: goods in container 100, or the gold of buy orders |
//! | [`MarketCommand::Buy`] | pays; at a merchant the goods go into the bag | fewer pieces; goods of the marketplace into the buyer's box; the price without the tax into the seller's |
//! | [`MarketCommand::Fill`] | gives the goods | fewer pieces and gold in the order; the goods into the box of who ordered; the price without the tax into the own box |
//! | [`MarketCommand::Cancel`], [`MarketCommand::End`] | – | what is left goes into the owner's box |
//! | [`MarketCommand::Collect`] | gets the entry, whole | the entry is gone |
//! | [`MarketCommand::Open`] | gives the goods | a hired merchant with its lines ([`merchant`]) |
//! | [`MarketCommand::Dismiss`] | – | the merchant is gone, the rest of every line in the owner's box |
//!
//! **A client that shows a bought item in the bag** has it there: a purchase at a merchant answers with
//! the item in the bag, one in the marketplace with an entry in My Orders. The listing decides which, never
//! the request.
//!
//! **What one step holds** ([`Owner::Key`]) is everything of the characters it touches. Two buyers of the
//! last piece, or a buyer and a seller who takes the goods back, are therefore judged one after the other,
//! the second on what the first left. The database checks the same again (`ro_db::market`), so even two
//! servers on one database could not sell a piece twice.
//!
//! **After a lost answer** both characters are read again ([`MarketRepo::holdings`], which waits for a
//! record that still runs); until then nobody buys from them, sells to them or takes anything back.
//!
//! **Memory first** (K171): judging, showing and searching read memory; the database is written once per
//! step and read only at the start and after a doubt.
//!
//! **The king's titles** (K412 (8)) come from the ranking service as a published book
//! ([`Market::sparing_tax_by_title`]): judging a sale reads who holds which title without waiting for anybody, so a
//! seller who is offline is known as well. A title that waives the tax of the place is [`MarketRules::seller_percent`].

mod follow;
mod judge;
mod listing;
mod merchant;
mod orders;
mod rules;
mod shelf;
mod sweep;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};
use ro_content::{Content, ContentHandle};
use ro_db::market::{ClaimId, Goods, ListingId, ListingRow, MarketChange, MarketRows};
use ro_db::{CharacterItem, DbError, MarketRepo};
use ro_util::{CharacterId, Gold, ItemId};
use tokio::sync::{mpsc, watch};

use super::actor::{Followed, Handle, Owner, Reading, Step, Topic};
use super::{SocialCommitted, SocialInput, SocialRefusal, SocialUpdate};
use crate::event::castle_war::tax::CollectedTax;
use crate::item::{ItemInstance, SerialSource};
use crate::world::ranking::title::KingTitles;

pub(in crate::social) use judge::stored;
pub use listing::NewLines;
pub use merchant::{
    Alive, Merchant, MerchantKey, MerchantKind, MerchantLine, Merchants, NewMerchant, Spot,
};
pub use orders::NewOrders;
pub use rules::{MarketRules, OrderLimits, may_not_be_sold, tax_waiver};
pub use shelf::Shelf;
pub use sweep::{SWEEP_CLOCK, spawn_sweep};

/// The address of the market's owner.
pub type MarketHandle = Handle<MarketCommand, MarketAnswer>;

/// The conditions of a new order in the marketplace, by the seller's premium (Task 17 gives them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OrderTerms {
    /// The most open orders of this kind, this one included.
    pub open_limit: usize,
    /// How long it stands.
    pub lasts: SignedDuration,
}

/// What is asked of the market. Only the server makes these; a client's request is checked before.
#[derive(Debug, Clone, PartialEq)]
pub enum MarketCommand {
    /// The own merchant, listings and box.
    Own,
    /// One listing.
    Look(ListingId),
    /// What has ended by now ([`sweep`]).
    Due,
    /// Make orders in the marketplace: put goods on sale, or order goods.
    Offer(Box<NewOrders>),
    /// Buy out of a listing.
    Buy {
        /// The listing.
        listing: ListingId,
        /// Pieces.
        count: u32,
        /// The price the buyer saw; another one by now refuses the purchase.
        unit_price: i64,
    },
    /// Give goods to a buy order.
    Fill {
        /// The order.
        listing: ListingId,
        /// The stack in the bag, exactly as it is.
        item: ItemInstance,
        /// Pieces of it.
        count: u32,
        /// The price the giver saw.
        unit_price: i64,
    },
    /// Take the own listing back: what it holds goes into the box.
    Cancel {
        /// The listing.
        listing: ListingId,
    },
    /// Take an entry out of the own box.
    Collect {
        /// The entry.
        claim: ClaimId,
    },
    /// Hire a merchant.
    Open(Box<NewMerchant>),
    /// The hired merchant ends: what is left goes into the box.
    Dismiss,
    /// The stall the player stands behind, for the window of the marketplace; `None`: it is closed. A word
    /// that holds nothing, so it arrives beside a step of the same character.
    ShowStall {
        /// The stall as it is now.
        stall: Option<Box<Merchant>>,
        /// The instance it stands in.
        alive: Alive,
    },
    /// Something whose time is over ends. Judged again by the clock, so nobody ends anything early.
    End(Ending),
    /// Another service changed the box of a character in the database (the refund of a clan, a deleted
    /// character): it is read again.
    Reread(CharacterId),
}

/// Something in the market whose time is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ending {
    /// Whose it is.
    pub owner: CharacterId,
    /// What it is.
    pub what: Ended,
}

/// What has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// A listing or an entry.
    Goods(Goods),
    /// The merchant with all its lines.
    Merchant,
}

/// What a carried out command answers.
#[derive(Debug, Clone, PartialEq)]
pub enum MarketAnswer {
    /// It is done.
    Done,
    /// The new listing.
    Listed(ListingId),
    /// The own things.
    Own(Arc<Shelf>),
    /// The listing; `None` when it is gone (boxed: a row is many times the size of the other answers).
    Listing(Option<Box<ListingRow>>),
    /// What has ended.
    Due(Vec<Ending>),
}

/// What the market remembers of a running step.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketNote {
    /// Who acts; the owner of the listing for a step of the server.
    by: CharacterId,
    /// The time of the entries it makes.
    at: Timestamp,
    /// The change: memory does what the database did.
    change: MarketChange,
    /// The goods in their new places, when the market still holds them, in the order of the lines.
    goods: Vec<CharacterItem>,
}

/// The market in memory.
pub struct Market<R> {
    repo: Arc<R>,
    /// The items it judges with: those of the last reload it took.
    content: Arc<Content>,
    /// Where a reload puts new content ([`Self::following`]); `None`: the content of the start stays.
    content_source: Option<ContentHandle>,
    rules: MarketRules,
    /// Numbers of listings and of the parts of stacks. Only this task draws; judging borrows the state.
    serials: RefCell<Box<dyn SerialSource>>,
    shelves: BTreeMap<CharacterId, Arc<Shelf>>,
    owner_of: HashMap<ListingId, CharacterId>,
    /// The hired merchants as the instances see them.
    merchants: watch::Sender<Merchants>,
    /// The stalls players stand behind, with the instance of each. Judging borrows the state.
    signs: RefCell<BTreeMap<CharacterId, Alive>>,
    /// The items nobody may order.
    not_ordered: BTreeSet<ItemId>,
    /// Where the tax of a committed sale goes: the castle owner's share (Phase 7 Task 23b, P9-491); `None` = nobody
    /// hears it.
    taxes: Option<mpsc::UnboundedSender<CollectedTax>>,
    /// Who holds which king's title, as the ranking service last published it (K412 (8)); `None` = no title spares
    /// anybody the tax.
    kings: Option<watch::Receiver<Arc<KingTitles>>>,
}

impl<R> std::fmt::Debug for Market<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Market")
            .field("rules", &self.rules)
            .field("characters", &self.shelves.len())
            .field("listings", &self.owner_of.len())
            .finish_non_exhaustive()
    }
}

impl<R: MarketRepo + 'static> Market<R> {
    /// The market as `repo` holds it.
    ///
    /// # Errors
    /// The database failed.
    pub async fn load(
        repo: Arc<R>,
        content: Arc<Content>,
        rules: MarketRules,
        serials: Box<dyn SerialSource>,
    ) -> Result<Self, DbError> {
        let rows = repo.load_all().await?;
        let strays = rows.strays.len();
        let mut market = Self {
            repo,
            content,
            content_source: None,
            rules,
            serials: RefCell::new(serials),
            shelves: BTreeMap::new(),
            owner_of: HashMap::new(),
            merchants: watch::Sender::new(Merchants::default()),
            signs: RefCell::default(),
            not_ordered: BTreeSet::new(),
            taxes: None,
            kings: None,
        };
        for (character, shelf) in shelf::by_character(rows) {
            market.put(character, shelf);
        }
        market.publish(market.shelves.keys().copied());
        tracing::info!(
            characters = market.shelves.len(),
            listings = market.owner_of.len(),
            strays,
            "market loaded"
        );
        Ok(market)
    }
}

impl<R> Market<R> {
    /// The market in which nobody may order `items` (the official server names such a list to the window
    /// of buy orders). Open orders stay.
    #[must_use]
    pub fn refusing_orders_for(mut self, items: impl IntoIterator<Item = ItemId>) -> Self {
        self.not_ordered = items.into_iter().collect();
        self
    }

    /// The market that tells the tax of every committed sale to `taxes` (the event service's ledger of the castle
    /// owner's share, Phase 7 Task 23b, P9-491). Nobody pays more for it: the share is taken out of the tax the
    /// sale books anyway (`ServerEconomyReason::MarketTax`).
    #[must_use]
    pub fn reporting_tax(self, taxes: mpsc::UnboundedSender<CollectedTax>) -> Self {
        Self {
            taxes: Some(taxes),
            ..self
        }
    }

    /// The market that reads who holds which king's title in `kings`, the book the ranking service publishes
    /// ([`crate::world::ranking::service::RankingService::publishing_titles`]): a seller whose title waives the tax of
    /// the place pays none (K412 (8), F 18550: the Trader). Reading it never waits; a title given a moment ago counts
    /// from the service's next publication on.
    #[must_use]
    pub fn sparing_tax_by_title(self, kings: watch::Receiver<Arc<KingTitles>>) -> Self {
        Self {
            kings: Some(kings),
            ..self
        }
    }

    /// The tax rate `seller` pays for a line of a merchant (`in_stall`) or an order of the marketplace, by the king's
    /// title it holds now.
    fn seller_percent(&self, seller: CharacterId, in_stall: bool) -> u32 {
        let held = self
            .kings
            .as_ref()
            .and_then(|kings| kings.borrow().title_of(seller));
        let title = held.and_then(|id| self.content.king_titles.title(id));
        self.rules.seller_percent(in_stall, title)
    }

    /// The same following `source`: from its next message on, the owner judges with the items of the last
    /// reload ([`Owner::take_content`], Phase 8 Task 22): their stack limits, and so the room in a box.
    #[must_use]
    pub fn following(self, source: ContentHandle) -> Self {
        Self {
            content: source.snapshot(),
            content_source: Some(source),
            ..self
        }
    }

    /// `shelf` takes the place of everything `character` had.
    fn put(&mut self, character: CharacterId, shelf: Shelf) {
        self.owner_of.retain(|_, owner| *owner != character);
        self.owner_of
            .extend(shelf.listings.keys().map(|id| (*id, character)));
        if shelf.is_empty() {
            self.shelves.remove(&character);
        } else {
            self.shelves.insert(character, Arc::new(shelf));
        }
    }

    /// Tells the tax of the committed `change` to whoever collects the castle owner's share: a purchase from a
    /// listing and an item given to a buy order carry one; every other step none. A receiver that is gone takes
    /// nothing (the share is not collected then, and nobody pays more).
    fn report_tax(&self, change: &MarketChange) {
        let tax = match change {
            MarketChange::Buy { tax, .. } | MarketChange::Fill { tax, .. } => *tax,
            _ => return,
        };
        if let (Some(taxes), Some(tax)) = (&self.taxes, CollectedTax::of_committed_sale(Gold(tax)))
        {
            let _ = taxes.send(tax);
        }
    }

    fn own(&self, character: CharacterId) -> Arc<Shelf> {
        self.shelves.get(&character).cloned().unwrap_or_default()
    }

    fn listing(&self, id: ListingId) -> Result<&ListingRow, SocialRefusal> {
        self.owner_of
            .get(&id)
            .and_then(|owner| self.shelves.get(owner)?.listings.get(&id))
            .ok_or(SocialRefusal::NoListing)
    }

    /// Everything whose time is over at `at`: listings, and goods with an end of their own.
    fn due(&self, at: Timestamp) -> Vec<Ending> {
        let over = |end: Option<Timestamp>| end.is_some_and(|end| end <= at);
        let mut due = Vec::new();
        for (owner, shelf) in &self.shelves {
            if merchant::is_over(shelf, at) {
                due.push(Ending {
                    owner: *owner,
                    what: Ended::Merchant,
                });
            }
            for (id, row) in &shelf.listings {
                let goods_end = row.item.as_ref().and_then(|item| item.expires_at);
                // The lines of a merchant end with it.
                if over(goods_end) || (over(row.expires_at) && !row.in_stall) {
                    due.push(Ending {
                        owner: *owner,
                        what: Ended::Goods(Goods::Listing(*id)),
                    });
                }
            }
            for (id, claim) in &shelf.claims {
                if let ro_db::market::ClaimContent::Item(item) = &claim.content
                    && over(item.expires_at)
                {
                    due.push(Ending {
                        owner: *owner,
                        what: Ended::Goods(Goods::Claim(*id)),
                    });
                }
            }
        }
        due
    }
}

impl<R: MarketRepo + 'static> Owner for Market<R> {
    const NAME: &'static str = "market";
    /// Everything of one character (module documentation).
    type Key = CharacterId;
    type Command = MarketCommand;
    type Answer = MarketAnswer;
    type Note = MarketNote;
    type Row = MarketRows;

    fn keys(
        &self,
        by: CharacterId,
        command: &MarketCommand,
    ) -> Result<Vec<CharacterId>, SocialRefusal> {
        Ok(match command {
            MarketCommand::Own
            | MarketCommand::Look(_)
            | MarketCommand::Due
            | MarketCommand::ShowStall { .. } => Vec::new(),
            MarketCommand::Offer(_)
            | MarketCommand::Open(_)
            | MarketCommand::Dismiss
            | MarketCommand::Collect { .. } => vec![by],
            MarketCommand::Buy { listing, .. }
            | MarketCommand::Fill { listing, .. }
            | MarketCommand::Cancel { listing } => {
                let owner = self.listing(*listing)?.owner;
                if owner == by {
                    vec![by]
                } else {
                    vec![by.min(owner), by.max(owner)]
                }
            }
            MarketCommand::End(ending) => vec![ending.owner],
            MarketCommand::Reread(character) => vec![*character],
        })
    }

    fn judge(
        &self,
        by: CharacterId,
        command: MarketCommand,
        at: Timestamp,
    ) -> Result<Step<MarketAnswer, MarketNote>, SocialRefusal> {
        match command {
            MarketCommand::Own => Ok(Step::Answer(MarketAnswer::Own(self.own(by)))),
            MarketCommand::Look(id) => Ok(Step::Answer(MarketAnswer::Listing(
                self.listing(id).ok().cloned().map(Box::new),
            ))),
            MarketCommand::Due => {
                self.forget_dead_stalls();
                Ok(Step::Answer(MarketAnswer::Due(self.due(at))))
            }
            MarketCommand::Offer(new) => self.offer(by, *new, at),
            MarketCommand::Buy {
                listing,
                count,
                unit_price,
            } => self.buy(by, listing, count, unit_price, at),
            MarketCommand::Fill {
                listing,
                item,
                count,
                unit_price,
            } => self.fill(by, listing, item, count, unit_price, at),
            MarketCommand::Cancel { listing } => self.cancel(by, listing, at),
            MarketCommand::Collect { claim } => self.collect(by, claim, at),
            MarketCommand::Open(new) => self.open_merchant(by, *new, at),
            MarketCommand::Dismiss => self.dismiss(by, at),
            MarketCommand::ShowStall { stall, alive } => {
                self.show_stall(by, stall.map(|stall| *stall), alive);
                Ok(Step::Answer(MarketAnswer::Done))
            }
            MarketCommand::End(ending) => self.end(ending, at),
            MarketCommand::Reread(_) => Ok(Step::Reread(MarketAnswer::Done)),
        }
    }

    fn committed(&mut self, note: MarketNote, made: SocialCommitted) -> Followed<MarketAnswer> {
        let answer = match &note.change {
            MarketChange::List {
                stall: None, lines, ..
            } => lines
                .first()
                .map_or(MarketAnswer::Done, |line| MarketAnswer::Listed(line.id)),
            _ => MarketAnswer::Done,
        };
        let changed = match made {
            SocialCommitted::Market(made) => {
                // Committed: the tax is booked, whether memory follows or reads again.
                self.report_tax(&note.change);
                self.follow(note, made)
            }
            SocialCommitted::Clan(_) | SocialCommitted::Nothing => {
                tracing::error!("a market change was answered by another service");
                None
            }
        };
        self.publish(changed.iter().flatten().copied());
        Followed {
            answer,
            is_complete: changed.is_some(),
            changed: changed.unwrap_or_default(),
        }
    }

    fn read(&self, key: CharacterId) -> Reading<MarketRows> {
        let repo = Arc::clone(&self.repo);
        Box::pin(async move { repo.holdings(key).await })
    }

    fn replace(&mut self, key: CharacterId, row: MarketRows) -> Vec<CharacterId> {
        let shelf = shelf::by_character(row).remove(&key).unwrap_or_default();
        self.put(key, shelf);
        self.publish([key]);
        vec![key]
    }

    fn refused(&self, reason: SocialRefusal) -> SocialInput {
        SocialInput::MarketRefused(reason, None)
    }

    fn refused_about(&self, topic: Topic, reason: SocialRefusal) -> SocialInput {
        let ask = match topic {
            Topic::Asked(ask) => Some(ask),
            Topic::Other
            | Topic::Bank(_)
            | Topic::Members
            | Topic::ClanNotice
            | Topic::ClanRename => None,
        };
        SocialInput::MarketRefused(reason, ask)
    }

    fn take_content(&mut self) -> Vec<CharacterId> {
        if let Some(new) = self
            .content_source
            .as_ref()
            .and_then(|source| source.newer_than(&self.content))
        {
            // No projection of the market is counted from the content.
            self.content = new;
            tracing::info!("the market works with new content");
        }
        Vec::new()
    }

    fn project(&self, character: CharacterId) -> SocialUpdate {
        SocialUpdate::Market(self.own(character))
    }
}

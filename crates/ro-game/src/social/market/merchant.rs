//! What of the market stands in the world (Phase 6 Tasks 16b and 17): hired merchants, the figures of the
//! marketplace's orders ([`super::orders`]), and the stalls players stand behind, which are not the
//! market's ([`crate::stall`]) but are listed in its window too.
//!
//! A **hired merchant** is one row with its lines ([`MarketChange::List`] with a stall). A character has at
//! most one, opens it whole in one payment and ends it whole; what it sells lies in the escrow, and every
//! end puts the rest into the box of its owner:
//!
//! | End | By |
//! |---|---|
//! | its owner sends it away | [`super::MarketCommand::Dismiss`] |
//! | its time is over, also while the server was down | the sweep |
//! | nothing is left on it | the sweep |
//!
//! **Where the world sees them.** The owner publishes everything with something left ([`Merchants`]); an
//! instance looks once a tick whether that changed, the marketplace's socket when it is asked, and neither
//! waits. What they show may be a moment old. A purchase names the listing and its price and is judged
//! here.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use glam::IVec3;
use jiff::{SignedDuration, Timestamp};
use ro_db::market::{
    ClaimReason, ListingId, ListingKind, ListingRow, MarketChange, PlaceRow, StallRow,
};
use ro_db::{CharacterItem, MARKET_CLAIM_CONTAINER, MarketRepo};
use ro_util::{CharacterId, ItemId, ItemSerial, ZoneId};
use tokio::sync::watch;

use super::judge::{Judged, alone, pays};
use super::listing::{Draft, NewLines, ends};
use super::{Market, MarketNote, Shelf};
use crate::item::ItemInstance;
use crate::social::SocialRefusal;

/// Where something of a character stands, and whose it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    /// The zone.
    pub zone: ZoneId,
    /// The channel.
    pub channel: u16,
    /// Whole centimetres.
    pub position: IVec3,
    /// Degrees.
    pub yaw: f32,
    /// The name of the character.
    pub name: String,
    /// The race of the character.
    pub race: i32,
}

/// A merchant to hire.
#[derive(Debug, Clone, PartialEq)]
pub struct NewMerchant {
    /// The stacks it sells, or parts of them, exactly as the bag holds them: pieces and the price of one.
    pub goods: Vec<(ItemInstance, u32, i64)>,
    /// Where it stands.
    pub spot: Spot,
    /// How long it stands.
    pub lasts: SignedDuration,
}

/// Whether the instance of a stall still runs. An instance that crashed says nothing any more, so the market
/// asks this once a second and takes its stalls off the list.
#[derive(Debug, Clone, Default)]
pub struct Alive(Weak<()>);

impl PartialEq for Alive {
    fn eq(&self, other: &Self) -> bool {
        Weak::ptr_eq(&self.0, &other.0)
    }
}

impl Alive {
    /// As long as `life` is held.
    pub fn of(life: &Arc<()>) -> Self {
        Self(Arc::downgrade(life))
    }

    fn is_over(&self) -> bool {
        self.0.strong_count() == 0
    }
}

/// What stands in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MerchantKind {
    /// A hired merchant.
    Hired,
    /// The figure of orders of the marketplace.
    Orders,
    /// A stall its owner stands behind; the world shows it on the player itself.
    Attended,
}

/// A character has one of each kind at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MerchantKey {
    /// Whose it is.
    pub owner: CharacterId,
    /// What it is.
    pub kind: MerchantKind,
}

/// An open line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MerchantLine {
    /// The listing a purchase names; `None` at a stall its owner stands behind.
    pub listing: Option<ListingId>,
    /// The goods, `amount` what is left; for a buy order a plain stack of what is still wanted, without a
    /// serial.
    pub item: ItemInstance,
    /// Gold for one piece.
    pub price: i64,
}

/// A merchant as the world shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Merchant {
    /// Whose it is and what.
    pub key: MerchantKey,
    /// Where it stands.
    pub spot: Spot,
    /// Its lines are buy orders.
    pub is_buying: bool,
    /// The seller's time on the auction socket (`UnixTime`): a hired merchant's opening; for the orders of the
    /// marketplace the later of the newest order and the last deal (sweep A: the official time moved to the second of
    /// a purchase; the newest order without a deal is `guessed`).
    pub since: Timestamp,
    /// What is left, in the order of the listings.
    pub lines: Vec<MerchantLine>,
}

/// Everything with something left.
pub type Merchants = Arc<BTreeMap<MerchantKey, Arc<Merchant>>>;

fn attended(owner: CharacterId) -> MerchantKey {
    MerchantKey {
        owner,
        kind: MerchantKind::Attended,
    }
}

/// The goods of an open line.
fn goods_of(row: &ListingRow) -> Option<ItemInstance> {
    let Some(item) = &row.item else {
        let wanted = u32::try_from(row.amount_left).ok()?;
        let plain = ItemInstance::plain(ItemSerial(0), ItemId(row.item_id), wanted, 0);
        return Some(plain);
    };
    ItemInstance::from_stored(item)
        .inspect_err(|error| {
            tracing::error!(listing = row.id.0, %error, "goods on sale are not readable");
        })
        .ok()
}

fn shown<'r>(rows: impl Iterator<Item = &'r ListingRow>) -> Vec<MerchantLine> {
    rows.filter_map(|row| {
        Some(MerchantLine {
            listing: Some(row.id),
            item: goods_of(row)?,
            price: row.unit_price,
        })
    })
    .collect()
}

impl From<&StallRow> for Spot {
    fn from(stall: &StallRow) -> Self {
        Self {
            zone: ZoneId(stall.zone_id),
            channel: stall.channel,
            position: stall.position,
            yaw: stall.yaw,
            name: stall.name.clone(),
            race: stall.race,
        }
    }
}

impl From<&PlaceRow> for Spot {
    fn from(place: &PlaceRow) -> Self {
        Self {
            zone: ZoneId(place.zone_id),
            channel: place.channel,
            position: place.position,
            yaw: place.yaw,
            name: place.name.clone(),
            race: place.race,
        }
    }
}

/// What of `shelf` stands in the world as `key`; `None` without it and once nothing is left on it.
fn merchant_of(shelf: &Shelf, key: MerchantKey) -> Option<Merchant> {
    let (spot, since, is_buying, lines) = match key.kind {
        MerchantKind::Hired => {
            let stall = shelf.stall.as_ref()?;
            let lines = shown(shelf.stall_lines());
            (Spot::from(stall), stall.opened_at, false, lines)
        }
        MerchantKind::Orders => {
            let place = shelf.place.as_ref()?;
            // One kind at a time is the rule of the client's window; the sales go first all the same.
            let sales = shelf.orders(ListingKind::Sale).next().is_some();
            let kind = if sales {
                ListingKind::Sale
            } else {
                ListingKind::BuyOrder
            };
            let newest = shelf.orders(kind).map(|row| row.listed_at).max()?;
            let last_deal = match kind {
                ListingKind::Sale => shelf.last_sold_at,
                ListingKind::BuyOrder => shelf.last_filled_at,
            };
            let since = last_deal.map_or(newest, |deal| deal.max(newest));
            (Spot::from(place), since, !sales, shown(shelf.orders(kind)))
        }
        MerchantKind::Attended => return None,
    };
    (!lines.is_empty()).then_some(Merchant {
        key,
        spot,
        is_buying,
        since,
        lines,
    })
}

impl<R> Market<R> {
    /// What stands in the world, now and after every change.
    pub fn merchants(&self) -> watch::Receiver<Merchants> {
        self.merchants.subscribe()
    }

    /// Publishes what of `changed` stands in the world, if it looks another way than before.
    pub(super) fn publish(&self, changed: impl IntoIterator<Item = CharacterId>) {
        let kinds = [MerchantKind::Hired, MerchantKind::Orders];
        let news = changed.into_iter().flat_map(|owner| {
            kinds.map(|kind| {
                let key = MerchantKey { owner, kind };
                let shelf = self.shelves.get(&owner);
                (key, shelf.and_then(|own| merchant_of(own, key)))
            })
        });
        self.show(news.collect());
    }

    /// `by` opened a stall in the instance of `alive`, has other goods on it, or closed it (`None`). An
    /// instance that `by` has left takes nothing away that stands in the next one.
    pub(super) fn show_stall(&self, by: CharacterId, stall: Option<Merchant>, alive: Alive) {
        let key = attended(by);
        let mut signs = self.signs.borrow_mut();
        let stall = stall.filter(|stall| stall.key == key);
        if stall.is_some() {
            signs.insert(by, alive);
        } else if signs.get(&by).is_some_and(|now| *now == alive) {
            signs.remove(&by);
        } else {
            return;
        }
        self.show(vec![(key, stall)]);
    }

    /// Takes the stalls of instances that crashed off the list.
    pub(super) fn forget_dead_stalls(&self) {
        let mut signs = self.signs.borrow_mut();
        let dead: Vec<CharacterId> = signs
            .iter()
            .filter(|(_, alive)| alive.is_over())
            .map(|(owner, _)| *owner)
            .collect();
        for owner in &dead {
            signs.remove(owner);
        }
        self.show(
            dead.into_iter()
                .map(|owner| (attended(owner), None))
                .collect(),
        );
    }

    fn show(&self, mut news: Vec<(MerchantKey, Option<Merchant>)>) {
        {
            let all = self.merchants.borrow();
            news.retain(|(key, now)| all.get(key).map(Arc::as_ref) != now.as_ref());
        }
        if news.is_empty() {
            return;
        }
        self.merchants.send_modify(|all| {
            let all = Arc::make_mut(all);
            for (key, merchant) in news {
                match merchant {
                    Some(merchant) => all.insert(key, Arc::new(merchant)),
                    None => all.remove(&key),
                };
            }
        });
    }
}

/// Whether the hired merchant of `own` has ended at `at` (module documentation).
pub(super) fn is_over(own: &Shelf, at: Timestamp) -> bool {
    own.stall
        .as_ref()
        .is_some_and(|stall| stall.closes_at <= at || own.stall_lines().next().is_none())
}

impl<R: MarketRepo + 'static> Market<R> {
    pub(super) fn open_merchant(&self, by: CharacterId, new: NewMerchant, at: Timestamp) -> Judged {
        let NewMerchant { goods, spot, lasts } = new;
        if self.own(by).stall.is_some() {
            return Err(SocialRefusal::HasMerchant);
        }
        let closes_at = ends(at, lasts).ok_or(SocialRefusal::Invalid)?;
        // Its prices are its own: orders of the marketplace may ask others.
        let Draft { lines, goods, side } =
            self.draft(by, NewLines::Sells(goods), &[], closes_at)?;
        let stall = StallRow {
            owner: by,
            zone_id: spot.zone.0,
            channel: spot.channel,
            position: spot.position,
            yaw: spot.yaw,
            // No client record carries a message of a merchant.
            title: String::new(),
            name: spot.name,
            race: spot.race,
            opened_at: at,
            closes_at,
        };
        let change = MarketChange::List {
            stall: Some(stall),
            place: None,
            lines,
        };
        let note = MarketNote {
            by,
            at,
            change,
            goods,
        };
        pays(side, note)
    }

    pub(super) fn dismiss(&self, by: CharacterId, at: Timestamp) -> Judged {
        self.close_merchant(by, ClaimReason::Cancelled, at)
    }

    pub(super) fn end_merchant(&self, owner: CharacterId, at: Timestamp) -> Judged {
        if !is_over(&self.own(owner), at) {
            return Err(SocialRefusal::Invalid);
        }
        self.close_merchant(owner, ClaimReason::Expired, at)
    }

    /// The merchant of `owner` ends: every line goes into the box, into slots that were booked when it
    /// opened.
    fn close_merchant(&self, owner: CharacterId, reason: ClaimReason, at: Timestamp) -> Judged {
        let own = self.own(owner);
        if own.stall.is_none() {
            return Err(SocialRefusal::NoMerchant);
        }
        let held: Vec<(ListingId, &CharacterItem)> = own
            .stall_lines()
            .filter_map(|row| Some((row.id, row.item.as_ref()?)))
            .collect();
        let free = own
            .free_box_slots(held.len())
            .ok_or(SocialRefusal::BoxFull)?;
        let mut slots = Vec::with_capacity(held.len());
        let mut goods = Vec::with_capacity(held.len());
        for ((listing, item), slot) in held.into_iter().zip(free) {
            slots.push((listing, slot));
            goods.push(CharacterItem {
                container: MARKET_CLAIM_CONTAINER.0,
                slot_number: slot,
                ..item.clone()
            });
        }
        alone(MarketNote {
            by: owner,
            at,
            change: MarketChange::CloseStall {
                owner,
                reason,
                slots,
            },
            goods,
        })
    }
}

impl Shelf {
    /// The lines of the hired merchant, in the order of their numbers.
    pub fn stall_lines(&self) -> impl Iterator<Item = &ListingRow> {
        self.listings.values().filter(|row| row.in_stall)
    }

    /// The open orders of `kind` in the marketplace as they are shown, in the order of their numbers.
    pub fn order_lines(&self, kind: ListingKind) -> Vec<MerchantLine> {
        shown(self.orders(kind))
    }

    /// The zone of the hired merchant that stands for this character.
    pub fn merchant_zone(&self) -> Option<ZoneId> {
        let stall = self.stall.as_ref()?;
        let sells = self.stall_lines().next().is_some();
        sells.then_some(ZoneId(stall.zone_id))
    }
}

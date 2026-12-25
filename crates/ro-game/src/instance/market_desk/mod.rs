//! The market in the instance (Phase 6 Tasks 16b and 17): the merchants that stand here, and what the players here
//! ask of the market's owner ([`crate::social::market`]). Everything runs in the apply phase: the requests
//! of the inbound seam (`stall.rs`) and [`Instance::market_pass`] at the end of the tick.
//!
//! **Nothing is decided here.** A request goes to the owner and its end shows in what comes back: the
//! player's projection ([`crate::social::market::Shelf`]) or a refusal. A player has one request under way
//! ([`Asked`]); the next waits or is refused. A request carries a number ([`AskId`]) that its refusal names,
//! so the refusal of one that already ended (it got no answer in time) ends nothing of the next (P9-293).
//!
//! | Request | It is carried out once |
//! |---|---|
//! | hire a merchant, send it away | the projection has it, or no longer |
//! | make orders, buy, give to a buy order | the payment left the player and the projection is a newer one |
//! | take an order back | the projection no longer has it |
//! | take an entry of the box | the projection no longer has it |
//!
//! and the player's Exchange is applied; the records of the end follow those of the Exchange.
//!
//! **A merchant stands on its channel.** If that channel is not open, channel 1 has it. What it sells is
//! bought by listing, so the owner sells a piece once wherever it is asked for.
//!
//! **A stall its player stands behind** (`stall.rs`) is told to the market for the window that lists all
//! ([`MarketCommand::ShowStall`]). The word is kept until the market's queue takes it. It carries a sign
//! of life of this instance ([`Alive`]), so the market forgets the stalls of one that crashed.

mod marketplace;
mod my_orders;
mod shopping;

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_db::market::ListingId;
use ro_net_ue::NetGuid;
use ro_protocol::facts;
use ro_protocol::structs::PazarSlotInfo;
use ro_protocol::ue::ObjectRef;
use ro_util::CharacterId;
use tokio::sync::watch;

pub(super) use self::my_orders::TakeRequest;
use self::shopping::View;
use super::Instance;
use crate::item::ItemInstance;
use crate::npc::NpcNet;
use crate::social::market::{
    Alive, MarketRules, Merchant, MerchantKey, MerchantKind, Merchants, NewMerchant, Spot,
};
use crate::social::{AskId, Asker, MarketCommand, SocialRefusal};
use crate::stall::marketplace::limit_code;
use crate::stall::merchant::{Body, HIRED_NPC, Standing, merchant_time};
use crate::stall::my_orders::{Told, box_taken};
use crate::stall::wire::{StallCall, buy_failed};
use crate::stall::{Line, StallRefusal, lines_of};
use crate::unit::{PlayerId, UnitRef};
use crate::world::ChannelNo;
use crate::zone::dynamic_actors::DynamicKind;
use crate::zone::world_actors::fact_class;

/// How long a request may be under way (ours). An answer that a full queue dropped is not sent again; without an
/// end the player could ask for nothing more until it left the zone. One that is carried out later all the same
/// still shows in the projection.
const ANSWER_MAX: Duration = Duration::from_secs(30);

/// What a player hears who cannot act now.
pub(super) const NOT_NOW: &str = "You cannot open a merchant now.";

/// A request that ends with a payment.
#[derive(Debug, Clone, Copy)]
struct Paying {
    /// The version of the projection when the payment left; nothing else changes it from then to its end.
    seen: u64,
    /// The payment left the player.
    is_paying: bool,
}

/// The request of a player the market is carrying out.
#[derive(Debug)]
enum Asked {
    /// A hired merchant.
    Hire,
    /// The end of the hired merchant.
    Dismiss,
    /// Orders in the marketplace.
    Offer(Paying),
    /// Pieces of a line of the merchant it looks at.
    Buy(Paying),
    /// Pieces of somebody's order in the marketplace, bought or given.
    Deal(Paying),
    /// An own order back.
    TakeBack(ListingId),
    /// An entry of the box.
    Take(Told),
}

/// What a player has to do with the market.
#[derive(Debug, Default)]
struct Desk {
    asked: Option<Asked>,
    /// The number of `asked`.
    ask: Option<AskId>,
    /// Since when.
    since: Option<Instant>,
    view: Option<View>,
    /// The box as its client was last told.
    told: Vec<Told>,
    /// The places of `told` it still wants to take.
    takes: VecDeque<usize>,
    /// The own orders it still wants back.
    backs: VecDeque<ListingId>,
    /// Its client asked for the box, or for its orders: told once at the end of the tick, however often.
    wants_box: bool,
    wants_orders: bool,
}

/// The market as an instance has it.
#[derive(Debug, Default)]
pub(super) struct MarketDesks {
    /// What the owner publishes; `None` before the first look.
    feed: Option<watch::Receiver<Merchants>>,
    /// The open channels at the last look.
    channels: Vec<ChannelNo>,
    /// The merchants that stand here.
    pub(super) standing: BTreeMap<MerchantKey, Standing>,
    /// The merchants of `standing` whose owner plays here, as the last tick found them.
    owned: Vec<MerchantKey>,
    desks: BTreeMap<PlayerId, Desk>,
    /// The stalls players stand behind that the market has not heard of; `None`: closed.
    signs: BTreeMap<CharacterId, (Asker, Option<Box<Merchant>>)>,
    /// Held as long as this instance runs.
    life: Arc<()>,
    /// The number of the last request sent.
    last_ask: AskId,
}

impl MarketDesks {
    fn desk(&mut self, id: PlayerId) -> &mut Desk {
        self.desks.entry(id).or_default()
    }
}

impl Instance {
    /// Sends `command` of the player `id` to the market as its request `ask`; `false` when it does not get
    /// there now.
    fn ask_market(&self, id: PlayerId, command: MarketCommand, ask: AskId) -> bool {
        let (Some(placed), Some(ports)) = (self.players.get(id), self.session.transfers.social())
        else {
            return false;
        };
        let by = Asker {
            character: placed.player.character,
            admission: placed.admission,
        };
        ports.market.send_asked(by, command, ask)
    }

    /// Sends `command` of the player `id` to the market as its request `asked`, which is under way from now
    /// on; `false` when it does not get there now, and nothing is under way then.
    fn ask(&mut self, id: PlayerId, command: MarketCommand, asked: Asked) -> bool {
        let ask = self.market.last_ask.next();
        if !self.ask_market(id, command, ask) {
            return false;
        }
        self.market.last_ask = ask;
        let now = self.tick_at;
        let desk = self.market.desk(id);
        desk.asked = Some(asked);
        desk.ask = Some(ask);
        desk.since = Some(now);
        true
    }

    /// The actor of the merchant `key` as a client names it, if it stands here. Test support only.
    #[doc(hidden)]
    pub fn merchant_ref(&self, key: MerchantKey) -> Option<ObjectRef> {
        let standing = self.market.standing.get(&key)?;
        Some(ObjectRef::new(standing.net_guid().0))
    }

    /// Whether the market is carrying out a request of the player `id`.
    pub(super) fn waits_for_market(&self, id: PlayerId) -> bool {
        self.market
            .desks
            .get(&id)
            .is_some_and(|desk| desk.asked.is_some())
    }

    /// Whether a merchant stands closer than `distance` cm to `position`.
    pub(super) fn merchant_near(&self, position: Vec3, distance: f32) -> bool {
        self.market
            .standing
            .values()
            .any(|standing| standing.position().distance(position) < distance)
    }

    /// Where the player `id` stands, for a merchant or orders.
    fn spot_of(&self, id: PlayerId) -> Option<Spot> {
        let player = &self.players.get(id)?.player;
        Some(Spot {
            zone: self.def.zone,
            channel: self.def.channel,
            position: player.unit.position.round().as_ivec3(),
            yaw: player.unit.yaw_deg,
            name: player.name.clone(),
            race: i32::from(u8::from(player.race)),
        })
    }

    /// The rules of the market, as its owner has them (P9-293); the official ones while no market is wired.
    pub(super) fn market_rules(&self) -> MarketRules {
        self.session
            .transfers
            .social()
            .map_or_else(MarketRules::default, |ports| ports.rules)
    }

    /// The goods a client names, as the bag of the player `id` holds them.
    fn goods_of(
        &self,
        id: PlayerId,
        goods: &[PazarSlotInfo],
    ) -> Result<Vec<(ItemInstance, u32, i64)>, &'static str> {
        let player = &self.players.get(id).ok_or(NOT_NOW)?.player;
        let items = &self.session.content.items;
        let lines = lines_of(&player.inventory, items, &self.market_rules(), goods)
            .map_err(StallRefusal::text)?;
        if lines
            .iter()
            .any(|line| player.duration_is_held(line.item.serial))
        {
            return Err(StallRefusal::InUse.text());
        }
        let sold = |line: &Line| (line.item, line.left, line.price);
        Ok(lines.iter().map(sold).collect())
    }

    /// Asks the market for a hired merchant of the player `id`, whose place was checked. Its end comes with
    /// the projection or a refusal.
    pub(super) fn ask_for_merchant(
        &mut self,
        id: PlayerId,
        goods: &[PazarSlotInfo],
    ) -> Result<(), &'static str> {
        let placed = self.players.get(id).ok_or(NOT_NOW)?;
        if placed.social.market().stall.is_some() {
            return Err(SocialRefusal::HasMerchant.text());
        }
        let active = placed.player.premiums.active().map(|entry| entry.kind);
        let new = NewMerchant {
            goods: self.goods_of(id, goods)?,
            spot: self.spot_of(id).ok_or(NOT_NOW)?,
            lasts: merchant_time(active),
        };
        if !self.ask(id, MarketCommand::Open(Box::new(new)), Asked::Hire) {
            return Err(SocialRefusal::Busy.text());
        }
        Ok(())
    }

    /// `ServerOflinePazarClose`: the player `id` sends its hired merchant away. The client asks for its box
    /// by itself afterwards.
    pub(super) fn dismiss_merchant(&mut self, id: PlayerId) {
        let own = self.players.get(id).map(|placed| placed.social.market());
        let refused = if own.is_none_or(|own| own.merchant_zone().is_none()) {
            SocialRefusal::NoMerchant
        } else if !self.waits_for_market(id) && self.ask(id, MarketCommand::Dismiss, Asked::Dismiss)
        {
            return;
        } else {
            SocialRefusal::Busy
        };
        self.service_line(id, refused.text(), false);
    }

    /// Apply phase, once at the end of the tick, after the payments and projections of it.
    pub(super) fn market_pass(&mut self) {
        self.read_merchants();
        self.find_owners();
        let players: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|(id, _)| self.market.desks.contains_key(id))
            .map(|(id, _)| id)
            .collect();
        for id in players {
            self.settle(id);
            self.answer_windows(id);
            self.next_back(id);
            self.next_take(id);
            self.refresh_view(id);
        }
        self.tell_signs();
    }

    /// Whether `merchant` stands in this instance (module documentation).
    fn stands_here(&self, merchant: &Merchant) -> bool {
        let spot = &merchant.spot;
        let is_open = |channel: u16| {
            let open = &self.market.channels;
            open.is_empty() || open.iter().any(|other| other.get() == channel)
        };
        let is_first = self.def.channel == ChannelNo::FIRST.get();
        DynamicKind::of(UnitRef::Merchant(merchant.key)).is_some()
            && spot.zone == self.def.zone
            && (spot.channel == self.def.channel || (is_first && !is_open(spot.channel)))
    }

    /// Follows what the owner publishes: the merchants that are new, gone or have other goods.
    fn read_merchants(&mut self) {
        let Some(ports) = self.session.transfers.social() else {
            return;
        };
        let open = self.zone.as_deref().map_or(&[][..], |z| z.open_channels());
        let mut is_new = self.market.feed.is_none() || self.market.channels != open;
        if is_new {
            self.market.channels = open.to_vec();
        }
        let feed = self
            .market
            .feed
            .get_or_insert_with(|| ports.merchants.clone());
        // An error: the market ended with the server.
        is_new |= feed.has_changed().unwrap_or(false);
        if !is_new {
            return;
        }
        let all = Arc::clone(&feed.borrow_and_update());
        let gone: Vec<MerchantKey> = self
            .market
            .standing
            .iter()
            .filter(|(key, standing)| {
                let now = all.get(key);
                now.is_none_or(|now| !standing.is_still(now) || !self.stands_here(now))
            })
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            self.unfile_dynamic(UnitRef::Merchant(key));
            self.market.standing.remove(&key);
            tracing::debug!(character_id = key.owner.0, kind = ?key.kind, "merchant disappears");
        }
        for (key, merchant) in all.iter() {
            if self.market.standing.contains_key(key) {
                self.restock(*key, merchant);
            } else if self.stands_here(merchant) {
                self.stand(Arc::clone(merchant));
            }
        }
    }

    /// The owners of the merchants here that play here themselves. Found from the players' side (P9-293):
    /// a tick costs a look of two keys per player here however many merchants stand, and nothing where none
    /// stands.
    fn find_owners(&mut self) {
        let market = &mut self.market;
        for key in market.owned.drain(..) {
            if let Some(standing) = market.standing.get_mut(&key) {
                standing.owner_pawn = NetGuid::NULL;
            }
        }
        if market.standing.is_empty() {
            return;
        }
        for placed in self.players.values() {
            let Some(ids) = placed.actor_ids() else {
                continue;
            };
            for kind in [MerchantKind::Hired, MerchantKind::Orders] {
                let key = MerchantKey {
                    owner: placed.player.character,
                    kind,
                };
                if let Some(standing) = market.standing.get_mut(&key) {
                    standing.owner_pawn = ids.pawn;
                    market.owned.push(key);
                }
            }
        }
    }

    fn stand(&mut self, merchant: Arc<Merchant>) {
        let key = merchant.key;
        let body = self.allocate_merchant(key.kind);
        let standing = Standing::new(merchant, body, &self.session.content.items);
        self.market.standing.insert(key, standing);
        self.file_dynamic(UnitRef::Merchant(key));
        tracing::debug!(character_id = key.owner.0, kind = ?key.kind, "merchant appears");
    }

    /// The merchant `key` may have other goods; who sees it hears so.
    fn restock(&mut self, key: MerchantKey, merchant: &Arc<Merchant>) {
        let Some(standing) = self.market.standing.get_mut(&key) else {
            return;
        };
        if Arc::ptr_eq(&standing.merchant, merchant) {
            return;
        }
        standing.merchant = Arc::clone(merchant);
        let goods = standing.goods(&self.session.content.items);
        if goods == standing.preview {
            return;
        }
        standing.preview = goods;
        let call = standing.preview_call();
        for viewer in self.observers_of(UnitRef::Merchant(key)) {
            self.stall_call(viewer, call.clone());
        }
    }

    /// The network side of a new merchant, without NetGUIDs in an instance without a world.
    fn allocate_merchant(&mut self, kind: MerchantKind) -> Body {
        let is_hired = kind == MerchantKind::Hired;
        let stats = self.session.content.npc_stats.get(HIRED_NPC);
        let health = stats
            .and_then(|stat| stat.maximum_health.as_ref())
            .map(|health| health.value);
        let nothing = |health| {
            if is_hired {
                Body::Hired(NpcNet::default(), health)
            } else {
                Body::Orders(NetGuid::NULL)
            }
        };
        let Some(zone) = self.zone.as_deref_mut() else {
            return nothing(health);
        };
        let actor = if is_hired {
            DynamicKind::Hired
        } else {
            DynamicKind::Orders
        };
        let allocated = zone
            .dynamic
            .ensure_archetype(actor, &mut zone.cache)
            .map_err(|error| error.to_string())
            .and_then(|_| {
                if !is_hired {
                    let guid = zone.cache.assign_dynamic();
                    return guid.map(Body::Orders).map_err(|error| error.to_string());
                }
                let behavior = fact_class(facts::UDP_NPC_BEHAVIOR_COMPONENT_CLASS)
                    .map_err(|error| error.to_string())?;
                NpcNet::allocate(&mut zone.cache, behavior)
                    .map(|net| Body::Hired(net, health))
                    .map_err(|error| error.to_string())
            });
        allocated.unwrap_or_else(|error| {
            tracing::error!(%error, "merchant without a NetGUID: not replicated");
            nothing(health)
        })
    }

    /// Tells the client of the player `id` what its windows asked for in this tick.
    fn answer_windows(&mut self, id: PlayerId) {
        let desk = self.market.desk(id);
        let wants_box = std::mem::take(&mut desk.wants_box);
        let wants_orders = std::mem::take(&mut desk.wants_orders);
        if wants_box {
            self.show_box(id);
        }
        if wants_orders {
            self.show_own_orders(id);
        }
    }

    /// Ends the request of the player `id` that was carried out.
    fn settle(&mut self, id: PlayerId) {
        let (Some(placed), Some(desk)) = (self.players.get(id), self.market.desks.get_mut(&id))
        else {
            return;
        };
        if placed.player.has_pending_txn() {
            return;
        }
        let own = placed.social.market();
        let is_paid =
            |paying: &Paying| paying.is_paying && placed.social.market_version() > paying.seen;
        let is_done = match &desk.asked {
            None => false,
            Some(Asked::Hire) => own.stall.is_some(),
            Some(Asked::Dismiss) => own.stall.is_none(),
            Some(Asked::Offer(paying) | Asked::Buy(paying) | Asked::Deal(paying)) => {
                is_paid(paying)
            }
            Some(Asked::TakeBack(listing)) => !own.listings.contains_key(listing),
            Some(Asked::Take(told)) => !own.claims.contains_key(&told.claim),
        };
        if !is_done {
            let is_lost = desk.asked.is_some()
                && desk.since.is_some_and(|since| {
                    self.tick_at.saturating_duration_since(since) >= ANSWER_MAX
                });
            if is_lost {
                tracing::warn!(?id, asked = ?desk.asked, "no answer of the market");
                self.end_refused(id, SocialRefusal::Busy);
                self.service_line(id, SocialRefusal::Busy.text(), false);
            }
            return;
        }
        let bag = placed.player.stall_bag(&[]);
        let is_last = desk.backs.is_empty();
        match desk.asked.take() {
            // The official body answers with the bag alone: its owner is free to go.
            Some(Asked::Hire) => self.stall_record(id, bag),
            Some(Asked::Offer(_)) => {
                self.stall_record(id, bag);
                self.show_own_orders(id);
            }
            Some(Asked::Deal(_)) => self.deal_done(id),
            Some(Asked::TakeBack(_)) if is_last => self.show_own_orders(id),
            Some(Asked::Take(told)) => {
                self.stall_call(id, box_taken(&told));
                self.show_rest_of_box(id);
            }
            Some(Asked::Buy(_) | Asked::TakeBack(_) | Asked::Dismiss) | None => {}
        }
    }

    /// The market refused `reason` to the player `id`, for its request `ask` when it names one (P9-293). Only
    /// the refusal of the request under way ends it; one of a word the instance sent by itself (a reread of
    /// the name) ends nothing. `false`: the refusal is of a request that has ended, whose end the player has
    /// heard of; nobody is told.
    pub(super) fn market_refused(
        &mut self,
        id: PlayerId,
        reason: SocialRefusal,
        ask: Option<AskId>,
    ) -> bool {
        let Some(ask) = ask else {
            return true;
        };
        let under_way = self
            .market
            .desks
            .get(&id)
            .filter(|desk| desk.asked.is_some())
            .and_then(|desk| desk.ask);
        if under_way != Some(ask) {
            tracing::debug!(?id, ?ask, %reason, "refusal of a market request that has ended");
            return false;
        }
        self.end_refused(id, reason);
        true
    }

    /// The request under way of the player `id` ends, refused for `reason`.
    fn end_refused(&mut self, id: PlayerId, reason: SocialRefusal) {
        let Some(desk) = self.market.desks.get_mut(&id) else {
            return;
        };
        match desk.asked.take() {
            Some(Asked::Hire) => self.stall_call(id, StallCall::OpenFailed),
            Some(Asked::Offer(_)) => {
                self.stall_call(id, StallCall::OpenFailed);
                if reason == SocialRefusal::TooManyOrders {
                    let active = self
                        .players
                        .get(id)
                        .and_then(|placed| placed.player.premiums.active());
                    let code = limit_code(active.map(|entry| entry.kind));
                    self.stall_call(id, buy_failed(code));
                }
            }
            Some(Asked::Buy(_) | Asked::Deal(_)) => {
                self.stall_call(id, buy_failed(shopping::code_of(reason)));
            }
            // The window shows what is still there.
            Some(Asked::TakeBack(_)) => self.show_own_orders(id),
            Some(Asked::Take(_) | Asked::Dismiss) | None => {}
        }
    }

    /// The payment of what the player `id` asked for has started.
    pub(super) fn pays_market(&mut self, id: PlayerId) {
        let version = self
            .players
            .get(id)
            .map(|placed| placed.social.market_version());
        let desk = self.market.desks.get_mut(&id);
        if let Some(Asked::Offer(paying) | Asked::Buy(paying) | Asked::Deal(paying)) =
            desk.and_then(|desk| desk.asked.as_mut())
        {
            paying.is_paying = true;
            paying.seen = version.unwrap_or(paying.seen);
        }
    }

    /// Apply phase: the player `id` leaves the instance. What the market carries out for it goes on.
    pub(super) fn market_left(&mut self, id: PlayerId) {
        self.market.desks.remove(&id);
    }

    /// Tells the market of the stalls that opened, changed or closed; what its queue does not take waits.
    fn tell_signs(&mut self) {
        if self.market.signs.is_empty() {
            return;
        }
        let Some(ports) = self.session.transfers.social() else {
            self.market.signs.clear();
            return;
        };
        let alive = Alive::of(&self.market.life);
        self.market.signs.retain(|_, (by, stall)| {
            let (stall, alive) = (stall.clone(), alive.clone());
            let shows = MarketCommand::ShowStall { stall, alive };
            !ports.market.send(*by, shows)
        });
    }
}

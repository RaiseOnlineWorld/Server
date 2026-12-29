//! The merchants in an instance (Phase 6 Task 16b): the market's owner is played by the test, which reads
//! what the instance asks of it and answers with payments, projections, refusals and the published
//! merchants; the viewer's client looks, buys, hires and takes entries out of its box over the wire. The marketplace is in
//! `marketplace.rs`.
//! The owner itself is proven in the `social` binary.

use std::collections::BTreeMap;
use std::sync::Mutex;

use jiff::{SignedDuration, Timestamp};
use ro_db::market::{
    ClaimContent, ClaimId, ClaimReason, ClaimRow, Destination, ListingId, ListingKind, ListingRow,
    MarketChange, Sold, StallRow,
};
use ro_db::{CharacterItem, MARKET_ESCROW_CONTAINER};
use ro_game::item::{Counterpart, EconomyReason, NewItem, Receive};
use ro_game::social::market::{
    Merchant, MerchantKey, MerchantKind, MerchantLine, Merchants, Shelf, Spot,
};
use ro_game::social::{
    ActorPorts, AskId, Asker, CharacterSide, Handing, MarketCommand, PaymentEnd, Port, Projection,
    Receipt, SocialChange, SocialDelivery, SocialInput, SocialPayment, SocialRefusal, SocialUpdate,
    Ticket,
};
use ro_game::stall::StallRpc;
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelRules, TransferPort,
    TransferRequest,
};
use ro_net_ue::replication::{read_content_block_header, read_new_actor};
use ro_protocol::FString;
use ro_protocol::enums::{EAuctionHouseErrorCode as Code, EPazarOpType, MerchantState};
use ro_protocol::rep::ReplicatedClass;
use ro_protocol::rpcs::{merchant_proxy_c as hired, merchant_proxy_lite_c as lite};
use ro_protocol::udp::{MerchantProxyCRep, MerchantProxyLiteCRep};
use ro_util::CharacterId;
use tokio::sync::watch;

use super::stall::goods;
use super::*;

/// 5 m from the viewer.
const STAND: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z);
/// Who hired the merchant; not in the game.
pub(super) const OWNER: CharacterId = CharacterId(77);
pub(super) const HIRED: MerchantKey = MerchantKey {
    owner: OWNER,
    kind: MerchantKind::Hired,
};
pub(super) const ORDERS: MerchantKey = MerchantKey {
    owner: OWNER,
    kind: MerchantKind::Orders,
};
pub(super) const POTION_LINE: ListingId = ListingId(501);
pub(super) const SWORD_LINE: ListingId = ListingId(502);

/// What the instance asked of the market, whether its queue is full, and the number of the last request.
#[derive(Debug, Default)]
struct Asks(
    Mutex<Vec<(Asker, MarketCommand)>>,
    Mutex<bool>,
    Mutex<Option<AskId>>,
);

impl Port<MarketCommand> for Asks {
    fn send(&self, by: Asker, command: MarketCommand) -> bool {
        if *self.1.lock().unwrap() {
            return false;
        }
        self.0.lock().unwrap().push((by, command));
        true
    }

    fn send_asked(&self, by: Asker, command: MarketCommand, ask: AskId) -> bool {
        let is_taken = self.send(by, command);
        if is_taken {
            *self.2.lock().unwrap() = Some(ask);
        }
        is_taken
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

/// The clans, which nobody asks here.
#[derive(Debug)]
struct NoClans;

impl Port<ro_game::social::ClanCommand> for NoClans {
    fn send(&self, _by: Asker, _command: ro_game::social::ClanCommand) -> bool {
        false
    }

    fn entered(&self, _by: Asker) -> bool {
        true
    }
}

impl ro_game::social::ShowPort for NoClans {
    fn show(&self, _shown: ro_game::social::ShownItem) -> bool {
        false
    }
}

#[derive(Debug)]
struct Ports(ActorPorts);

impl TransferPort for Ports {
    fn serves(&self, _zone: ZoneId) -> bool {
        false
    }

    fn request(&self, _request: TransferRequest) {}

    fn social(&self) -> Option<&ActorPorts> {
        Some(&self.0)
    }
}

/// The viewer in an instance with a market.
pub(super) struct Fair {
    pub(super) t: Trade,
    asks: Arc<Asks>,
    published: watch::Sender<Merchants>,
    version: u64,
    own: Shelf,
    /// The ends of the payments, which nobody reads here.
    ends: Vec<mpsc::UnboundedReceiver<PaymentEnd>>,
}

pub(super) fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

fn stall_of(owner: CharacterId, channel: u16) -> StallRow {
    StallRow {
        owner,
        zone_id: common::DORION,
        channel,
        position: STAND.round().as_ivec3(),
        yaw: 90.0,
        title: String::new(),
        name: "Seller".to_owned(),
        race: 12,
        opened_at: at(0),
        closes_at: at(8 * 3_600),
    }
}

/// `left` potions for 3 each and, while `has_sword`, a sword for 90.
pub(super) fn merchant(channel: u16, left: u32, has_sword: bool) -> Merchant {
    let mut lines = Vec::new();
    if left > 0 {
        lines.push(MerchantLine {
            listing: Some(POTION_LINE),
            item: potions(31, left),
            price: 3,
        });
    }
    if has_sword {
        lines.push(MerchantLine {
            listing: Some(SWORD_LINE),
            item: sword(32),
            price: 90,
        });
    }
    Merchant {
        key: HIRED,
        spot: Spot {
            zone: ZoneId(common::DORION),
            channel,
            position: STAND.round().as_ivec3(),
            yaw: 90.0,
            name: "Seller".to_owned(),
            race: 12,
        },
        is_buying: false,
        since: at(0),
        lines,
    }
}

pub(super) fn row(
    owner: CharacterId,
    kind: ListingKind,
    item: ItemId,
    pieces: i32,
    price: i64,
) -> ListingRow {
    let goods = CharacterItem {
        container: MARKET_ESCROW_CONTAINER.0,
        slot_number: 0,
        amount: pieces,
        ..ItemInstance::plain(ItemSerial(12), item, 1, 100)
            .to_row()
            .map(|row| CharacterItem {
                serial: 12,
                item_id: row.item_id,
                container: 0,
                slot_number: 0,
                amount: row.amount,
                duration: row.duration,
                remaining_rental_time: row.remaining_rental_time,
                expires_at: row.expires_at,
                item_flag: row.item_flag,
                is_test_shop_item: row.is_test_shop_item,
                runes: row.runes,
            })
            .unwrap()
    };
    let is_sale = kind == ListingKind::Sale;
    ListingRow {
        id: ListingId(900),
        owner,
        kind,
        in_stall: true,
        item_id: item.0,
        unit_price: price,
        amount_left: pieces,
        escrow_gold: if is_sale {
            0
        } else {
            price * i64::from(pieces)
        },
        item: is_sale.then_some(goods),
        listed_at: at(0),
        expires_at: Some(at(8 * 3_600)),
    }
}

pub(super) async fn fair() -> Fair {
    fair_with(ro_game::social::market::MarketRules::default()).await
}

/// [`fair`] whose market has `rules`.
pub(super) async fn fair_with(rules: ro_game::social::market::MarketRules) -> Fair {
    let asks = Arc::new(Asks::default());
    let (published, merchants) = watch::channel(Merchants::default());
    let ports = ActorPorts {
        clan: Arc::new(NoClans),
        shows: Arc::new(NoClans),
        market: asks.clone(),
        merchants,
        rules,
    };
    let t = beside_a_partner_with(move |deps| {
        deps.session.transfers = Arc::new(Ports(ports));
    })
    .await;
    Fair {
        t,
        asks,
        published,
        version: 0,
        own: Shelf::default(),
        ends: Vec::new(),
    }
}

/// The viewer looks at a merchant with 10 potions and a sword; it has 500 gold.
pub(super) async fn before_a_merchant() -> Fair {
    let mut f = fair().await;
    f.t.set_items(f.t.h.viewer, &[(inv(0), potions(11, 40))], 500);
    f.publish(&[merchant(1, 10, true)]);
    f.look();
    f
}

impl Fair {
    pub(super) fn publish(&mut self, merchants: &[Merchant]) {
        let all: BTreeMap<_, _> = merchants
            .iter()
            .map(|m| (m.key, Arc::new(m.clone())))
            .collect();
        self.published.send_replace(Arc::new(all));
        self.t.h.update();
    }

    /// What was asked of the market since the last look; the signs of stalls apart ([`Self::signs`]).
    pub(super) fn asked(&self) -> Vec<MarketCommand> {
        let is_sign =
            |ask: &mut (Asker, MarketCommand)| !matches!(ask.1, MarketCommand::ShowStall { .. });
        let mut asks = self.asks.0.lock().unwrap();
        asks.extract_if(.., is_sign)
            .map(|(_, command)| command)
            .collect()
    }

    /// The stalls the market was told of since the last look, as their lines; `None`: closed.
    pub(super) fn signs(&self) -> Vec<Option<Vec<(u32, i64)>>> {
        let asks = std::mem::take(&mut *self.asks.0.lock().unwrap());
        let lines = |stall: Box<Merchant>| {
            let line = |line: &MerchantLine| (line.item.amount, line.price);
            stall.lines.iter().map(line).collect()
        };
        asks.into_iter()
            .filter_map(|(_, command)| match command {
                MarketCommand::ShowStall { stall, .. } => Some(stall.map(lines)),
                _ => None,
            })
            .collect()
    }

    /// The queue of the market is full, or takes again.
    pub(super) fn is_full(&self, is_full: bool) {
        *self.asks.1.lock().unwrap() = is_full;
    }

    fn give(&mut self, input: SocialInput) {
        let to = Asker {
            character: self.t.h.character,
            admission: self.t.h.admission,
        };
        let delivery = SocialDelivery { to, input };
        self.t.h.input(InstanceInput::Social(Box::new(delivery)));
        self.t.h.ack();
    }

    /// The market tells the viewer what it has now.
    pub(super) fn tell(&mut self, edit: impl FnOnce(&mut Shelf)) {
        edit(&mut self.own);
        self.version += 1;
        let (lost, _) = mpsc::unbounded_channel();
        let receipt = Receipt::new(self.t.h.character, lost);
        let update = SocialUpdate::Market(Arc::new(self.own.clone()));
        let projection = Projection::new(self.version, update, receipt);
        self.give(SocialInput::Update(projection));
    }

    /// The market refuses the last request the viewer sent.
    pub(super) fn refuse(&mut self, reason: SocialRefusal) {
        let ask = self.last_ask();
        self.give(SocialInput::MarketRefused(reason, ask));
    }

    /// The market refuses the request `ask` of the viewer, which may have ended by now.
    pub(super) fn refuse_ask(&mut self, reason: SocialRefusal, ask: Option<AskId>) {
        self.give(SocialInput::MarketRefused(reason, ask));
    }

    /// The number of the last request the viewer sent.
    pub(super) fn last_ask(&self) -> Option<AskId> {
        *self.asks.2.lock().unwrap()
    }

    /// The market asks for the viewer's side of a purchase of `count` pieces of `item` for `total`.
    fn pay(&mut self, listing: ListingId, item: ItemInstance, count: u32, total: i64) {
        let side = CharacterSide {
            gold_delta: -total,
            give: Handing::Nothing,
            receive: vec![Receive::New(NewItem {
                amount: count,
                ..NewItem::from(item)
            })],
            reason: EconomyReason::MarketPurchase,
            counterpart: Counterpart::Market(Some(listing.0)),
        };
        let change = SocialChange::Market(MarketChange::Buy {
            listing,
            unit_price: total / i64::from(count),
            amount: i32::try_from(count).unwrap(),
            tax: 1,
            to: Destination::Bag,
            reasons: ro_game::item::EconomyReason::sale_reasons().unwrap(),
        });
        self.pays(side, change);
    }

    /// The market asks for `side` of the viewer.
    pub(super) fn pays(&mut self, side: CharacterSide, change: SocialChange) {
        let (ticket, end) = Ticket::alone();
        self.ends.push(end);
        self.give(SocialInput::Pay(Box::new(SocialPayment {
            side,
            change,
            ticket,
        })));
    }

    /// The writer commits the viewer's payment.
    pub(super) fn commits(&mut self) {
        let mut jobs = std::iter::from_fn(|| self.t.jobs.try_recv().ok());
        let job = jobs
            .find_map(|job| match job {
                PersistJob::Social(job) => Some(job),
                _ => None,
            })
            .expect("a payment is being written");
        job.done.send(Ok(())).unwrap();
        self.t.h.ack();
    }

    fn look(&mut self) {
        let actor = self.t.h.instance.merchant_ref(HIRED);
        self.t.rpc(&pawn::GetPazarOflineServerParams {
            target_pazar_player: Some(actor.expect("vacuum guard: it stands")),
        });
    }

    pub(super) fn buy(&mut self, line: i32, count: i32) {
        self.t.rpc(&pawn::ServerPazarSatinAlNativeParams {
            slot: Some(line),
            adet: Some(count),
        });
    }

    /// The pieces of every list of a hired merchant since `mark`.
    fn lists(&self, mark: usize) -> Vec<Vec<i32>> {
        let shown = self.t.calls::<pawn::SetPazarPlayerClinetParams>(mark);
        assert!(shown.iter().all(|list| list.is_offline_pazar));
        let pieces = |list: &pawn::SetPazarPlayerClinetParams| {
            let lines = list.target_pazar_itemler.iter().flatten();
            lines.map(|line| line.items.amount).collect()
        };
        shown.iter().map(pieces).collect()
    }

    pub(super) fn failures(&self, mark: usize) -> Vec<Option<u8>> {
        self.t
            .calls::<pawn::ClinetPazarSatinAlNativeFailedParams>(mark)
            .iter()
            .map(|call| call.error_ne)
            .collect()
    }
}

/// `a_purchase_at_a_merchant_lands_in_the_bag`: the record names the line, the item is the one in the bag,
/// and the list that follows has the rest.
// covers: rpc:ModularPlayerCharacter_C.GetPazarOflineServer rpc:ModularPlayerCharacter_C.SetPazarPlayerClinet
// covers: rpc:ModularPlayerCharacter_C.ServerPazarSatinAlNative rpc:ModularPlayerCharacter_C.ClinetPazarSatinAlNativeSuccesItem
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_purchase_at_a_hired_merchant_lands_in_the_bag() {
    let mut f = before_a_merchant().await;
    assert_eq!(f.lists(0), [[10, 1]]);
    let mark = f.t.mark();
    f.buy(0, 4);
    assert_eq!(
        f.asked(),
        [MarketCommand::Buy {
            listing: POTION_LINE,
            count: 4,
            unit_price: 3
        }]
    );
    // One at a time.
    f.buy(1, 1);
    assert_eq!(f.failures(mark), [Some(u8::from(Code::UpdatePazar))]);
    assert!(f.asked().is_empty());

    f.pay(POTION_LINE, potions(31, 10), 4, 12);
    // The merchant may be seen with less before the buyer's side is carried out: told afterwards, or the
    // client would take the four off twice.
    f.publish(&[merchant(1, 6, true)]);
    assert!(f.lists(mark).is_empty());
    f.commits();
    f.tell(|_| {});
    let bought =
        f.t.calls::<pawn::ClinetPazarSatinAlNativeSuccesItemParams>(mark);
    assert_eq!(bought.len(), 1);
    // Line 0: the engine sends no zero.
    assert_eq!((bought[0].slot, bought[0].adet), (None, Some(4)));
    assert_eq!(f.t.viewer().inventory.get(inv(0)).unwrap().amount, 44);
    assert_eq!(f.t.viewer().gold, Gold(488));
    assert_eq!(f.lists(mark), [[6, 1]]);
}

// covers: rpc:ModularPlayerCharacter_C.ClinetPazarSatinAlNativeFailed
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_refused_purchase_names_its_reason_and_the_next_may_come() {
    let mut f = before_a_merchant().await;
    for (reason, code) in [
        (SocialRefusal::NotEnoughGold, Code::InsufficientBalance),
        (SocialRefusal::NoListing, Code::ItemAlreadySolid),
        (SocialRefusal::TooFewLeft, Code::ItemAmountInsufficient),
        (SocialRefusal::PriceChanged, Code::ItemPriceIncorrect),
        (SocialRefusal::Busy, Code::UpdatePazar),
    ] {
        let mark = f.t.mark();
        f.buy(1, 1);
        assert_eq!(f.asked().len(), 1, "{reason}");
        // The clans refused something else: their refusal is no word of the market.
        f.give(SocialInput::Refused(SocialRefusal::NoClan));
        assert!(f.failures(mark).is_empty());
        f.refuse(reason);
        assert_eq!(f.failures(mark), [Some(u8::from(code))], "{reason}");
    }
    // What the client may not ask for never gets to the market.
    let mark = f.t.mark();
    for (line, count) in [(0, 11), (0, 0), (0, -1), (2, 1), (-1, 1)] {
        f.buy(line, count);
    }
    assert_eq!(f.failures(mark).len(), 5);
    assert!(f.asked().is_empty());
    // A full queue is no silence.
    f.is_full(true);
    let mark = f.t.mark();
    f.buy(1, 1);
    assert_eq!(f.failures(mark), [Some(u8::from(Code::UpdatePazar))]);
}

/// Somebody else buys: the lines keep their places. The view ends with the merchant and with the distance.
// covers: rpc:ModularPlayerCharacter_C.PazarItemlerBittiSatinAlan
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_viewer_follows_the_merchant() {
    let mut f = before_a_merchant().await;
    let mark = f.t.mark();
    f.publish(&[merchant(1, 0, true)]);
    assert_eq!(f.lists(mark), [[0, 1]], "the sword is still line 1");
    f.buy(0, 1);
    assert_eq!(f.failures(mark), [Some(u8::from(Code::ItemAlreadySolid))]);
    f.buy(1, 1);
    let bought = MarketCommand::Buy {
        listing: SWORD_LINE,
        count: 1,
        unit_price: 90,
    };
    assert_eq!(f.asked(), [bought]);
    f.refuse(SocialRefusal::NoListing);

    let ends = |f: &Fair, mark| {
        f.t.calls::<pawn::PazarItemlerBittiSatinAlanParams>(mark)
            .len()
    };
    let mark = f.t.mark();
    f.publish(&[]);
    assert_eq!(ends(&f, mark), 1);
    f.buy(1, 1);
    assert!(f.asked().is_empty(), "nobody is looked at any more");

    f.publish(&[merchant(1, 10, true)]);
    f.look();
    let mark = f.t.mark();
    f.t.h
        .move_to(f.t.h.viewer, VIEWER - Vec3::new(1_000.0, 0.0, 0.0));
    f.t.h.ack();
    assert_eq!(ends(&f, mark), 1, "15 m away");
    f.look();
    assert!(f.lists(mark).is_empty(), "too far to look");
}

/// The properties of the open `opened` of a figure.
fn opened_state<R: ReplicatedClass>(opened: &ue_client::Delivered) -> R {
    let mut r = opened.data.reader();
    read_new_actor(&mut r, true, &mut ue_client::AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut ue_client::AnyRefs).unwrap();
    let payload = ue_client::take(&mut r, header.payload_bits);
    R::read_props(&mut payload.reader(), &mut ue_client::AnyRefs)
        .unwrap()
        .values
}

/// `offline_stall_returns_to_its_channel`: on its own channel, on channel 1 while that one is closed, in no
/// other zone. The figure of orders carries what the captured
/// ones carry.
// covers: rpc:MerchantProxyLite_C.UpdatePazarPreview
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_figure_stands_on_its_channel() {
    let mut f = fair().await;
    let channels = |numbers: &[u16], generation| {
        let entry = |number: &u16| {
            let key = ChannelKey::new(ZoneId(common::DORION), ChannelNo::new(*number).unwrap());
            ChannelEntry::new(key, "Dorion", ChannelRules::default()).unwrap()
        };
        InstanceInput::ChannelList(ChannelListUpdate {
            generation,
            list: numbers.iter().map(entry).collect(),
        })
    };
    let orders = |channel, left, has_sword| Merchant {
        key: ORDERS,
        ..merchant(channel, left, has_sword)
    };
    let mut elsewhere = orders(1, 10, true);
    elsewhere.spot.zone.0 += 1;
    f.publish(&[elsewhere]);
    assert_eq!(f.t.h.instance.merchant_ref(ORDERS), None);
    f.t.h.input(channels(&[1, 2], 1));
    f.publish(&[orders(2, 10, true)]);
    assert_eq!(
        f.t.h.instance.merchant_ref(ORDERS),
        None,
        "channel 2 has it"
    );
    f.t.h.input(channels(&[1], 2));
    f.t.h.update();
    let actor =
        f.t.h
            .instance
            .merchant_ref(ORDERS)
            .expect("channel 1 has it");

    let guid = ro_net_ue::NetGuid(actor.net_guid);
    let rep: MerchantProxyLiteCRep = opened_state(&f.t.h.client.delivered[f.t.h.opens_of(guid)[0]]);
    assert_eq!(rep.player_id.value(), Some(&77));
    // Its owner does not play here.
    assert_eq!(rep.instigator.value(), Some(&ObjectRef::new(0)));
    assert_eq!(rep.player_name.value(), Some(&FString::new("Seller")));
    assert_eq!(rep.pazar_type.value(), Some(&EPazarOpType::SellPazar));
    let prices: Vec<_> = rep
        .pazar_preview_item
        .value()
        .unwrap()
        .iter()
        .map(|goods| (goods.item_id, goods.gold))
        .collect();
    assert_eq!(prices, [(POTION.0, 3), (SWORD.0, 90)]);

    // Fewer kinds of goods: who sees it hears so on its channel.
    let channel = f.t.h.channel_of(guid);
    let mark = f.t.mark();
    f.publish(&[orders(2, 0, true)]);
    let news: Vec<_> = f.t.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MERCHANT_PROXY_LITE_C))
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, params) if name == lite::UpdatePazarPreviewParams::NAME => {
                Some(ue_client::decode::<lite::UpdatePazarPreviewParams>(&params))
            }
            _ => None,
        })
        .collect();
    assert_eq!(news.len(), 1);
    assert_eq!(news[0].new_pazar_preview.as_ref().unwrap().len(), 1);

    // One whose owner plays here names its pawn, as recorded.
    let owner = f.t.h.character;
    let mut own = orders(1, 10, true);
    own.key.owner = owner;
    let key = own.key;
    f.publish(&[orders(2, 0, true), own]);
    // The market's news is read at the end of a tick, after that tick's interest pass: a figure that stands
    // up after the window's interest update opens at the next one (p6-fix9: one more update opened it).
    f.t.h.update();
    let actor = f.t.h.instance.merchant_ref(key).unwrap();
    let guid = ro_net_ue::NetGuid(actor.net_guid);
    let opened = f.t.h.opens_of(guid)[0];
    let rep: MerchantProxyLiteCRep = opened_state(&f.t.h.client.delivered[opened]);
    assert_eq!(rep.instigator.value(), Some(&f.t.viewer_pawn()));

    // Its own channel opens again.
    let mark = f.t.mark();
    f.t.h.input(channels(&[1, 2], 3));
    f.t.h.update();
    assert_eq!(f.t.h.instance.merchant_ref(ORDERS), None);
    assert_eq!(f.t.h.closes_since(channel, mark.saturating_sub(1)).len(), 1);
}

/// `a_hired_merchant_opens_as_merchant_proxy`: its own class, which the click of the client asks for, with the
/// goods in the open; what changes later comes as its own call.
// covers: rpc:MerchantProxy_C.MultiCastPazarPreview
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_hired_merchant_opens_as_merchant_proxy() {
    let mut f = fair().await;
    f.publish(&[merchant(1, 10, true)]);
    let actor = f.t.h.instance.merchant_ref(HIRED).expect("it stands");
    let guid = ro_net_ue::NetGuid(actor.net_guid);
    let rep: MerchantProxyCRep = opened_state(&f.t.h.client.delivered[f.t.h.opens_of(guid)[0]]);
    assert_eq!(rep.spawn_s_sid.value(), Some(&8032));
    assert_eq!(rep.instigator.value(), Some(&ObjectRef::new(guid.0)));
    assert_eq!(rep.pazar_preview_item.value().unwrap().len(), 2);

    let channel = f.t.h.channel_of(guid);
    let mark = f.t.mark();
    f.publish(&[merchant(1, 0, true)]);
    let items: Vec<_> = f.t.h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MERCHANT_PROXY_C))
        .collect();
    let [ue_client::Item::Rpc(name, params)] = &items[..] else {
        panic!("the goods are told by the call alone: {}", items.len());
    };
    assert_eq!(*name, hired::MultiCastPazarPreviewParams::NAME);
    let news = ue_client::decode::<hired::MultiCastPazarPreviewParams>(params);
    assert_eq!(news.pazar_preview_item.unwrap().len(), 1);
}

/// The client hires one: everything goes to the market as the bag holds it, and nothing is held here.
// covers: rpc:ModularPlayerCharacter_C.ServerPazarKurNativeV2 rpc:ModularPlayerCharacter_C.PazarKurmaFailed rpc:ModularPlayerCharacter_C.PazatKurmaInvYenileme
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn hiring_a_merchant_asks_the_market() {
    let mut f = fair().await;
    f.t.h
        .move_to(f.t.partner, VIEWER + Vec3::new(900.0, 0.0, 0.0));
    let hire = pawn::ServerPazarKurNativeV2Params {
        is_offline: true,
        new_pazar_itemler: Some(vec![
            goods(POTION, 0, 0, 30, "7"),
            goods(SWORD, 12, 1, 1, "90"),
        ]),
    };
    let mark = f.t.mark();
    f.t.rpc(&hire);
    let asked = f.asked();
    let [MarketCommand::Open(new)] = &asked[..] else {
        panic!("not asked: {asked:?}");
    };
    let lines = vec![(potions(11, 40), 30, 7), (sword(12), 1, 90)];
    assert_eq!(new.goods, lines);
    let spot = &new.spot;
    assert_eq!((spot.zone, spot.channel), (ZoneId(common::DORION), 1));
    assert_eq!(spot.position, f.t.viewer().unit.position.round().as_ivec3());
    // No premium: 8 hours (PN 14.0.0).
    assert_eq!(new.lasts, SignedDuration::from_hours(8));
    // A second one while the first is asked for.
    f.t.rpc(&hire);
    assert!(f.asked().is_empty());
    assert_eq!(f.t.calls::<pawn::PazarKurmaFailedParams>(mark).len(), 1);

    let mark = f.t.mark();
    f.refuse(SocialRefusal::BoxFull);
    assert_eq!(f.t.calls::<pawn::PazarKurmaFailedParams>(mark).len(), 1);
    f.t.rpc(&hire);
    assert_eq!(f.asked().len(), 1, "it may be asked for again");
    let mark = f.t.mark();
    let owner = f.t.h.character;
    f.tell(|own| {
        own.stall = Some(stall_of(owner, 1));
        let line = row(owner, ListingKind::Sale, SWORD, 1, 90);
        own.listings.insert(line.id, line);
    });
    assert_eq!(
        f.t.calls::<pawn::PazatKurmaInvYenilemeParams>(mark).len(),
        1
    );
    // Its owner is free to go: no state of a merchant.
    let state = f.t.viewer().activity.merchant;
    assert_eq!(state, MerchantState::MerchantStateNone);
    f.t.rpc(&hire);
    assert!(f.asked().is_empty(), "one at a time");
}

/// Sent away by its owner, wherever that stands; without one there is nothing to send away. Who no longer
/// looks at a merchant buys nothing there.
// covers: rpc:SocialSystemComponent_C.ServerOflinePazarClose rpc:ModularPlayerCharacter_C.CloseMerhantBakan
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_merchant_is_sent_away_and_a_view_ends() {
    let mut f = before_a_merchant().await;
    let owner = f.t.h.character;
    let viewer = f.t.h.viewer;
    let dismiss = |f: &mut Fair| {
        // The wire side of the call is `udp_join::stall`'s.
        f.t.h.instance.stall_rpc(viewer, StallRpc::Dismiss);
        f.t.h.ack();
        f.asked()
    };
    assert!(dismiss(&mut f).is_empty());
    f.tell(|own| {
        own.stall = Some(stall_of(owner, 1));
        let line = row(owner, ListingKind::Sale, SWORD, 1, 90);
        own.listings.insert(line.id, line);
    });
    assert_eq!(dismiss(&mut f), [MarketCommand::Dismiss]);
    // Its end is on the way: a second word would only be refused, and the refusal taken for another one's.
    assert!(dismiss(&mut f).is_empty());

    f.t.rpc(&pawn::CloseMerhantBakanParams {});
    let mark = f.t.mark();
    f.buy(1, 1);
    assert!(f.asked().is_empty());
    assert_eq!(f.failures(mark), [Some(u8::from(Code::ItemNotFound))]);
}

/// A box with more entries than one list holds: the next part comes once the first is taken.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_very_full_box_comes_in_parts() {
    let mut f = fair().await;
    let part = i64::try_from(ro_game::stall::my_orders::BOX_LINES_MAX).unwrap();
    f.tell(|own| {
        for id in 1..=part + 2 {
            let claim = ClaimRow {
                id: ClaimId(id),
                owner: CharacterId(1),
                reason: ClaimReason::Cancelled,
                content: ClaimContent::Gold { gold: id, tax: 0 },
                listing: None,
                sold: None,
                created_at: at(5),
            };
            own.claims.insert(claim.id, claim);
        }
    });
    let lists = |f: &Fair, mark| -> Vec<usize> {
        let lists =
            f.t.calls::<pawn::ClientNativeOfflineShopInventortyParams>(mark);
        let length = |list: &pawn::ClientNativeOfflineShopInventortyParams| {
            list.inventory_list.as_ref().unwrap().len()
        };
        lists.iter().map(length).collect()
    };
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerGetofflineinventoryParams {});
    assert_eq!(lists(&f, mark), [usize::try_from(part).unwrap()]);
    let first =
        f.t.calls::<pawn::ClientNativeOfflineShopInventortyParams>(mark);
    let last = first[0]
        .inventory_list
        .as_ref()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    // All but the last went another way (their time was over); the last is taken.
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerGetOfflineInventorySlotItemParams {
        npc: None,
        itemslot: Some(last.ivn_item.slot_number),
        item_id: Some(last.ivn_item.item_num),
        amount: Some(last.ivn_item.amount),
        is_action_house: true,
    });
    assert_eq!(f.asked().len(), 1);
    f.tell(|own| own.claims.retain(|id, _| id.0 > part));
    assert_eq!(lists(&f, mark), [2]);
}

/// The box: its list, "take all" one entry after the other, a refusal that keeps the rest going.
// covers: rpc:ModularPlayerCharacter_C.ServerGetofflineinventory rpc:ModularPlayerCharacter_C.ClientNativeOfflineShopInventorty
// covers: rpc:ModularPlayerCharacter_C.ServerGetOfflineInventorySlotItem rpc:ModularPlayerCharacter_C.ClientNativeNewOfflineShopItem
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_box_is_taken_entry_by_entry() {
    let mut f = fair().await;
    let entry = |id, gold, sold| ClaimRow {
        id: ClaimId(id),
        owner: CharacterId(1),
        reason: ClaimReason::Sold,
        content: ClaimContent::Gold { gold, tax: 1 },
        listing: None,
        sold,
        created_at: at(5),
    };
    let sold = Sold {
        item_id: SWORD.0,
        amount: 1,
        partner: "Buyer".to_owned(),
    };
    f.tell(|own| {
        for claim in [
            entry(41, 87, Some(sold)),
            entry(42, 50, None),
            entry(43, 60, None),
        ] {
            own.claims.insert(claim.id, claim);
        }
    });
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerGetofflineinventoryParams {});
    let lists =
        f.t.calls::<pawn::ClientNativeOfflineShopInventortyParams>(mark);
    let list = lists[0].inventory_list.as_ref().unwrap();
    assert_eq!((lists.len(), list.len()), (1, 3));
    assert_eq!((list[0].shop_type, list[1].shop_type), (1, 0));
    assert_eq!(
        lists[0].offline_zone_id, None,
        "no merchant: a zero is not sent"
    );

    let take = |place: usize, amount: i32| pawn::ServerGetOfflineInventorySlotItemParams {
        npc: None,
        itemslot: Some(i32::try_from(place).unwrap()),
        item_id: Some(list[place].ivn_item.item_num),
        amount: Some(amount),
        is_action_house: true,
    };
    // The flag of the marketplace's window opens the box to nobody who is dead.
    let viewer = f.t.h.viewer;
    let alive = f.t.viewer().activity.posture;
    f.t.h.instance.player_mut(viewer).unwrap().activity.posture = PlayerResHpType::PlayerUserDead;
    f.t.rpc(&take(1, 50));
    assert!(f.asked().is_empty());
    f.t.h.instance.player_mut(viewer).unwrap().activity.posture = alive;
    // Not what was shown, and a place that is none.
    f.t.rpc(&take(1, 51));
    f.t.rpc(&pawn::ServerGetOfflineInventorySlotItemParams {
        itemslot: Some(3),
        ..take(1, 50)
    });
    assert!(f.asked().is_empty());

    let collect = |id| MarketCommand::Collect { claim: ClaimId(id) };
    let mark = f.t.mark();
    // K357 (5), P9-429: the box is taken from anywhere, without an NPC and whatever the client's flag says.
    f.t.rpc(&pawn::ServerGetOfflineInventorySlotItemParams {
        is_action_house: false,
        ..take(0, 1)
    });
    f.t.rpc(&take(1, 50));
    f.t.rpc(&take(1, 50));
    f.t.rpc(&take(2, 60));
    assert_eq!(f.asked(), [collect(41)], "the others wait");
    f.tell(|own| {
        own.claims.remove(&ClaimId(41));
    });
    let taken =
        f.t.calls::<pawn::ClientNativeNewOfflineShopItemParams>(mark);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].new_item.as_ref().unwrap().item_num, SWORD.0);
    assert_eq!(f.asked(), [collect(42)]);
    // It does not fit; the next one is asked for all the same, and the entry stays.
    f.refuse(SocialRefusal::GoldCap);
    assert_eq!(f.asked(), [collect(43)]);
    f.tell(|own| {
        own.claims.remove(&ClaimId(43));
    });
    assert!(f.asked().is_empty());
    let taken =
        f.t.calls::<pawn::ClientNativeNewOfflineShopItemParams>(mark);
    let places: Vec<_> = taken.iter().map(|call| call.slot_number).collect();
    // Place 0 is a zero, which the engine does not send.
    assert_eq!(places, [None, Some(2)]);
}

//! The marketplace's window in an instance (Phase 6 Task 17), with the market's owner played by the test as in
//! `merchant.rs`. What an order is and becomes is proven in the `social` binary, the lists of everybody's
//! orders in `ro-social`.

use jiff::Timestamp;
use ro_db::AccountPremium;
use ro_db::market::{BoxEntry, Destination, ListingId, ListingKind, ListingRow, MarketChange};
use ro_game::item::{Counterpart, EconomyReason};
use ro_game::premium::Premiums;
use ro_game::social::market::{Merchant, NewLines};
use ro_game::social::{CharacterSide, Handing, MarketCommand, SocialChange, SocialRefusal};
use ro_game::stall::StallRpc;
use ro_game::stall::wire::{BALANCE_SHORT_TEXT, DEAL_DONE_TEXT};
use ro_protocol::enums::{
    EAuctionHouseErrorCode as Code, EGoldLossType, ELogWindowTypeGroup, EPazarOpType,
    EPlayerStateMessageType, MerchantState, ServerEconomyReason,
};
use ro_protocol::structs::{InventorySlotInfo, PazarSlotInfo};
use ro_util::CharacterId;

use super::merchant::{
    Fair, HIRED, ORDERS, OWNER, POTION_LINE, SWORD_LINE, at, fair, fair_with, merchant, row,
};
use super::stall::goods;
use super::*;

/// The viewer at a free place, of level 40.
pub(super) async fn at_the_market() -> Fair {
    let mut f = fair().await;
    f.t.h
        .move_to(f.t.partner, VIEWER + Vec3::new(900.0, 0.0, 0.0));
    let viewer = f.t.h.viewer;
    f.t.h.instance.player_mut(viewer).unwrap().level = 40;
    f
}

/// Orders of somebody: 10 potions for 3 each and a sword for 90, on sale or wanted.
fn orders(is_buying: bool) -> Merchant {
    Merchant {
        key: ORDERS,
        is_buying,
        ..merchant(1, 10, true)
    }
}

fn own_order(owner: CharacterId, kind: ListingKind) -> ListingRow {
    ListingRow {
        in_stall: false,
        ..row(owner, kind, SWORD, 1, 90)
    }
}

/// The entry of a list, as the client sends it back.
fn entry(listing: ListingId, item: ItemId, price: &str) -> Option<PazarSlotInfo> {
    Some(goods(item, listing.0, 0, 1, price))
}

impl Fair {
    fn premium(&mut self, kind: i16) {
        let now = self.t.h.clock.unix_millis() / 1_000;
        let premium = AccountPremium {
            premium_type: kind,
            active_server: 0,
            expires_at: Timestamp::from_second(now + 86_400).unwrap(),
            is_active: true,
        };
        let viewer = self.t.h.viewer;
        let player = self.t.h.instance.player_mut(viewer).unwrap();
        player.premiums = Premiums::from_stored(
            &[premium],
            now,
            ro_game::server_number::ServerNumber::DEVELOPMENT,
        );
    }

    pub(super) fn sells(&mut self, wares: Vec<PazarSlotInfo>) {
        self.t.rpc(&pawn::ServerPazarKurNativeParams {
            is_offline: false,
            new_pazar_itemler: Some(wares),
        });
    }

    fn orders_goods(&mut self, wares: Vec<PazarSlotInfo>) {
        self.t.rpc(&pawn::ServerBuyPazarKurNativeParams {
            new_pazar_itemler: Some(wares),
        });
    }

    fn buys(&mut self, listing: ListingId, count: i32, price: &str) {
        self.t.rpc(&pawn::AuctionHouseBuyItemsParams {
            seller_id: Some(i32::try_from(OWNER.0).unwrap()),
            adet: Some(count),
            item_to_buy: entry(listing, POTION, price),
        });
    }

    fn gives(&mut self, count: i32, price: &str) {
        self.t.rpc(&pawn::AuctionHouseGiveItemsParams {
            requester_id: Some(i32::try_from(OWNER.0).unwrap()),
            adet: Some(count),
            item_to_sell: entry(POTION_LINE, POTION, price),
        });
    }

    pub(super) fn open_failed(&self, mark: usize) -> usize {
        self.t.calls::<pawn::PazarKurmaFailedParams>(mark).len()
    }

    /// The lists of own orders since `mark`: their kind and the listing of every entry.
    fn own_orders(&self, mark: usize) -> Vec<(EPazarOpType, Vec<i64>)> {
        let lists = self
            .t
            .calls::<pawn::ClientReceiveAuctionMyOrdersParams>(mark);
        let read = |list: pawn::ClientReceiveAuctionMyOrdersParams| {
            let entries = list.my_orders.unwrap().pazar_itemler;
            let serials = entries.iter().map(|entry| entry.items.serial_num);
            (list.auction_house_type.unwrap(), serials.collect())
        };
        lists.into_iter().map(read).collect()
    }
}

/// Everything goes to the market in one request, with the terms of the premium; the window is told once the
/// player has paid, and the player is free to go.
// covers: rpc:ModularPlayerCharacter_C.ServerPazarKurNative rpc:ModularPlayerCharacter_C.ClientReceiveAuctionMyOrders
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_sale_in_the_marketplace_asks_the_market() {
    let mut f = at_the_market().await;
    let wares = || {
        vec![
            goods(POTION, 0, 0, 30, "7"),
            goods(ItemId(0), 0, 1, 0, ""),
            goods(SWORD, 12, 1, 1, "90"),
        ]
    };
    let mark = f.t.mark();
    f.sells(wares());
    let asked = f.asked();
    let [MarketCommand::Offer(new)] = &asked[..] else {
        panic!("not asked: {asked:?}");
    };
    let lines = vec![(potions(11, 40), 30, 7), (sword(12), 1, 90)];
    assert_eq!(new.lines, NewLines::Sells(lines.clone()));
    assert_eq!((new.terms.open_limit, new.terms.lasts.as_hours()), (8, 24));
    assert_eq!(new.spot.channel, 1);
    // A second one while the first is asked for.
    f.sells(wares());
    assert!(f.asked().is_empty());
    assert_eq!(f.open_failed(mark), 1);

    let mark = f.t.mark();
    let give = lines.iter().map(|(item, count, _)| (*item, *count));
    let side = CharacterSide {
        gold_delta: 0,
        give: Handing::Each(give.collect()),
        receive: Vec::new(),
        reason: EconomyReason::Server(ServerEconomyReason::MarketListed),
        counterpart: Counterpart::Market(None),
    };
    let change = MarketChange::List {
        stall: None,
        place: None,
        lines: Vec::new(),
    };
    f.pays(side, SocialChange::Market(change));
    // A projection of something else before the payment is written ends nothing here.
    let owner = f.t.h.character;
    f.commits();
    assert!(f.own_orders(mark).is_empty());
    f.tell(|own| {
        let line = own_order(owner, ListingKind::Sale);
        own.listings.insert(line.id, line);
    });
    assert_eq!(f.own_orders(mark), [(EPazarOpType::SellPazar, vec![900])]);
    let bags = f.t.calls::<pawn::PazatKurmaInvYenilemeParams>(mark);
    assert_eq!(bags.len(), 1);
    let state = f.t.viewer().activity.merchant;
    assert_eq!(state, MerchantState::MerchantStateNone);

    // The window makes new ones only when none is open, of either kind.
    let mark = f.t.mark();
    f.sells(wares());
    f.orders_goods(vec![goods(POTION, 0, 0, 1, "4")]);
    assert!(f.asked().is_empty());
    assert_eq!(f.open_failed(mark), 2);
}

/// Level 40 for a sale, a premium that may order for a buy order, and the limit's own code.
// covers: rpc:ModularPlayerCharacter_C.ServerBuyPazarKurNative
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn who_may_make_orders() {
    let mut f = at_the_market().await;
    let viewer = f.t.h.viewer;
    let one = || vec![goods(POTION, 0, 0, 20, "4")];
    f.t.h.instance.player_mut(viewer).unwrap().level = 39;
    let mark = f.t.mark();
    f.sells(one());
    assert!(f.asked().is_empty());
    assert_eq!(f.open_failed(mark), 1);

    // `elite_cannot_make_a_buy_order`: the owner is given a limit of none and refuses.
    for (kind, limit, code) in [
        (1, 0, Code::PremMaxItemsCountElite),
        (2, 12, Code::PremMaxItemsCountRoyal),
        (3, 16, Code::PremMaxItemsCountFarm),
        (6, 16, Code::PremMaxItemsCountCraft),
    ] {
        f.premium(kind);
        let mark = f.t.mark();
        f.orders_goods(one());
        let asked = f.asked();
        let [MarketCommand::Offer(new)] = &asked[..] else {
            panic!("not asked: {asked:?}");
        };
        assert_eq!(new.lines, NewLines::Buys(vec![(POTION, 20, 4)]));
        assert_eq!(new.terms.open_limit, limit, "{kind}");
        f.refuse(SocialRefusal::TooManyOrders);
        assert_eq!(f.open_failed(mark), 1);
        assert_eq!(f.failures(mark), [Some(u8::from(code))]);
    }
}

/// A list that is no order, and a place that is taken.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn orders_may_be_refused() {
    let mut f = at_the_market().await;
    let viewer = f.t.h.viewer;
    let refused = |f: &mut Fair, goods: Vec<PazarSlotInfo>| {
        let mark = f.t.mark();
        f.t.h.instance.stall_rpc(viewer, StallRpc::Order { goods });
        f.t.h.ack();
        assert!(f.asked().is_empty());
        f.open_failed(mark)
    };
    assert_eq!(refused(&mut f, Vec::new()), 1);
    assert_eq!(refused(&mut f, vec![goods(POTION, 0, 0, 0, "4")]), 1);
    assert_eq!(refused(&mut f, vec![goods(ItemId(5), 0, 0, 1, "4")]), 1);
    let two = vec![goods(POTION, 0, 0, 1, "4"), goods(POTION, 0, 1, 1, "5")];
    assert_eq!(refused(&mut f, two), 1);
    let many = (0..17).map(|slot| goods(POTION, 0, slot, 1, "4")).collect();
    assert_eq!(refused(&mut f, many), 1);
    // A merchant 5 m away is no obstacle; one at the player's feet is.
    let mut near = merchant(1, 10, true);
    near.spot.position = VIEWER.round().as_ivec3();
    f.publish(&[near]);
    assert_eq!(refused(&mut f, vec![goods(POTION, 0, 0, 1, "4")]), 1);
}

/// A purchase from somebody who need not play: the goods wait in the box, and the window is told as the official
/// server told every recorded purchase (2026-12-10, 2026-12-25): the line in the window group `Item`, then
/// `ClientRefreshAuctionHouse`, and no own orders, as the buyer's did not change.
// covers: rpc:ModularPlayerCharacter_C.AuctionHouse_Buy_Items rpc:ModularPlayerCharacter_C.ClientRefreshAuctionHouse
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_purchase_in_the_marketplace_is_told() {
    let mut f = at_the_market().await;
    f.publish(&[orders(false)]);
    f.buys(POTION_LINE, 4, "3");
    let buy = MarketCommand::Buy {
        listing: POTION_LINE,
        count: 4,
        unit_price: 3,
    };
    assert_eq!(f.asked(), [buy]);
    f.t.h.tcp.drain().await;
    let mark = f.t.mark();
    let side = CharacterSide::pays(
        12,
        EconomyReason::Gold(EGoldLossType::Pazar),
        Counterpart::Market(Some(POTION_LINE.0)),
    );
    let change = MarketChange::Buy {
        listing: POTION_LINE,
        unit_price: 3,
        amount: 4,
        tax: 0,
        to: Destination::Box {
            slot: 0,
            serial: 6_001,
        },
        reasons: ro_game::item::EconomyReason::sale_reasons().unwrap(),
    };
    f.pays(side.unwrap(), SocialChange::Market(change));
    f.commits();
    f.tell(|_| {});
    let refreshed = f.t.calls::<pawn::ClientRefreshAuctionHouseParams>(mark);
    assert_eq!(refreshed.len(), 1, "vacuum guard: the deal was told");
    assert!(
        f.own_orders(mark).is_empty(),
        "no own orders after a purchase"
    );
    assert!(f.failures(mark).is_empty());
    let lines: Vec<_> =
        f.t.h
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|message| match message {
                ro_protocol::TcpMessage::WriteLogFromServer(line) => Some(line),
                _ => None,
            })
            .collect();
    assert_eq!(lines.len(), 1);
    let kind = (
        lines[0].message_type,
        lines[0].system_message_type,
        lines[0].log_window_type_group,
    );
    let item = u8::from(ELogWindowTypeGroup::Item);
    assert_eq!(kind, (EPlayerStateMessageType::ErrorMsg, 6, item));
    assert_eq!(lines[0].log_text.to_str().unwrap(), DEAL_DONE_TEXT);
}

/// Goods go to a buy order out of the smallest stack that has them.
// covers: rpc:ModularPlayerCharacter_C.AuctionHouse_Give_Items
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn goods_for_a_buy_order_leave_the_smallest_stack() {
    let mut f = at_the_market().await;
    let stacks = [
        (inv(0), potions(11, 40)),
        (inv(1), potions(12, 6)),
        (inv(2), potions(13, 3)),
    ];
    f.t.set_items(f.t.h.viewer, &stacks, 0);
    f.publish(&[orders(true)]);
    f.gives(5, "3");
    let fill = MarketCommand::Fill {
        listing: POTION_LINE,
        item: potions(12, 6),
        count: 5,
        unit_price: 3,
    };
    assert_eq!(f.asked(), [fill]);
    let mark = f.t.mark();
    let side = CharacterSide {
        gold_delta: 0,
        give: Handing::Exactly {
            item: potions(12, 6),
            count: 5,
        },
        receive: Vec::new(),
        reason: EconomyReason::Server(ServerEconomyReason::MarketListed),
        counterpart: Counterpart::Market(Some(POTION_LINE.0)),
    };
    let change = MarketChange::Fill {
        listing: POTION_LINE,
        unit_price: 3,
        amount: 5,
        tax: 0,
        to: BoxEntry::New {
            slot: 0,
            serial: 6_001,
            duration: potions(12, 6).duration,
        },
        reasons: ro_game::item::EconomyReason::sale_reasons().unwrap(),
        flag: i16::from(u8::from(potions(12, 6).flag)),
    };
    f.pays(side, SocialChange::Market(change));
    f.commits();
    f.tell(|_| {});
    assert_eq!(f.t.viewer().inventory.get(inv(1)).unwrap().amount, 1);
    let refreshed = f.t.calls::<pawn::ClientRefreshAuctionHouseParams>(mark);
    assert_eq!(refreshed.len(), 1);
    // Nothing on sale can be given to, nothing wanted can be bought.
    let mark = f.t.mark();
    f.buys(POTION_LINE, 1, "3");
    f.publish(&[orders(false)]);
    f.gives(1, "3");
    let sold = Some(u8::from(Code::ItemAlreadySolid));
    assert_eq!(f.failures(mark), [sold, sold]);
    assert!(f.asked().is_empty());
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_deal_that_is_none_never_gets_to_the_market() {
    let mut f = at_the_market().await;
    // What the merchant sells stands before it, not in the window.
    let mut hired = merchant(1, 10, true);
    hired.lines.remove(0);
    let mut sales = orders(false);
    sales.lines.remove(1);
    f.publish(&[hired, sales]);
    assert!(f.t.h.instance.merchant_ref(HIRED).is_some(), "vacuum guard");
    for (listing, count, price, code) in [
        (SWORD_LINE, 1, "90", Code::ItemAlreadySolid),
        (ListingId(0), 1, "3", Code::ItemAlreadySolid),
        (POTION_LINE, 0, "3", Code::ZeroItems),
        (POTION_LINE, -1, "3", Code::ZeroItems),
        (POTION_LINE, 11, "3", Code::ItemAmountInsufficient),
        (POTION_LINE, 1, "2", Code::ItemPriceIncorrect),
        (POTION_LINE, 1, "", Code::ZeroPrice),
    ] {
        let mark = f.t.mark();
        f.buys(listing, count, price);
        assert_eq!(f.failures(mark), [Some(u8::from(code))], "{listing:?}");
        assert!(f.asked().is_empty());
    }
    // A full queue is no silence, and the next one may come.
    f.is_full(true);
    let mark = f.t.mark();
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.failures(mark), [Some(u8::from(Code::UpdatePazar))]);
    f.is_full(false);
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1);
    f.t.h.tcp.drain().await;
    let mark = f.t.mark();
    f.refuse(SocialRefusal::NotEnoughGold);
    // The official answer to a purchase the gold does not cover (recorded 2026-12-25): the line alone.
    assert!(
        f.failures(mark).is_empty(),
        "no ClinetPazarSatinAlNativeFailed"
    );
    let lines: Vec<_> =
        f.t.h
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|message| match message {
                ro_protocol::TcpMessage::WriteLogFromServer(line) => Some(line),
                _ => None,
            })
            .collect();
    assert_eq!(lines.len(), 1, "vacuum guard: the refusal was told");
    assert_eq!(lines[0].log_text.to_str().unwrap(), BALANCE_SHORT_TEXT);
    let kind = (
        lines[0].message_type,
        lines[0].system_message_type,
        lines[0].log_window_type_group,
    );
    let item = u8::from(ELogWindowTypeGroup::Item);
    assert_eq!(kind, (EPlayerStateMessageType::ErrorMsg, 2, item));
}

/// The refusal of the market was dropped by a full queue: after half a minute the player may ask again.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_lost_answer_does_not_close_the_market_for_ever() {
    let mut f = at_the_market().await;
    f.publish(&[orders(false)]);
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1);
    let busy = Some(u8::from(Code::UpdatePazar));
    let wait = |f: &mut Fair, seconds| {
        f.t.h.clock.advance(std::time::Duration::from_secs(seconds));
        f.t.h.ack();
    };
    // In steps, as a connection that is silent for long ends.
    for seconds in [5, 5, 5, 5, 5, 4] {
        wait(&mut f, seconds);
    }
    let mark = f.t.mark();
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.failures(mark), [busy], "the first one is under way");
    let mark = f.t.mark();
    wait(&mut f, 1);
    assert_eq!(
        f.failures(mark),
        [busy],
        "the client hears of the first one"
    );
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1);
}

/// P9-293 (2): the refusal of a request that already ended, here after half a minute without an answer, comes
/// late. It ends nothing of the next request, which only its own answer ends.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_late_refusal_ends_nothing_of_the_next_request() {
    let mut f = at_the_market().await;
    f.publish(&[orders(false)]);
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1);
    let first = f.last_ask();
    assert!(first.is_some(), "vacuum guard: the request is numbered");
    let busy = Some(u8::from(Code::UpdatePazar));
    let mark = f.t.mark();
    for _ in 0..6 {
        f.t.h.clock.advance(std::time::Duration::from_secs(5));
        f.t.h.ack();
    }
    assert_eq!(
        f.failures(mark),
        [busy],
        "the first one ended without an answer"
    );
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1, "the second one is asked");
    assert_ne!(f.last_ask(), first);

    // The market's refusal of the first one comes now.
    let mark = f.t.mark();
    f.refuse_ask(SocialRefusal::Busy, first);
    assert!(
        f.failures(mark).is_empty(),
        "the second one is still under way"
    );
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.failures(mark), [busy], "a third one waits for the second");
    assert!(f.asked().is_empty());

    // Its own refusal ends the second one.
    let mark = f.t.mark();
    f.refuse(SocialRefusal::Busy);
    assert_eq!(f.failures(mark), [busy]);
    f.buys(POTION_LINE, 1, "3");
    assert_eq!(f.asked().len(), 1, "the player may ask again");
}

/// The window takes all back with one call each: one after the other, a sold one is no error, and the list is
/// told once at the end.
// covers: rpc:ModularPlayerCharacter_C.AuctionHouse_Remove_Items rpc:ModularPlayerCharacter_C.AuctionHouse_Remove_BuyPazar_Items
// covers: rpc:ModularPlayerCharacter_C.ServerGetAuctionMyOrders
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn own_orders_are_taken_back_one_by_one() {
    let mut f = at_the_market().await;
    let owner = f.t.h.character;
    f.tell(|own| {
        for id in [901, 902, 903] {
            let line = ListingRow {
                id: ListingId(id),
                in_stall: id == 903,
                listed_at: at(id),
                ..own_order(owner, ListingKind::BuyOrder)
            };
            own.listings.insert(line.id, line);
        }
    });
    let mark = f.t.mark();
    f.t.rpc(&pawn::ServerGetAuctionMyOrdersParams {
        check_for_auto_remove: true,
    });
    // The line of the merchant is no order.
    let shown = [(EPazarOpType::BuyPazar, vec![901, 902])];
    assert_eq!(f.own_orders(mark), shown);

    let entry = |id| {
        Some(InventorySlotInfo {
            serial_num: id,
            ..goods(SWORD, 0, 0, 1, "90").items
        })
    };
    let mark = f.t.mark();
    for id in [901, 902, 901] {
        f.t.rpc(&pawn::AuctionHouseRemoveBuyPazarItemsParams {
            removed_item: entry(id),
        });
    }
    let cancel = |id| MarketCommand::Cancel {
        listing: ListingId(id),
    };
    assert_eq!(f.asked(), [cancel(901)]);
    f.tell(|own| {
        own.listings.remove(&ListingId(901));
    });
    assert!(f.own_orders(mark).is_empty(), "one is still on its way");
    assert_eq!(f.asked(), [cancel(902)]);
    f.tell(|own| {
        own.listings.remove(&ListingId(902));
    });
    assert_eq!(f.own_orders(mark), [(EPazarOpType::SellPazar, vec![])]);

    // Gone, never there, the merchant's: the window learns what is.
    let mark = f.t.mark();
    for id in [902, 5, 903] {
        f.t.rpc(&pawn::AuctionHouseRemoveItemsParams {
            removed_item: entry(id),
        });
    }
    assert!(f.asked().is_empty());
    assert_eq!(f.own_orders(mark).len(), 3);
}

/// A stall its player stands behind is listed too: when it opens, sells and closes; what the full queue does
/// not take waits, and only the last word counts.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_attended_stall_is_told_to_the_market() {
    let mut f = at_the_market().await;
    let kur = pawn::ServerPazarKurNativeV2Params {
        is_offline: false,
        new_pazar_itemler: Some(vec![goods(POTION, 0, 0, 5, "3")]),
    };
    f.t.rpc(&kur);
    assert_eq!(f.signs(), [Some(vec![(5, 3)])]);
    f.is_full(true);
    f.t.rpc(&pawn::CloseMerhantKuranParams {});
    f.t.rpc(&kur);
    assert!(f.signs().is_empty());
    f.is_full(false);
    f.t.rpc(&pawn::CloseMerhantKuranParams {});
    assert_eq!(f.signs(), [None]);
}

/// P9-293: the instance judges an offer by the market's own rules, the one copy its owner has (`ActorPorts`):
/// a sum beyond that market's limit is refused before the market is asked.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_offer_is_judged_by_the_markets_own_rules() {
    let rules = ro_game::social::market::MarketRules {
        total_max: 100,
        ..ro_game::social::market::MarketRules::default()
    };
    let mut f = super::merchant::fair_with(rules).await;
    f.t.h
        .move_to(f.t.partner, VIEWER + Vec3::new(900.0, 0.0, 0.0));
    let viewer = f.t.h.viewer;
    f.t.h.instance.player_mut(viewer).unwrap().level = 40;
    let mark = f.t.mark();
    // 30 potions at 7 are 210, beyond this market's 100.
    f.sells(vec![goods(POTION, 0, 0, 30, "7")]);
    assert!(f.asked().is_empty(), "refused before the market is asked");
    assert_eq!(f.open_failed(mark), 1);
    // 10 at 7 are 70: asked.
    f.sells(vec![goods(POTION, 0, 0, 10, "7")]);
    assert_eq!(f.asked().len(), 1);
}

/// P9-434 (`purchase_outside_dorion_is_refused`, `purchase_on_channel_10_is_refused`, `channel_9_may_buy`):
/// outside the market's zone, or on its closed channel, a deal never reaches the market and no gold moves.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_marketplace_deals_only_in_its_zone_and_off_its_closed_channel() {
    let here = fair().await.t.h.instance.def().clone();
    let elsewhere = ro_game::social::market::MarketRules {
        zone: ro_util::ZoneId(here.zone.0.wrapping_add(1)),
        ..ro_game::social::market::MarketRules::default()
    };
    let closed = ro_game::social::market::MarketRules {
        zone: here.zone,
        closed_channel: here.channel,
        ..ro_game::social::market::MarketRules::default()
    };
    let open = ro_game::social::market::MarketRules {
        zone: here.zone,
        closed_channel: here.channel.wrapping_add(1),
        ..ro_game::social::market::MarketRules::default()
    };
    for (rules, is_open) in [(elsewhere, false), (closed, false), (open, true)] {
        let mut f = fair_with(rules).await;
        f.t.h
            .move_to(f.t.partner, VIEWER + Vec3::new(900.0, 0.0, 0.0));
        let viewer = f.t.h.viewer;
        f.t.h.instance.player_mut(viewer).unwrap().level = 40;
        f.publish(&[orders(false)]);
        let gold = f.t.h.instance.player(viewer).unwrap().player.gold;
        let mark = f.t.mark();
        f.buys(POTION_LINE, 4, "3");
        f.gives(1, "3");
        if is_open {
            assert_eq!(f.asked().len(), 1, "{rules:?}");
        } else {
            assert!(f.asked().is_empty(), "{rules:?}");
            let refused = Some(u8::from(Code::UpdatePazar));
            assert_eq!(f.failures(mark), [refused, refused], "{rules:?}");
        }
        assert_eq!(f.t.h.instance.player(viewer).unwrap().player.gold, gold);
    }
}

/// P9-434 (`transfer_waits_for_the_market_job`): a player who leaves for another zone while its payment to
/// the market is being written stays until the writer answers, then leaves.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_transfer_waits_for_the_market_job() {
    let mut f = at_the_market().await;
    f.publish(&[orders(false)]);
    f.buys(POTION_LINE, 4, "3");
    assert_eq!(f.asked().len(), 1);
    let side = CharacterSide::pays(
        12,
        EconomyReason::Gold(EGoldLossType::Pazar),
        Counterpart::Market(Some(POTION_LINE.0)),
    );
    let change = MarketChange::Buy {
        listing: POTION_LINE,
        unit_price: 3,
        amount: 4,
        tax: 0,
        to: Destination::Box {
            slot: 0,
            serial: 6_001,
        },
        reasons: ro_game::item::EconomyReason::sale_reasons().unwrap(),
    };
    f.pays(side.unwrap(), SocialChange::Market(change));
    let viewer = f.t.h.viewer;
    assert!(
        f.t.h
            .instance
            .player(viewer)
            .unwrap()
            .player
            .has_pending_txn(),
        "vacuum guard: the payment waits for its commit"
    );
    let leave = InstanceInput::PlayerLeave {
        character: f.t.h.character,
        admission: f.t.h.admission,
        reason: ro_game::instance::LeaveReason::Transfer,
    };
    f.t.h.input(leave);
    assert!(
        f.t.h.instance.player(viewer).is_some(),
        "the leave waits for the market's job"
    );
    f.commits();
    f.t.h.tick();
    assert!(f.t.h.instance.player(viewer).is_none(), "then it leaves");
}

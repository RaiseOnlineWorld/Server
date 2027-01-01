//! The stall a player stands behind (Phase 6 Task 16a): the partner sells, the viewer's client looks and
//! buys over the wire. No stall was captured, so there is no byte golden.

use ro_game::event::message::EventInput;
use ro_game::event::registration::{RegistrationEnd, RegistrationNotice};
use ro_game::item::wire::slot_info;
use ro_game::player::ItemSlot;
use ro_game::stall::StallRpc;
use ro_protocol::FString;
use ro_protocol::enums::{EAuctionHouseErrorCode as Code, EconomyCounterpartKind, MerchantState};
use ro_protocol::structs::PazarSlotInfo;

use super::*;

/// 5 m from the viewer: far enough to open, near enough to buy.
const STAND: Vec3 = Vec3::new(VIEWER.x + 500.0, VIEWER.y, VIEWER.z);

pub(super) fn goods(
    item: ItemId,
    serial: i64,
    slot: i32,
    amount: i32,
    price: &str,
) -> PazarSlotInfo {
    PazarSlotInfo {
        price: FString::new(price),
        items: slot_info(&ItemSlot {
            item_num: item.0,
            amount,
            slot_number: slot,
            serial,
            ..ItemSlot::default()
        }),
    }
}

/// 10 potions for 3 each and a sword for 90.
fn wares() -> Vec<PazarSlotInfo> {
    vec![
        goods(POTION, 0, 0, 10, "3"),
        goods(SWORD, 22, 1, 1, "90"),
        // An empty cell of the window.
        goods(ItemId(0), 0, 0, 0, "0"),
    ]
}

fn open(goods: Vec<PazarSlotInfo>) -> StallRpc {
    StallRpc::Open {
        hired: false,
        goods,
    }
}

pub(super) async fn beside_a_stall() -> Trade {
    let mut t = beside_a_partner().await;
    t.h.move_to(t.partner, STAND);
    let partner = t.partner;
    t.set_items(
        partner,
        &[(inv(0), potions(21, 10)), (inv(1), sword(22))],
        500,
    );
    t.stall(partner, open(wares()));
    assert!(
        t.h.instance.stall_lines(partner).is_some(),
        "vacuum guard: the stall is open"
    );
    t
}

impl Trade {
    /// A stall request of a player without a connection, then an acknowledged tick.
    fn stall(&mut self, who: PlayerId, rpc: StallRpc) {
        self.h.instance.stall_rpc(who, rpc);
        self.h.ack();
    }

    pub(super) fn look(&mut self) {
        self.rpc(&pawn::GetPazarPlayerServerParams {
            target_pazar_player: Some(self.partner_pawn.clone()),
        });
    }

    pub(super) fn buy(&mut self, line: i32, count: i32) {
        self.rpc(&pawn::ServerPazarSatinAlNativeParams {
            slot: Some(line),
            adet: Some(count),
        });
    }

    /// The code of the one refusal since `mark`.
    fn refusal(&self, mark: usize) -> Option<u8> {
        let calls = self.calls::<pawn::ClinetPazarSatinAlNativeFailedParams>(mark);
        assert!(calls.len() <= 1, "{calls:?}");
        calls.first().and_then(|c| c.error_ne)
    }

    /// The pieces still for sale, by line.
    fn left(&self) -> Option<Vec<u32>> {
        let lines = self.h.instance.stall_lines(self.partner)?;
        Some(lines.iter().map(|l| l.map_or(0, |l| l.left)).collect())
    }
}

/// `attended_sale_moves_item_and_gold_together`, `a_purchase_at_a_merchant_lands_in_the_bag` for the stall
/// its owner stands behind: look, buy a part, buy the single item, sell out.
// covers: rpc:ModularPlayerCharacter_C.GetPazarPlayerServer
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_sale_moves_the_item_and_the_gold_together() {
    let mut t = beside_a_stall().await;
    let mark = t.mark();
    t.look();
    let shown = t.calls::<pawn::SetPazarPlayerClinetParams>(mark);
    assert_eq!(shown.len(), 1);
    let list = shown[0].target_pazar_itemler.as_ref().unwrap();
    let seen: Vec<_> = list
        .iter()
        .map(|l| (l.items.item_num, l.items.amount, l.items.slot_number))
        .collect();
    assert_eq!(seen, [(POTION.0, 10, 0), (SWORD.0, 1, 1)]);
    assert_eq!(list[0].price, FString::new("3"));

    t.buy(0, 4);
    let job = t.trade_job().expect("one job writes both sides");
    let [seller, buyer] = &job.record.sides;
    assert_eq!(seller.gold.map(|g| g.delta.get()), Some(12));
    assert_eq!(buyer.gold.map(|g| g.delta.get()), Some(-12));
    let merchant = u8::from(EconomyCounterpartKind::Merchant);
    for (side, other) in [(seller, buyer), (buyer, seller)] {
        let counterpart = side.counterpart.unwrap();
        assert_eq!(counterpart.kind, merchant);
        assert_eq!(counterpart.id, Some(other.character.0));
    }
    assert_eq!(t.viewer().gold, Gold(100), "nothing before the commit");
    let mark = t.mark();
    job.done.send(Ok(())).unwrap();
    t.h.ack();
    assert_eq!(
        (t.viewer().gold, t.partner_player().gold),
        (Gold(88), Gold(512))
    );
    let bought = t.calls::<pawn::ClinetPazarSatinAlNativeSuccesItemParams>(mark);
    assert_eq!(
        (bought.len(), bought[0].adet, bought[0].slot),
        // Line 0: the engine sends no zero.
        (1, Some(4), None)
    );
    // They joined the 40 potions in the bag.
    assert_eq!(t.viewer().inventory.get(inv(0)).unwrap().amount, 44);
    assert_eq!(t.left(), Some(vec![6, 1]));
    assert!(
        t.partner_player().inventory.is_offered(inv(0)),
        "held again"
    );
    let shown = t.calls::<pawn::SetPazarPlayerClinetParams>(mark);
    assert_eq!(
        shown.last().unwrap().target_pazar_itemler.as_ref().unwrap()[0]
            .items
            .amount,
        6
    );

    // The single item keeps its serial; its line stays as an empty record.
    let viewer = t.h.viewer;
    t.h.instance.player_mut(viewer).unwrap().gold = Gold(108);
    let mark = t.mark();
    t.buy(1, 1);
    t.trade_job().unwrap().done.send(Ok(())).unwrap();
    t.h.ack();
    assert_eq!(t.left(), Some(vec![6, 0]));
    // The record names the line, whose pieces the client takes off its list, and the bag slot in the item.
    let bought = t.calls::<pawn::ClinetPazarSatinAlNativeSuccesItemParams>(mark);
    assert_eq!(bought[0].slot, Some(1));
    let item = bought[0].satina_alinan_item.as_ref().unwrap();
    assert_eq!((item.serial_num, item.slot_number), (22, 2));
    assert!(t.viewer().inventory.find_serial(ItemSerial(22)).is_some());
    let mark = t.mark();
    t.buy(1, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemAlreadySolid)));
    assert!(t.trade_job().is_none());

    // The last pieces: the stall ends by itself.
    let mark = t.mark();
    t.buy(0, 6);
    t.trade_job().unwrap().done.send(Ok(())).unwrap();
    t.h.ack();
    assert_eq!(t.left(), None);
    assert_eq!(t.viewer().gold, Gold(0));
    assert_eq!(
        t.calls::<pawn::PazarItemlerBittiSatinAlanParams>(mark)
            .len(),
        1
    );
    assert!(!t.partner_player().inventory.has_locks());
    assert_eq!(
        t.partner_player().activity.merchant,
        MerchantState::MerchantStateNone
    );
}

/// `two_buyers_at_one_attended_stall`: the last piece is wanted twice while the first sale is written. The
/// second one waits and is judged on what is left.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_last_piece_is_sold_once() {
    for commits in [true, false] {
        let mut t = beside_a_stall().await;
        let (other, _) = t.another(VIEWER + Vec3::new(400.0, 300.0, 0.0));
        t.set_items(other, &[], 1_000);
        let owner = Some(t.partner_pawn.clone());
        t.stall(other, StallRpc::View { owner });
        t.stall(other, StallRpc::Buy { line: 1, count: 1 });
        let first = t.trade_job().expect("the other one was first");
        t.look();
        t.buy(1, 1);
        assert!(t.trade_job().is_none(), "one sale at a time");
        let mark = t.mark();
        if commits {
            first.done.send(Ok(())).unwrap();
            t.h.ack();
            assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemAlreadySolid)));
            assert!(t.trade_job().is_none());
            assert_eq!(t.viewer().gold, Gold(100));
            assert_eq!(t.left(), Some(vec![10, 0]));
        } else {
            // The first one came to nothing: the piece is the second one's.
            first.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
            t.h.ack();
            assert_eq!(t.refusal(mark), None);
            t.trade_job().unwrap().done.send(Ok(())).unwrap();
            t.h.ack();
            assert_eq!(t.viewer().gold, Gold(10));
            let other = &t.h.instance.player(other).unwrap().player;
            assert_eq!(other.gold, Gold(1_000));
            assert!(!other.inventory.has_locks());
            assert_eq!(other.inventory.reserve(), ro_game::item::Reserve::default());
        }
    }
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_purchase_that_does_not_fit_is_refused() {
    let mut t = beside_a_stall().await;
    // Nobody buys unseen: `forged_price_is_refused` has no other form, a purchase names no price.
    let mark = t.mark();
    t.buy(0, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemNotFound)));
    t.look();
    for (line, count, code) in [
        (0, 11, Code::ItemAmountInsufficient),
        (0, 0, Code::ItemAmountInsufficient),
        (0, -1, Code::ItemAmountInsufficient),
        (0, i32::MIN, Code::ItemAmountInsufficient),
        (2, 1, Code::ItemNotFound),
        (-1, 1, Code::ItemNotFound),
    ] {
        let mark = t.mark();
        t.buy(line, count);
        assert_eq!(t.refusal(mark), Some(u8::from(code)), "{line} {count}");
    }
    let viewer = t.h.viewer;
    t.h.instance.player_mut(viewer).unwrap().gold = Gold(29);
    let mark = t.mark();
    t.buy(0, 10);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::InsufficientBalance)));
    // A full bag: the sword has no place, the gold stays and nothing is held.
    let full: Vec<_> = (0..32)
        .map(|i| (inv(i), sword(100 + i64::from(i))))
        .collect();
    t.set_items(viewer, &full, 100);
    let mark = t.mark();
    t.buy(1, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::UpdatePazar)));
    assert_eq!(
        t.viewer().inventory.reserve(),
        ro_game::item::Reserve::default()
    );
    // `buyer_out_of_range_is_refused`: who walks away no longer looks.
    t.set_items(viewer, &[], 100);
    t.h.move_to(viewer, VIEWER - Vec3::new(600.0, 0.0, 0.0));
    let mark = t.mark();
    t.h.ack();
    assert_eq!(
        t.calls::<pawn::PazarItemlerBittiSatinAlanParams>(mark)
            .len(),
        1
    );
    t.buy(0, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemNotFound)));
    assert!(t.trade_job().is_none());
    assert_eq!(t.left(), Some(vec![10, 1]));
}

/// A stall closed and opened again for another price: the old list agrees to nothing.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_older_list_buys_nothing() {
    let mut t = beside_a_stall().await;
    t.look();
    let partner = t.partner;
    t.h.instance.stall_rpc(partner, StallRpc::Close);
    let dear = vec![goods(POTION, 0, 0, 10, "50")];
    t.h.instance.stall_rpc(partner, open(dear));
    let mark = t.mark();
    t.buy(0, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemNotFound)));
    // It looks again and its packet with the new list is lost: still nothing.
    let owner = Some(t.partner_pawn.clone());
    let viewer = t.h.viewer;
    t.h.instance.stall_rpc(viewer, StallRpc::View { owner });
    t.h.instance.tick(t.h.clock.now());
    while t.h.out.try_recv().is_ok() {}
    t.h.instance
        .stall_rpc(viewer, StallRpc::Buy { line: 0, count: 1 });
    t.h.instance.tick(t.h.clock.now());
    assert!(t.trade_job().is_none(), "it has not seen the price of 50");
    assert_eq!(t.viewer().gold, Gold(100));
}

/// `locked_stall_item_cannot_be_dropped_traded_or_used`.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn goods_of_a_stall_are_held_until_it_closes() {
    let mut t = beside_a_stall().await;
    let partner = t.partner;
    assert!(t.partner_player().is_busy());
    for index in [0, 1] {
        assert!(t.partner_player().inventory.is_locked(inv(index)));
    }
    // No trade beside it.
    t.ask();
    assert_eq!(t.trade_of(partner), None);
    let free = t
        .partner_player()
        .inventory
        .free_slots(Container::Inventory);
    t.stall(partner, StallRpc::Close);
    assert!(!t.partner_player().inventory.has_locks());
    assert!(!t.partner_player().is_busy());
    assert_eq!(
        t.partner_player()
            .inventory
            .free_slots(Container::Inventory),
        free
    );
    assert_eq!((t.partner_player().gold, t.left()), (Gold(500), None));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stall_ends_with_its_owner() {
    for how in ["dies", "is moved", "leaves"] {
        let mut t = beside_a_stall().await;
        t.look();
        let partner = t.partner;
        let mark = t.mark();
        match how {
            "dies" => {
                t.h.instance.player_mut(partner).unwrap().activity.posture =
                    PlayerResHpType::PlayerUserDead;
            }
            "is moved" => t.h.move_to(partner, STAND + Vec3::new(150.0, 0.0, 0.0)),
            _ => t.leave_partner(),
        }
        t.h.ack();
        assert_eq!(t.left(), None, "{how}");
        assert_eq!(
            t.calls::<pawn::PazarItemlerBittiSatinAlanParams>(mark)
                .len(),
            1,
            "{how}"
        );
        if how != "leaves" {
            assert!(!t.partner_player().inventory.has_locks(), "{how}");
        }
        let mark = t.mark();
        t.buy(0, 1);
        assert_eq!(t.refusal(mark), Some(u8::from(Code::ItemNotFound)), "{how}");
    }
}

/// P9-434 (`shutdown_closes_attended_stalls_without_loss`): a shutdown ends an attended stall with its owner;
/// its goods never left the bag, so nothing is written for them but the owner's final save. The owner is the
/// connected viewer: a player without a connection leaves without a final save (`Instance::leave`).
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_shutdown_closes_an_attended_stall_without_loss() {
    let mut t = beside_a_partner().await;
    let owner = t.h.viewer;
    t.h.move_to(owner, STAND);
    t.set_items(
        owner,
        &[(inv(0), potions(21, 10)), (inv(1), sword(22))],
        500,
    );
    t.stall(owner, open(wares()));
    assert!(
        t.h.instance.stall_lines(owner).is_some(),
        "vacuum guard: the stall is open"
    );
    let owner_character = t.h.instance.player(owner).unwrap().player.character;
    while t.jobs.try_recv().is_ok() {}
    t.h.input(InstanceInput::Shutdown);
    assert!(t.h.instance.is_stopped());
    assert_eq!(t.h.instance.player_count(), 0, "both players leave");
    assert!(t.h.instance.stall_lines(owner).is_none());
    let mut final_saves = Vec::new();
    while let Ok(job) = t.jobs.try_recv() {
        match job {
            PersistJob::FinalSave { snapshot, .. } => final_saves.push(snapshot.id),
            PersistJob::Trade(job) => panic!("goods of the stall moved at the shutdown: {job:?}"),
            _ => {}
        }
    }
    assert_eq!(final_saves, [owner_character], "the owner's final save");
}

impl Trade {
    fn leave_partner(&mut self) {
        let character = self.partner_player().character;
        let leave = InstanceInput::PlayerLeave {
            character,
            admission: self.partner_admission,
            reason: ro_game::instance::LeaveReason::Disconnected,
        };
        self.h.input(leave);
    }
}

/// `owner_disconnect_during_a_sale_settles_once`: the stall closes at once, the sale ends by itself, and
/// what the stall held beside it is free.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_owner_that_leaves_during_a_sale_is_paid_once() {
    for commits in [true, false] {
        let mut t = beside_a_stall().await;
        t.look();
        t.buy(0, 4);
        let job = t.trade_job().unwrap();
        t.leave_partner();
        t.h.ack();
        assert_eq!(t.left(), None);
        assert_eq!(
            t.partner_player().gold,
            Gold(500),
            "vacuum guard: it waits for the commit"
        );
        job.done
            .send(if commits {
                Ok(())
            } else {
                Err(ItemTxnFailure::Conflict)
            })
            .unwrap();
        t.h.ack();
        t.h.ack();
        assert!(t.h.instance.player(t.partner).is_none());
        let gold = if commits { 88 } else { 100 };
        assert_eq!(t.viewer().gold, Gold(gold));
        assert!(!t.viewer().inventory.has_locks());
        assert_eq!(
            t.viewer().inventory.reserve(),
            ro_game::item::Reserve::default()
        );
    }
}

/// The owner closes the stall while a sale is written and opens a new one: the end of the old sale does not
/// touch the new stall.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_old_sale_does_not_touch_a_new_stall() {
    let mut t = beside_a_stall().await;
    t.look();
    t.buy(0, 4);
    let job = t.trade_job().unwrap();
    let partner = t.partner;
    t.stall(partner, StallRpc::Close);
    // While its Exchange waits it is busy: no new stall yet.
    t.stall(partner, open(vec![goods(SWORD, 22, 1, 1, "90")]));
    assert_eq!(t.left(), None);
    job.done.send(Ok(())).unwrap();
    t.h.ack();
    assert_eq!(t.partner_player().inventory.get(inv(0)).unwrap().amount, 6);
    assert!(!t.partner_player().inventory.has_locks());
    t.stall(partner, open(vec![goods(SWORD, 22, 1, 1, "90")]));
    assert_eq!(t.left(), Some(vec![1]));
}

/// K145: nobody knows whether the sale stands. Both leave and load the truth.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn an_unknown_sale_disconnects_both() {
    let mut t = beside_a_stall().await;
    t.look();
    t.buy(0, 4);
    let unknown = Err(ItemTxnFailure::OutcomeUnknown);
    t.trade_job().unwrap().done.send(unknown).unwrap();
    t.h.instance.tick(t.h.clock.now());
    assert!(t.h.instance.player(t.partner).is_none());
    assert!(t.h.instance.player(t.h.viewer).is_none());
    assert_eq!(t.left(), None);
}

/// The viewer opens one over the wire: where it may, what it may sell, and what it hears.
// covers: rpc:ModularPlayerCharacter_C.AskServerIfPazarCreationAllowed rpc:ModularPlayerCharacter_C.ClientPazarCreationNotAllowed
// covers: rpc:ModularPlayerCharacter_C.ClinetPazarItemRecv rpc:ModularPlayerCharacter_C.CloseMerhantKuran rpc:ModularPlayerCharacter_C.PazarItemlerBitti
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stall_opens_only_where_and_with_what_it_may() {
    let mut t = beside_a_partner().await;
    let ask = pawn::AskServerIfPazarCreationAllowedParams {};
    let mark = t.mark();
    // The partner stands 2 m away.
    t.rpc(&ask);
    let refused = |t: &Trade, mark| {
        t.calls::<pawn::ClientPazarCreationNotAllowedParams>(mark)
            .len()
    };
    assert_eq!(refused(&t, mark), 1);
    t.h.move_to(t.partner, STAND);
    let mark = t.mark();
    t.rpc(&ask);
    assert_eq!(refused(&t, mark), 0);

    let kur = |goods| pawn::ServerPazarKurNativeV2Params {
        is_offline: false,
        new_pazar_itemler: Some(goods),
    };
    let potion = |amount, price| goods(POTION, 0, 0, amount, price);
    for bad in [
        vec![],
        vec![potion(41, "5")],
        vec![potion(0, "5")],
        vec![potion(-1, "5")],
        vec![potion(5, "0")],
        vec![potion(5, "-5")],
        vec![potion(5, "")],
        vec![potion(5, "5e3")],
        vec![potion(5, "99999999999999999999999")],
        vec![potion(2, "1050000001")],
        // The same slot twice; a serial that is not in the bag; another item than the slot holds.
        vec![potion(5, "5"), potion(5, "5")],
        vec![goods(SWORD, 99, 1, 1, "5")],
        vec![goods(SWORD, 11, 0, 1, "5")],
        // One good line does not save a bad one.
        vec![goods(SWORD, 12, 1, 1, "5"), potion(41, "5")],
    ] {
        let mark = t.mark();
        t.rpc(&kur(bad.clone()));
        assert_eq!(
            t.calls::<pawn::PazarKurmaFailedParams>(mark).len(),
            1,
            "{bad:?}"
        );
        assert!(!t.viewer().inventory.has_locks(), "{bad:?}");
    }
    let mark = t.mark();
    t.rpc(&kur(vec![potion(5, "5"), goods(SWORD, 12, 1, 1, "70")]));
    assert!(t.calls::<pawn::PazarKurmaFailedParams>(mark).is_empty());
    let own = t.calls::<pawn::ClinetPazarItemRecvParams>(mark);
    assert_eq!(own[0].pazar_itemler.as_ref().unwrap().len(), 2);
    // The bag is shown without the goods: 35 of 40 potions, no sword.
    let bag = t.calls::<pawn::PazatKurmaInvYenilemeParams>(mark);
    let shown: Vec<_> = bag[0]
        .new_inv
        .as_ref()
        .unwrap()
        .iter()
        .map(|item| (item.item_num, item.amount))
        .collect();
    assert_eq!(shown, [(POTION.0, 35)]);
    assert_eq!(
        t.viewer().activity.merchant,
        MerchantState::MerchantStateSelling
    );
    // Closing hands the bag back in the order of the server body.
    let mark = t.mark();
    t.rpc(&pawn::CloseMerhantKuranParams {});
    assert_eq!(t.calls::<pawn::PazarItemlerBittiParams>(mark).len(), 1);
    let bag = t.calls::<pawn::PazatKurmaInvYenilemeParams>(mark);
    assert_eq!(bag[0].new_inv.as_ref().unwrap().len(), 2);
    assert!(!t.viewer().inventory.has_locks());
}

/// The viewer sells and the partner looks, buys and goes: what the owner's client hears of it.
// covers: rpc:ModularPlayerCharacter_C.ServerPazarKurNativeV2 rpc:ModularPlayerCharacter_C.ServerGetPazarItem rpc:ModularPlayerCharacter_C.PazaraBakiyor
// covers: rpc:ModularPlayerCharacter_C.PazarItemCekilldi rpc:ModularPlayerCharacter_C.MultiCastPazarPreview
// covers: tcp:0x84:actor_merchant_state_update
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_owner_hears_of_its_buyer() {
    let mut t = beside_a_partner().await;
    t.h.move_to(t.partner, STAND);
    t.h.tcp.drain().await;
    let mark = t.mark();
    t.rpc(&pawn::ServerPazarKurNativeV2Params {
        is_offline: false,
        new_pazar_itemler: Some(vec![goods(POTION, 0, 0, 5, "3")]),
    });
    let preview = t.calls::<pawn::MultiCastPazarPreviewParams>(mark);
    assert_eq!(preview[0].new_pazar_preview.as_ref().unwrap()[0].gold, 3);
    // K386: no s2c 0x84/0x06; the pawn's replicated `m_bMerchantState` carries the state.
    let sent = t.h.tcp.drain().await;
    assert!(
        !sent.iter().any(|message| matches!(
            message,
            ro_protocol::TcpMessage::ActorMerchantStateUpdate(_)
        )),
        "{sent:?}"
    );
    let ids = ro_game::player::PlayerActorIds {
        controller: ro_net_ue::NetGuid(801),
        pawn: ro_net_ue::NetGuid(802),
        state: ro_net_ue::NetGuid(803),
    };
    let mut rep = udp::ModularPlayerCharacterCRep::default();
    t.viewer().replicate_remote(&ids, &mut rep);
    assert_eq!(
        rep.m_b_merchant_state.value(),
        Some(&MerchantState::MerchantStateSelling)
    );

    let (partner, name) = (t.partner, t.partner_player().name.clone());
    let owner = t.viewer_pawn();
    t.stall(partner, StallRpc::View { owner: Some(owner) });
    t.stall(partner, StallRpc::Buy { line: 0, count: 2 });
    t.trade_job().unwrap().done.send(Ok(())).unwrap();
    t.h.ack();
    t.stall(partner, StallRpc::StopViewing);
    let looks: Vec<_> = t
        .calls::<pawn::PazaraBakiyorParams>(mark)
        .into_iter()
        .map(|call| (call.bakan_kisi.unwrap(), call.is_bakiyor))
        .collect();
    let named = FString::new(&name);
    assert_eq!(looks, [(named.clone(), true), (named.clone(), false)]);
    let taken = t.calls::<pawn::PazarItemCekilldiParams>(mark);
    assert_eq!(taken.len(), 1);
    assert_eq!(
        (
            taken[0].item_id,
            taken[0].count,
            taken[0].ceken_kisi.clone()
        ),
        (Some(POTION.0), Some(2), Some(named))
    );
    let mark = t.mark();
    t.rpc(&pawn::ServerGetPazarItemParams {});
    let own = t.calls::<pawn::ClinetPazarItemRecvParams>(mark);
    assert_eq!(own[0].pazar_itemler.as_ref().unwrap()[0].items.amount, 3);
}

/// `late_observer_sees_the_stall`: the records a player that comes later is given hold the stall.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn who_comes_later_reads_the_stall() {
    let mut t = beside_a_stall().await;
    let entry = t.partner_player().remote_full_entry().unwrap();
    let body = entry.character.full_body.unwrap();
    assert_eq!(body.merchant_state, MerchantState::MerchantStateSelling);
    let ids = ro_game::player::PlayerActorIds {
        controller: ro_net_ue::NetGuid(901),
        pawn: ro_net_ue::NetGuid(902),
        state: ro_net_ue::NetGuid(903),
    };
    let mut rep = udp::ModularPlayerCharacterCRep::default();
    t.partner_player().replicate_remote(&ids, &mut rep);
    assert_eq!(
        rep.m_b_merchant_state.value(),
        Some(&MerchantState::MerchantStateSelling)
    );
    let preview = rep.pazar_preview_item.value().unwrap().clone();
    let seen: Vec<_> = preview.iter().map(|p| (p.item_id, p.gold)).collect();
    assert_eq!(seen, [(POTION.0, 3), (SWORD.0, 90)]);
    // It ends for them too.
    let partner = t.partner;
    t.stall(partner, StallRpc::Close);
    t.partner_player().replicate_remote(&ids, &mut rep);
    assert_eq!(
        rep.m_b_merchant_state.value(),
        Some(&MerchantState::MerchantStateNone)
    );
    assert_eq!(rep.pazar_preview_item.value(), Some(&Vec::new()));
}

/// The official guide of Inferno Temple (F 18698): trade and market are closed from the Join until the move into the
/// room and open again with Cancel. K410 (8): only an event whose settings lock the market (Inferno Temple,
/// `locks_market`) closes it; a registrant of Crystal Fortress War still buys and opens a stall. Trade stays refused
/// for every registration (G-P4-79).
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn registered_player_cannot_use_the_market() {
    let mut t = beside_a_stall().await;
    let character = t.viewer().character;
    let tell = |t: &mut Trade, notice: RegistrationNotice| {
        t.h.input(InstanceInput::Event(EventInput::Registration {
            character,
            notice,
        }));
        t.h.clock.advance(Duration::from_secs(3));
        t.h.ack();
    };
    let registered = |event: &str, locks_market: bool| RegistrationNotice::Registered {
        event: event.to_owned(),
        starts_in: 240,
        is_squad: false,
        locks_market,
    };
    let inferno = || registered("Inferno Temple", true);
    let fortress = || registered("Crystal Fortress War", false);
    let over = || RegistrationNotice::Over(RegistrationEnd::Own);
    let may_open = |t: &mut Trade| {
        let mark = t.mark();
        t.rpc(&pawn::AskServerIfPazarCreationAllowedParams {});
        t.calls::<pawn::ClientPazarCreationNotAllowedParams>(mark)
            .is_empty()
    };
    assert!(
        may_open(&mut t),
        "vacuum guard: the viewer may open a stall here"
    );
    tell(&mut t, inferno());
    assert!(!may_open(&mut t));
    tell(&mut t, over());
    assert!(may_open(&mut t));
    tell(&mut t, fortress());
    assert!(
        may_open(&mut t),
        "a Crystal Fortress registrant may open a stall"
    );
    tell(&mut t, over());
    t.look();
    tell(&mut t, inferno());
    let mark = t.mark();
    t.buy(0, 1);
    assert_eq!(t.refusal(mark), Some(u8::from(Code::UpdatePazar)));
    assert!(t.trade_job().is_none());
    assert_eq!(t.left(), Some(vec![10, 1]));
    tell(&mut t, over());
    tell(&mut t, fortress());
    let mark = t.mark();
    t.buy(0, 1);
    assert_eq!(
        t.refusal(mark),
        None,
        "a Crystal Fortress registrant still buys at a stall"
    );
}

/// Review r2-lifecycle-5 (F 18698, K410 (8)): the market closes for an Inferno Temple registrant from the Join, its own
/// stall too. A stall opened before the Join closes when the registration arrives, and nothing is sold from it.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_stall_opened_before_the_join_closes_with_the_registration() {
    let mut t = beside_a_stall().await;
    let owner = t.partner_player().character;
    assert!(
        t.partner_player().is_occupied(),
        "vacuum guard: its stall is open"
    );
    t.look();
    t.h.input(InstanceInput::Event(EventInput::Registration {
        character: owner,
        notice: RegistrationNotice::Registered {
            event: "Inferno Temple".to_owned(),
            starts_in: 240,
            is_squad: false,
            locks_market: true,
        },
    }));
    t.h.clock.advance(Duration::from_secs(3));
    t.h.ack();
    assert!(!t.partner_player().is_occupied(), "its stall is closed");
    t.buy(0, 1);
    assert!(t.trade_job().is_none(), "nothing is sold");
}

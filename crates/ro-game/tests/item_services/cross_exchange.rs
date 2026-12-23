//! `Server_CrossExchange`: a costume becomes the chosen one of its group, for gold.

use ro_game::item::{ItemInstance, ItemTxnFailure};
use ro_game::player::RuneSlot;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId, ItemSerial};

use crate::{
    BLUE, CLOAKS, NO_COSTUME, OTHER_RACE, OWN_RACE, PRICE, PURSE, RED, Services, WING_GROUP, WINGS,
    asset, flagged, held, inv, rows, services,
};

fn request(slot: u8, given: ItemId, received: ItemId) -> social::ServerCrossExchangeParams {
    social::ServerCrossExchangeParams {
        changer_asset: Some(asset(CLOAKS)),
        main_item_id: Some(given.0),
        itemslot: Some(slot),
        exchange_item_id: Some(received.0),
    }
}

/// The window's answers since `mark`: (code, item given or seconds, slot, item received).
fn results(s: &Services, mark: usize) -> Vec<(u8, i32, u8, i32)> {
    s.controller_calls::<social::ClientCrossExchangeResultParams>(mark)
        .iter()
        .map(|p| {
            (
                p.result_code.unwrap_or(0),
                p.main_item_id.unwrap_or(0),
                p.itemslot.unwrap_or(0),
                p.exchange_item_id.unwrap_or(0),
            )
        })
        .collect()
}

/// K193 (3): everything the old costume carried passes to the new one; nothing becomes permanent or free.
// covers: rpc:SocialSystemComponent_C.Server_CrossExchange rpc:SocialSystemComponent_C.Client_CrossExchangeResult
#[tokio::test]
async fn the_new_costume_keeps_time_binding_runes_and_mark() {
    let mut s = services().await;
    let end = s.now() + jiff::SignedDuration::from_hours(24);
    let rune = RuneSlot {
        is_empty: false,
        is_open: true,
        value: 4,
        ..RuneSlot::default()
    };
    let given = ItemInstance {
        duration: 41,
        flag: ItemFlag::ItemFlagSoulbound,
        expires_at: Some(end),
        remaining_rental_time: 77,
        runes: [rune, RuneSlot::default(), rune, RuneSlot::default()],
        is_test_shop_item: true,
        ..held(1, RED, 1)
    };
    // Free slots lie before it: the new costume stays where the old one lay.
    s.set_items(&[(inv(6), given)]);
    for received in [OWN_RACE, BLUE] {
        s.rest();
        let (mark, before) = (s.mark(), s.item(inv(6)).unwrap());
        s.social_rpc(&request(6, before.item, received));
        assert_eq!(s.item(inv(6)), Some(before), "before the commit");
        assert!(results(&s, mark).is_empty());
        let gold = s.player().gold;
        let record = s.answer(Ok(()));
        let after = s.item(inv(6)).unwrap();
        assert_ne!(after.serial, before.serial, "a new object");
        assert_eq!(
            after,
            ItemInstance {
                serial: after.serial,
                item: received,
                ..given
            }
        );
        assert_eq!(s.items().len(), 1);
        assert_eq!(s.player().gold, Gold(gold.0 - PRICE));
        // EGiveItemType::CrossExchange 19, DeleteOperationItemExchange 13, EGoldLossType::CrossExchange 22.
        assert_eq!(
            rows(&record),
            (
                vec![(before.item.0, -1, 13), (received.0, 1, 19)],
                vec![(-PRICE, 22)]
            )
        );
        assert_eq!(results(&s, mark), [(0, before.item.0, 6, received.0)]);
        let (slots, paid) = s.told(mark);
        assert_eq!(slots, [(6, received.0, 12)]);
        assert_eq!(paid, 1, "the gold is told once");
    }
}

/// The refusals, in the codes the window knows. Nothing changes and nothing is paid.
#[tokio::test]
async fn a_refused_exchange_answers_with_its_code() {
    let mut s = services().await;
    let protected = flagged(held(2, RED, 1), ItemFlag::ItemFlagSealedNone);
    let items = [
        (inv(0), held(1, RED, 1)),
        (inv(1), protected),
        (inv(2), held(3, WINGS, 1)),
        (inv(3), held(4, NO_COSTUME, 1)),
    ];
    s.set_items(&items);
    let other_group = social::ServerCrossExchangeParams {
        changer_asset: Some(asset(WING_GROUP)),
        ..request(0, RED, BLUE)
    };
    for (what, asked, code) in [
        ("another item in the slot", request(0, BLUE, RED), 2),
        ("an empty slot", request(9, RED, BLUE), 2),
        ("a slot outside", request(200, RED, BLUE), 2),
        ("another group", other_group, 2),
        ("an item of another group", request(0, RED, WINGS), 2),
        ("itself", request(0, RED, RED), 2),
        ("no costume", request(3, NO_COSTUME, RED), 2),
        ("a protected one", request(1, RED, BLUE), 2),
        ("another race", request(0, RED, OTHER_RACE), 5),
    ] {
        let mark = s.mark();
        let (given, slot, received) = (
            asked.main_item_id.unwrap(),
            asked.itemslot.unwrap(),
            asked.exchange_item_id.unwrap(),
        );
        s.social_rpc(&asked);
        assert_eq!(results(&s, mark), [(code, given, slot, received)], "{what}");
        s.no_job();
    }
    s.player_mut().gold = Gold(PRICE - 1);
    let mark = s.mark();
    s.social_rpc(&request(0, RED, BLUE));
    assert_eq!(results(&s, mark), [(10, RED.0, 0, BLUE.0)]);
    s.no_job();
    assert_eq!(s.items(), items);
    // A reference without a path names nothing; the costume decides its group.
    s.player_mut().gold = PURSE;
    s.social_rpc(&social::ServerCrossExchangeParams {
        changer_asset: Some(ObjectRef::new(0)),
        ..request(0, RED, BLUE)
    });
    s.answer(Ok(()));
    assert_eq!(s.item(inv(0)).unwrap().item, BLUE);
}

#[tokio::test]
async fn one_exchange_at_a_time_and_one_a_second() {
    let mut s = services().await;
    s.set_items(&[(inv(0), held(1, RED, 1)), (inv(1), held(2, RED, 1))]);
    let mark = s.mark();
    s.social_rpc(&request(0, RED, BLUE));
    s.rest();
    s.social_rpc(&request(1, RED, BLUE));
    assert_eq!(
        results(&s, mark),
        [(4, RED.0, 1, BLUE.0)],
        "one waits: busy"
    );

    // The database refuses it: told as busy, everything as it was.
    let record = s.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(record.gold.unwrap().delta.get(), -PRICE);
    assert_eq!(results(&s, mark)[1..], [(4, RED.0, 0, BLUE.0)]);
    assert_eq!(s.item(inv(0)), Some(held(1, RED, 1)));
    assert_eq!(s.player().gold, PURSE);

    s.social_rpc(&request(0, RED, BLUE));
    s.answer(Ok(()));
    let mark = s.mark();
    s.social_rpc(&request(1, RED, BLUE));
    assert_eq!(results(&s, mark), [(1, 1, 1, BLUE.0)], "wait one second");
    s.rest();
    s.social_rpc(&request(1, RED, BLUE));
    s.answer(Ok(()));
    assert_eq!(results(&s, mark)[1..], [(0, RED.0, 1, BLUE.0)]);
    let serials: Vec<ItemSerial> = s.items().iter().map(|(_, item)| item.serial).collect();
    assert_eq!(serials.len(), 2);
    assert_ne!(serials[0], serials[1]);
}

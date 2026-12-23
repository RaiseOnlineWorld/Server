//! What a protected item refuses and what it allows (K193 (1)), on every path that takes an item from its
//! owner.

use ro_game::item::{
    Counterpart, EconomyReason, Exchange, Give, NewItem, Receive, TxnAction, TxnError, TxnId,
    TxnLimits, TxnRequest, plan,
};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EGiveItemType, EItemDeleteOperationType, ItemFlag};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tcp::ServerMoveInventoryStack;

use crate::{BLUE, ORB, POTION, RED, Services, flagged, held, inv, services};

const PROTECTED: ItemFlag = ItemFlag::ItemFlagSealedNone;

/// The item core's answer to `action` for the player as it is.
fn planned(s: &Services, action: TxnAction) -> Result<(), TxnError> {
    let player = s.player();
    let content = crate::content(None, 0);
    plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, crate::CAP),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    )
    .map(|_| ())
}

fn given_away(reason: EconomyReason) -> TxnAction {
    TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give {
            at: inv(0),
            count: 1,
        }],
        gold_delta: 0,
        reason,
        counterpart: Counterpart::None,
    })
}

#[tokio::test]
async fn a_protected_item_is_not_deleted_and_the_player_hears_why() {
    for (flag, kept) in [
        (PROTECTED, true),
        (ItemFlag::ItemFlagSealedSoulbound, true),
        (ItemFlag::ItemFlagSealedSoulboundlock, true),
        (ItemFlag::ItemFlagSoulbound, false),
        (ItemFlag::ItemFlagNone, false),
    ] {
        let mut s = services().await;
        s.set_items(&[(inv(4), flagged(held(1, RED, 1), flag))]);
        let mark = s.mark();
        s.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(4) });
        let told = s.pawn_calls::<pawn::DestroyInventoryStackClinetParams>(mark);
        assert_eq!(told.len(), 1, "{flag:?}");
        assert_eq!(told[0].succes, !kept, "{flag:?}");
        assert_eq!(s.item(inv(4)).is_some(), kept, "{flag:?}");
        let lines = s.lines().await;
        if kept {
            s.no_job();
            assert!(matches!(&lines[..], [(text, false)] if text.contains("protected")));
        } else {
            s.next_job();
            assert!(lines.is_empty());
        }
        assert_eq!(s.violations("unexpected_message"), 0.0, "normal play");
    }
}

/// Every reason an item leaves its owner for: a protected one leaves when its time is over (K191) or it
/// is registered as a mount or pet (a use, K193 (1), Phase 4 Task 13) and under no other reason, the one
/// of an opened chest included (K198 (2)); its open form leaves under each of them.
#[tokio::test]
async fn the_item_core_lets_a_protected_item_go_when_its_time_is_over_only() {
    use EItemDeleteOperationType as Removal;
    let mut s = services().await;
    let reasons: Vec<EItemDeleteOperationType> = (1..=u8::MAX)
        .filter_map(|code| EItemDeleteOperationType::try_from(code).ok())
        .collect();
    assert!(reasons.len() > 10, "vacuum guard: {}", reasons.len());
    for flag in [
        PROTECTED,
        ItemFlag::ItemFlagSealedSoulbound,
        ItemFlag::ItemFlagSealedNotMerchant,
    ] {
        let mut left = Vec::new();
        for reason in &reasons {
            let action = given_away(EconomyReason::ItemRemoval(*reason));
            s.set_items(&[(inv(0), held(1, RED, 1))]);
            assert_eq!(planned(&s, action.clone()), Ok(()), "{reason:?}");
            s.set_items(&[(inv(0), flagged(held(1, RED, 1), flag))]);
            match planned(&s, action) {
                Ok(()) => left.push(*reason),
                refused => assert_eq!(refused, Err(TxnError::Protected), "{reason:?}"),
            }
        }
        // The end of its time (K191) and its registration as a mount or pet, which is a use (K193
        // (1), Phase 4 Task 13).
        assert_eq!(
            left,
            [
                Removal::DeleteOperationShopAnimal,
                Removal::DeleteOperationExpirationItemTimeOut
            ]
        );
        let opened = EconomyReason::ItemExchange {
            gain: EGiveItemType::ExchangeSystem,
            removal: Removal::DeleteOperationItemExchange,
        };
        let TxnAction::Exchange(chest) = given_away(opened) else {
            panic!("an exchange");
        };
        let chest = TxnAction::Exchange(Exchange {
            receive: vec![Receive::New(NewItem::plain(BLUE, 1, 7))],
            ..chest
        });
        assert_eq!(planned(&s, chest), Err(TxnError::Protected));
        assert_eq!(
            planned(&s, TxnAction::Destroy { at: inv(0) }),
            Err(TxnError::Protected)
        );
        let combined = EconomyReason::ItemService {
            gain: EGiveItemType::ChangeItemModule,
            removal: Removal::DeleteOperationItemExchange,
            fee: None,
        };
        assert_eq!(planned(&s, given_away(combined)), Err(TxnError::Protected));
        assert_eq!(
            planned(
                &s,
                TxnAction::Use {
                    at: inv(0),
                    count: 1
                }
            ),
            Ok(()),
            "using it stays allowed"
        );
    }
}

/// Moving a protected item stays allowed; its time ends it like any other (K191).
#[tokio::test]
async fn a_protected_item_moves_and_ends_by_its_time() {
    let mut s = services().await;
    let soon = s.now() + jiff::SignedDuration::from_secs(5);
    let mut timed = flagged(held(1, RED, 1), PROTECTED);
    timed.expires_at = Some(soon);
    let stack = flagged(held(2, POTION, 5), PROTECTED);
    s.set_items(&[(inv(0), timed), (inv(1), stack), (inv(2), held(3, ORB, 1))]);
    for (old, new) in [(0, 9), (1, 2)] {
        s.h.send_tcp(TcpMessage::ServerMoveInventoryStack(
            ServerMoveInventoryStack {
                new_slot_index: new,
                old_slot_index: old,
            },
        ));
        s.answer(Ok(()));
    }
    assert_eq!(s.item(inv(9)), Some(timed));
    assert_eq!(s.item(inv(2)), Some(stack));
    for _ in 0..7 {
        s.rest();
    }
    s.answer(Ok(()));
    assert_eq!(s.item(inv(9)), None, "its time was over");
    assert_eq!(s.item(inv(2)), Some(stack));
}

/// A chest request that names a slot outside the inventory is a violation; the client sends the slot it
/// opened.
#[tokio::test]
async fn a_chest_slot_outside_the_inventory_is_a_violation() {
    let mut s = services().await;
    let ask = |slot| social::ServerExchangeItemRunParams {
        p_target_npc: None,
        required_item_id: Some(RED.0),
        required_slot: Some(slot),
    };
    s.social_rpc(&ask(3));
    assert_eq!(s.violations("malformed_packet"), 0.0, "an empty slot");
    s.social_rpc(&ask(200));
    assert_eq!(s.violations("malformed_packet"), 1.0);
    s.no_job();
}

/// R-SEC-3, R-PROTO-7 (final review M-3): a request of an item service that names a slot outside the
/// inventory is recorded once, beside its ordinary refusal; one that names a slot of it is not.
#[tokio::test]
async fn a_service_request_for_a_slot_outside_the_inventory_is_recorded() {
    use ro_protocol::rpcs::mmo_player_controller_c as pc;
    let outside = i32::from(ro_game::item::Container::Inventory.slot_count());
    for (index, recorded) in [(outside, 1.0), (outside - 1, 0.0)] {
        let byte = u8::try_from(index).unwrap();
        for request in 0..6 {
            let mut s = services().await;
            match request {
                0 => s.social_rpc(&social::ServerCrossExchangeParams {
                    changer_asset: None,
                    main_item_id: Some(RED.0),
                    itemslot: Some(byte),
                    exchange_item_id: Some(BLUE.0),
                }),
                1 => s.pawn_rpc(&pawn::ServerChangeItemV2Params {
                    item_slot_list: Some(vec![0, index, index]),
                    changer_index: Some(1),
                    bonus_item_slot: Some(-1),
                    is_bonus: false,
                }),
                2 => s.controller_rpc(&pc::ServerKostumRuneItemParams {
                    itemslot: Some(0),
                    scrol_slot: Some(byte),
                }),
                3 => s.controller_rpc(&pc::ServerKostumRuneItemParams {
                    itemslot: Some(byte),
                    scrol_slot: Some(0),
                }),
                4 => s.controller_rpc(&pc::ServerProtectItemParams {
                    itemslot: Some(index),
                    required_item_id: Some(RED.0),
                    protection_password: Some(ro_protocol::FString::new("1234")),
                }),
                _ => s.controller_rpc(&pc::ServerExchangePremiumCouponParams {
                    item_id: Some(810_410_100),
                    itemslot: Some(index),
                }),
            }
            assert_eq!(
                s.violations("malformed_packet"),
                recorded,
                "request {request}, slot {index}"
            );
            s.no_job();
        }
    }
}

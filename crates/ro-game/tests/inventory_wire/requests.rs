//! Bags, logs and clear; the weight push (K99); the consumables: the potion use, the use refusals and
//! the ammunition drawn across stacks.

use super::*;

// ---------------------------------------------------------------- bags, logs, clear

/// `RobBagExpansionSlots` stops on R-PROTO-1 (its `iBagIndex` is read from its name only): it is
/// decoded, logged and not served. A `ServerBagProcess` into a tab whose bag is not worn is served
/// (Phase 4 Task 7, `tests/bags.rs`) and refused without an answer, as officially; nothing changes
/// and nothing is sent.
#[tokio::test]
async fn bag_expansion_removal_is_not_served_and_an_unworn_tab_takes_nothing() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let before = w.state();
    let mark = w.mark();
    w.pawn_rpc(&pawn::ServerBagProcessParams {
        opr: Some(MmoBagInvOpr::InvToBag),
        source_bag_tab: Some(1),
        source_slot_index: Some(0),
        target_slot_index: Some(30),
        amount: Some(40),
    });
    w.pawn_rpc(&pawn::RobBagExpansionSlotsParams {
        i_bag_index: Some(2),
    });
    assert_eq!(w.state(), before);
    assert!(w.calls::<pawn::ClinetBagProcessParams>(mark).is_empty());
    assert_eq!(
        logs.lines("bag operation refused").len(),
        1,
        "{}",
        logs.text()
    );
    assert_eq!(logs.lines("bag expansion removal not served").len(), 1);
    w.no_job();
    // Nothing is answered: no RPC on the pawn or the controller, no TCP record.
    let pc_channel = w.h.pc_channel();
    let calls: Vec<String> = w.h.client.delivered[mark..]
        .iter()
        .filter(|d| !d.open)
        .flat_map(|d| {
            if d.channel == w.pawn {
                ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C)
            } else if d.channel == pc_channel {
                ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C)
            } else {
                Vec::new()
            }
        })
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, _) | ue_client::Item::SubRpc(_, name, _) => {
                Some(name.to_owned())
            }
            _ => None,
        })
        .collect();
    assert!(calls.is_empty(), "{calls:?}");
    assert!(w.h.tcp.drain().await.is_empty());
}

/// `AddDeleteItemLogCPP` is the client's own deletion log: decoded and logged, never applied.
// covers: rpc:ModularPlayerCharacter_C.AddDeleteItemLogCPP
#[tokio::test]
async fn the_client_deletion_log_is_logged_not_applied() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let before = w.state();
    let slot = ro_game::item::wire::slot_info(&w.player().slot_record(inv(1)).unwrap());
    w.pawn_rpc(&pawn::AddDeleteItemLogCppParams {
        slot_index: Some(1),
        item_slot_info: Some(slot),
        item_slot_info_new: Some(ro_game::item::wire::slot_info(
            &ro_game::player::ItemSlot::default(),
        )),
        delete_type: Some(EItemDeleteType::Inv),
        delete_operation_type: Some(EItemDeleteOperationType::DeleteOperationUserSelf),
    });
    assert_eq!(w.state(), before);
    let lines = logs.lines("client item deletion log (not applied)");
    assert_eq!(lines.len(), 1, "{}", logs.text());
    assert!(lines[0].contains("item_serial=2") && lines[0].contains("slot=1"));
    w.no_job();
}

/// `Server_ClearMyInventoryRequest` empties the inventory of a full GM only (a Rearrange, no
/// economy row), answered with `Client_ClearInventoryUser` (own pawn) and `UpdateInventory`;
/// anyone else is refused as an unauthorized GM call.
// covers: rpc:SocialSystemComponent_C.Server_ClearMyInventoryRequest rpc:SocialSystemComponent_C.Client_ClearInventoryUser
#[tokio::test]
async fn the_inventory_clear_needs_a_full_gm() {
    let mut w = wire().await;
    // The social sub-object exists once the entry is authorised.
    let pc_channel = w.h.pc_channel();
    let bunch = w.h.client.actor_calls(
        pc_channel,
        true,
        &[call(
            &pc::AuthorizeEnterGameParams {},
            &udp::MMO_PLAYER_CONTROLLER_C,
        )],
    );
    w.h.send(&[bunch]);
    let before = w.state();
    w.social_rpc(&social::ServerClearMyInventoryRequestParams {});
    assert_eq!(w.state(), before, "a player is no GM");
    assert_eq!(w.violations("unauthorized_gm"), 1.0);
    w.no_job();

    w.h.instance.player_mut(w.h.viewer).unwrap().authority = Authority::AuthorityGameMaster;
    let mark = w.mark();
    w.social_rpc(&social::ServerClearMyInventoryRequestParams {});
    assert!(w.state().is_empty());
    let job = w.next_job();
    assert_eq!(job.record.ops.len(), 2);
    assert!(job.record.log.is_empty(), "no economy row");
    let pushed = w.calls::<pawn::UpdateInventoryParams>(mark);
    assert_eq!(pushed.len(), 1);
    assert!(
        pushed[0].items_array.as_ref().is_none_or(Vec::is_empty),
        "an empty inventory (an empty array is not sent)"
    );
    let pawn_guid = w.h.session().actor_ids().unwrap().pawn;
    let cleared = |w: &Wire, mark: usize| -> Vec<social::ClientClearInventoryUserParams> {
        w.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == pc_channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::SubRpc(_, "Client_ClearInventoryUser", params) => Some(
                    ue_client::decode::<social::ClientClearInventoryUserParams>(&params),
                ),
                _ => None,
            })
            .collect()
    };
    let answered = cleared(&w, mark);
    assert_eq!(answered.len(), 1);
    assert_eq!(
        answered[0].p_target.as_ref().map(|o| o.net_guid),
        Some(pawn_guid.0)
    );

    // Empty already: the same answer, nothing written (review m-12).
    let mark = w.mark();
    w.social_rpc(&social::ServerClearMyInventoryRequestParams {});
    assert_eq!(cleared(&w, mark).len(), 1, "the same answer form");
    assert_eq!(w.calls::<pawn::UpdateInventoryParams>(mark).len(), 1);
    w.no_job();
}

// ---------------------------------------------------------------- weight

/// Every change of the carried weight pushes s2c 0x12 in the same tick (K99); a change that keeps
/// the weight (a move) pushes nothing.
#[tokio::test]
async fn weight_push_follows_every_weight_change() {
    let mut w = wire().await;
    let full = 40 * POTION_WEIGHT + SWORD_WEIGHT;
    assert_eq!(w.player().weight.carried, full);
    w.h.send_tcp(move_msg(9, 1));
    assert!(
        weight_pushes(&w.h.tcp.drain().await).is_empty(),
        "a move keeps the weight"
    );
    w.next_job().done.send(Ok(())).unwrap();

    w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(9) });
    let pushed = weight_pushes(&w.h.tcp.drain().await);
    let expected = u32::try_from(40 * POTION_WEIGHT).unwrap();
    assert_eq!(pushed, vec![(expected, u32::try_from(MAX_WEIGHT).unwrap())]);
    assert_eq!(w.player().weight.carried, 40 * POTION_WEIGHT);
    w.next_job().done.send(Ok(())).unwrap();

    // A consume (a cast's item, Task 25): one potion less.
    let (player, viewer) = (w.player().clone(), w.h.viewer);
    let txn = ammo(
        &player,
        AmmoKind::Arrow(POTION),
        1,
        &w.content.items,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    w.apply(vec![Effect::ItemTxnNoticed {
        player: viewer,
        txn,
        notice: TxnNotice::Rob,
    }]);
    let pushed = weight_pushes(&w.h.tcp.drain().await);
    assert_eq!(pushed.len(), 1);
    assert_eq!(pushed[0].0, u32::try_from(39 * POTION_WEIGHT).unwrap());
}

/// c2s 0x12 is compared with the server's weights and never trusted: the weights stay, nothing is
/// answered, a mismatch is logged at `debug`.
// covers: tcp:0x12:stat_pair_weight_report
#[tokio::test]
async fn weight_report_is_never_trusted() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let before = w.player().weight;
    w.h.send_tcp(TcpMessage::StatPairWeightReport(StatPairWeightReport {
        item_weight: 0,
        max_weight: 999_999,
    }));
    assert_eq!(w.player().weight, before);
    assert!(w.h.tcp.drain().await.is_empty(), "no answer");
    let lines = logs.lines("client weight report differs");
    assert_eq!(lines.len(), 1, "{}", logs.text());
    assert!(lines[0].contains("client_maximum=999999"));
    // A report that matches logs nothing.
    w.h.send_tcp(TcpMessage::StatPairWeightReport(StatPairWeightReport {
        item_weight: u32::try_from(before.carried).unwrap(),
        max_weight: u32::try_from(before.maximum).unwrap(),
    }));
    assert_eq!(logs.lines("client weight report differs").len(), 1);
}

// ---------------------------------------------------------------- consumables

/// A potion use casts the potion's magic naming its stack and pays nothing yet (Task 25 review I-5:
/// the cast's landing judges and consumes the piece); the consume of a cast's item answers
/// `UpdateInventoryNativeRobItemClinet` with the amount left (a Consume, no economy row), and the
/// last piece clears the slot.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet
#[tokio::test]
async fn potion_use_casts_its_magic_and_its_consume_answers_the_rob_record() {
    let mut w = wire().await;
    let (logs, _guard) = capture_logs();
    let (player, viewer) = (w.player().clone(), w.h.viewer);
    let effects = use_for_magic(
        &player,
        viewer,
        &magic(Some(POTION)),
        &w.content.items,
        Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    assert_eq!(
        effects,
        vec![Effect::CastItemMagic {
            caster: ro_game::unit::UnitRef::Player(viewer),
            magic: POTION_MAGIC,
            at: inv(0),
        }]
    );
    w.apply(effects);
    assert_eq!(w.state()[0], (0, 1, POTION.0, 40), "nothing paid yet");
    let cast = logs.lines("item magic cast queued for the next tick");
    assert_eq!(cast.len(), 1, "{}", logs.text());
    assert!(cast[0].contains("magic_id=30019902"));

    // The consume of the cast's item.
    let mark = w.mark();
    let txn = ammo(
        &player,
        AmmoKind::Arrow(POTION),
        1,
        &w.content.items,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    w.apply(vec![Effect::ItemTxnNoticed {
        player: viewer,
        txn,
        notice: TxnNotice::Rob,
    }]);
    assert_eq!(w.state()[0], (0, 1, POTION.0, 39));
    assert_eq!(
        w.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark),
        vec![pawn::UpdateInventoryNativeRobItemClinetParams {
            // Slot 0 is not sent (the engine's send rule).
            slot: None,
            amount: Some(39),
            is_remove: false
        }]
    );
    let job = w.next_job();
    assert!(matches!(
        job.record.ops[..],
        [ItemOpRecord::Decrement {
            serial: 1,
            by: 1,
            ..
        }]
    ));
    assert!(
        job.record.log.is_empty(),
        "a consume of items writes no row"
    );

    // The last piece clears the slot.
    w.set_items(&[(3, potions(7, 1))]);
    let (player, mark) = (w.player().clone(), w.mark());
    let txn = ammo(
        &player,
        AmmoKind::Arrow(POTION),
        1,
        &w.content.items,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    w.apply(vec![Effect::ItemTxnNoticed {
        player: viewer,
        txn,
        notice: TxnNotice::Rob,
    }]);
    assert!(w.state().is_empty());
    assert_eq!(
        w.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark),
        vec![pawn::UpdateInventoryNativeRobItemClinetParams {
            slot: Some(3),
            amount: None,
            is_remove: true
        }],
        "amount 0 is not sent (the engine's send rule)"
    );
}

/// An unknown or missing item answers `UseItemError(ItemNot = true)`; a locked or expired one
/// `UseItemError(false)`; a magic that uses no item is no item use.
// covers: rpc:ModularPlayerCharacter_C.UseItemError
#[tokio::test]
async fn use_of_an_unknown_or_locked_item_answers_use_item_error() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    let potion = magic(Some(POTION));
    let player = w.player().clone();
    let now = Timestamp::UNIX_EPOCH;
    let items = &w.content.items;
    assert_eq!(
        use_item(&player, viewer, inv(9), &potion, items, now),
        Err(UseError::Missing),
        "an empty slot"
    );
    assert_eq!(
        use_item(&player, viewer, inv(1), &potion, items, now),
        Err(UseError::Missing),
        "not the magic's item"
    );
    assert_eq!(
        use_item(&player, viewer, inv(0), &magic(None), items, now),
        Err(UseError::NotAnItemMagic)
    );
    assert_eq!(
        use_for_magic(&player, viewer, &magic(Some(ARROW)), items, now),
        Err(UseError::Missing),
        "no stack of the item"
    );
    let missing = UseError::Missing.reply();
    assert_eq!(
        missing,
        ItemCall::UseItemError(pawn::UseItemErrorParams { item_not: true })
    );

    // A pending sale locks the stack: a locked item cannot be used (spec 11.4).
    w.start(sell(inv(0), 10, 50), TxnNotice::Rob);
    let sale = w.next_job();
    let player = w.player().clone();
    let locked = use_item(&player, viewer, inv(0), &potion, &w.content.items, now);
    assert_eq!(locked, Err(UseError::Locked(inv(0))));
    assert_eq!(
        locked.unwrap_err().reply(),
        ItemCall::UseItemError(pawn::UseItemErrorParams { item_not: false })
    );
    // The answer reaches the client.
    let mark = w.mark();
    w.apply(vec![Effect::SendItemRpc {
        player: viewer,
        call: missing,
    }]);
    assert_eq!(
        w.calls::<pawn::UseItemErrorParams>(mark),
        vec![pawn::UseItemErrorParams { item_not: true }]
    );
    sale.done.send(Ok(())).unwrap();

    // An expired item.
    let mut expired = potions(9, 5);
    expired.expires_at = Some(Timestamp::from_second(100).unwrap());
    w.set_items(&[(2, expired)]);
    let player = w.player().clone();
    assert_eq!(
        use_item(
            &player,
            viewer,
            inv(2),
            &potion,
            &w.content.items,
            Timestamp::from_second(100).unwrap()
        ),
        Err(UseError::Expired)
    );
}

/// Ammunition (Task 25's arrow skills) draws from the stacks lowest slot first and refuses a draw
/// the free stacks cannot cover.
#[tokio::test]
async fn ammunition_is_drawn_across_stacks_or_refused() {
    let mut w = wire().await;
    w.set_items(&[(0, arrows(1, 2)), (3, arrows(2, 4)), (5, sword(3))]);
    let player = w.player().clone();
    let txn = ammo(
        &player,
        AmmoKind::Arrow(ARROW),
        5,
        &w.content.items,
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap();
    assert_eq!(txn.ops().len(), 2, "both stacks");
    assert_eq!(
        ammo(
            &player,
            AmmoKind::Arrow(ARROW),
            7,
            &w.content.items,
            jiff::Timestamp::UNIX_EPOCH
        ),
        Err(UseError::Txn(TxnError::NotEnoughOf(ARROW)))
    );
    assert_eq!(
        ammo(
            &player,
            AmmoKind::Arrow(ARROW),
            0,
            &w.content.items,
            jiff::Timestamp::UNIX_EPOCH
        ),
        Err(UseError::Txn(TxnError::ZeroCount))
    );
    let viewer = w.h.viewer;
    let mark = w.mark();
    w.apply(vec![Effect::ItemTxnNoticed {
        player: viewer,
        txn,
        notice: TxnNotice::Rob,
    }]);
    assert_eq!(w.state(), vec![(3, 2, ARROW.0, 1), (5, 3, SWORD.0, 1)]);
    let robbed = w.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark);
    assert_eq!(robbed.len(), 2, "every stack that lost pieces");
}

/// Phase 4 Task 20 M-6: the dead and a stall keeper rearrange nothing and each request gets its refusal, so
/// the client is not left waiting; a player that sits or fishes may. No violation: the windows stay open.
#[tokio::test]
async fn the_dead_and_a_stall_keeper_rearrange_nothing() {
    use ro_protocol::enums::{MerchantState, PlayerResHpType};
    type Change = fn(&mut Player);
    let changes: [(&str, Change, bool); 4] = [
        (
            "dead",
            |p| p.activity.posture = PlayerResHpType::PlayerUserDead,
            false,
        ),
        (
            "stall",
            |p| p.activity.merchant = MerchantState::MerchantStateBuying,
            false,
        ),
        (
            "sitting",
            |p| p.activity.posture = PlayerResHpType::PlayerUserSitdown,
            true,
        ),
        (
            "fishing",
            |p| p.activity.posture = PlayerResHpType::PlayerUserIsFish,
            true,
        ),
    ];
    for (what, change, allowed) in changes {
        for request in ["move", "sort", "destroy"] {
            let mut w = wire().await;
            w.set_items(&[(9, sword(1)), (4, sword(2))]);
            change(w.h.instance.player_mut(w.h.viewer).unwrap());
            w.h.tcp.drain().await;
            let (before, mark) = (w.state(), w.mark());
            match request {
                "move" => w.h.send_tcp(move_msg(20, 9)),
                "sort" => w.pawn_rpc(&pawn::InventorySortServerParams {}),
                _ => w.pawn_rpc(&pawn::DestroyInventoryStackParams { slot: Some(9) }),
            }
            assert_eq!(w.state() != before, allowed, "{what}: {request}");
            let answered = match request {
                "move" => w.h.tcp.drain().await.iter().any(|msg| {
                    matches!(
                        msg,
                        TcpMessage::InventoryRefresh(_) | TcpMessage::InventoryMoveStackResult(_)
                    )
                }),
                "sort" => !w.calls::<pawn::UpdateSortInventoryParams>(mark).is_empty(),
                _ => {
                    let told = w.calls::<pawn::DestroyInventoryStackClinetParams>(mark);
                    told.len() == 1 && told[0].succes == allowed
                }
            };
            assert!(answered, "{what}: {request}");
            assert_eq!(w.violations("unexpected_message"), 0.0, "{what}: {request}");
        }
    }
}

/// K193 (1), final review M-7: a full GM's clear keeps the protected items, and its client shows them
/// again after the clear.
#[tokio::test]
async fn the_inventory_clear_keeps_protected_items() {
    let mut w = wire().await;
    let pc_channel = w.h.pc_channel();
    let bunch = w.h.client.actor_calls(
        pc_channel,
        true,
        &[call(
            &pc::AuthorizeEnterGameParams {},
            &udp::MMO_PLAYER_CONTROLLER_C,
        )],
    );
    w.h.send(&[bunch]);
    let sealed = ItemInstance {
        flag: ro_protocol::enums::ItemFlag::ItemFlagSealedNone,
        ..sword(3)
    };
    w.set_items(&[(0, potions(1, 40)), (1, sword(2)), (4, sealed)]);
    w.h.instance.player_mut(w.h.viewer).unwrap().authority = Authority::AuthorityGameMaster;
    for ops in [Some(2), None] {
        let mark = w.mark();
        w.social_rpc(&social::ServerClearMyInventoryRequestParams {});
        assert_eq!(w.state(), [(4, 3, SWORD.0, 1)]);
        match ops {
            Some(ops) => {
                let job = w.next_job();
                assert_eq!(job.record.ops.len(), ops);
                job.done.send(Ok(())).unwrap();
            }
            None => w.no_job(),
        }
        let pushed = w.calls::<pawn::UpdateInventoryParams>(mark);
        let shown: Vec<i32> = pushed[0]
            .items_array
            .iter()
            .flatten()
            .map(|slot| slot.slot_number)
            .collect();
        assert_eq!(shown, [4]);
    }
}

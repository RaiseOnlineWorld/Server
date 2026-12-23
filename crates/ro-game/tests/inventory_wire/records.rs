//! The official records (the five captured move answers, value by value) and the codecs (R-PROTO-8).

use super::*;

// ---------------------------------------------------------------- official records

/// The five move answers of the official session 2026-12-12 (frames 206494, 206587, 206697,
/// 206863, 207059; each a move into an empty slot of a plain stack, reproduced by the peer, R3-01
/// RESOLVED): the server's answer to the same move of the same stack equals the walked record in
/// all 74 fields, the emptied slot with `SlotNumber` -1 (`0xFFFFFFFF`) included. Item numbers,
/// slots and amounts are game data (K125: no id or name). Their byte golden is
/// `item_records_golden` (Phase 4 Task 22, G-P3-43).
#[tokio::test]
async fn official_move_answers_match_the_captured_records() {
    // (new, old, item, amount) of the official records.
    let official = [
        (17, 18, 389_044_000, 2),
        (18, 16, 389_020_000, 32),
        (16, 18, 389_020_000, 32),
        (19, 20, 606_700_000, 1),
        (29, 31, 389_030_000, 5),
    ];
    let mut w = wire().await;
    for (n, (new, old, item, amount)) in official.into_iter().enumerate() {
        let stack = ItemInstance::plain(
            ItemSerial(40 + i64::try_from(n).unwrap()),
            ItemId(item),
            amount,
            0,
        );
        w.set_items(&[(u16::try_from(old).unwrap(), stack)]);
        w.h.send_tcp(move_msg(new, old));
        let answers = move_results(&w.h.tcp.drain().await);
        assert_eq!(
            answers,
            vec![walked_record(
                new,
                old,
                item,
                i32::try_from(amount).unwrap()
            )],
            "official frame of move {new} <- {old}"
        );
        w.next_job().done.send(Ok(())).unwrap();
    }
}

/// One walked s2c 0x30/0x01 record of the official session: a plain stack (serial 0, no flag, no
/// duration, closed rune sockets) in the new slot, the empty record in the old one.
fn walked_record(new: i32, old: i32, item: i32, amount: i32) -> InventoryMoveStackResult {
    let (lock, no_limit, no_flag) = (
        ERuinType::Lock,
        ERuinLimitedSlotType::None,
        ERuinFlagType::None,
    );
    InventoryMoveStackResult {
        new_slot_index: new,
        old_slot_index: old,
        new_slot_amount: amount,
        new_slot_item_flag: ItemFlag::ItemFlagNone,
        new_slot_duration: 0,
        new_slot_expiration_time: 0,
        new_slot_item_num: item,
        new_slot_remaining_rental_time: 0,
        new_slot_serial_num: 0,
        new_slot_slot_number: new,
        new_slot_ruin1_is_slot_empty: false,
        new_slot_ruin1_is_slot_open: false,
        new_slot_ruin1_slot_type: lock,
        new_slot_ruin1_slot_value: 0,
        new_slot_ruin1_limited_slot: no_limit,
        new_slot_ruin1_ruin_flag: no_flag,
        new_slot_ruin1_expiration_time: 0,
        new_slot_ruin2_is_slot_empty: false,
        new_slot_ruin2_is_slot_open: false,
        new_slot_ruin2_slot_type: lock,
        new_slot_ruin2_slot_value: 0,
        new_slot_ruin2_limited_slot: no_limit,
        new_slot_ruin2_ruin_flag: no_flag,
        new_slot_ruin2_expiration_time: 0,
        new_slot_ruin3_is_slot_empty: false,
        new_slot_ruin3_is_slot_open: false,
        new_slot_ruin3_slot_type: lock,
        new_slot_ruin3_slot_value: 0,
        new_slot_ruin3_limited_slot: no_limit,
        new_slot_ruin3_ruin_flag: no_flag,
        new_slot_ruin3_expiration_time: 0,
        new_slot_ruin4_is_slot_empty: false,
        new_slot_ruin4_is_slot_open: false,
        new_slot_ruin4_slot_type: lock,
        new_slot_ruin4_slot_value: 0,
        new_slot_ruin4_limited_slot: no_limit,
        new_slot_ruin4_ruin_flag: no_flag,
        new_slot_ruin4_expiration_time: 0,
        old_slot_amount: 0,
        old_slot_item_flag: ItemFlag::ItemFlagNone,
        old_slot_duration: 0,
        old_slot_expiration_time: 0,
        old_slot_item_num: 0,
        old_slot_remaining_rental_time: 0,
        old_slot_serial_num: 0,
        old_slot_slot_number: -1,
        old_slot_ruin1_is_slot_empty: false,
        old_slot_ruin1_is_slot_open: false,
        old_slot_ruin1_slot_type: lock,
        old_slot_ruin1_slot_value: 0,
        old_slot_ruin1_limited_slot: no_limit,
        old_slot_ruin1_ruin_flag: no_flag,
        old_slot_ruin1_expiration_time: 0,
        old_slot_ruin2_is_slot_empty: false,
        old_slot_ruin2_is_slot_open: false,
        old_slot_ruin2_slot_type: lock,
        old_slot_ruin2_slot_value: 0,
        old_slot_ruin2_limited_slot: no_limit,
        old_slot_ruin2_ruin_flag: no_flag,
        old_slot_ruin2_expiration_time: 0,
        old_slot_ruin3_is_slot_empty: false,
        old_slot_ruin3_is_slot_open: false,
        old_slot_ruin3_slot_type: lock,
        old_slot_ruin3_slot_value: 0,
        old_slot_ruin3_limited_slot: no_limit,
        old_slot_ruin3_ruin_flag: no_flag,
        old_slot_ruin3_expiration_time: 0,
        old_slot_ruin4_is_slot_empty: false,
        old_slot_ruin4_is_slot_open: false,
        old_slot_ruin4_slot_type: lock,
        old_slot_ruin4_slot_value: 0,
        old_slot_ruin4_limited_slot: no_limit,
        old_slot_ruin4_ruin_flag: no_flag,
        old_slot_ruin4_expiration_time: 0,
    }
}

// ---------------------------------------------------------------- codecs (R-PROTO-8)

/// Round trip and malformed input of the inventory TCP records: encode then decode gives the same
/// message; a short frame, a long frame, an unknown sub-opcode and an invalid enum value in the
/// 0x30/0x01 record are refused, never a panic.
#[test]
fn tcp_inventory_records_round_trip_and_refuse_malformed_frames() {
    let request = TcpMessage::ServerMoveInventoryStack(ServerMoveInventoryStack {
        new_slot_index: 17,
        old_slot_index: 18,
    });
    let report = TcpMessage::StatPairWeightReport(StatPairWeightReport {
        item_weight: 230,
        max_weight: 1250,
    });
    let mut player = common::player(&common::warrior_row(), 1);
    let content = content();
    let mut inventory = Inventory::new();
    let mut rune_item = potions(1, 3);
    rune_item.runes[1].is_open = true;
    rune_item.runes[1].value = 200;
    inventory.place(inv(4), rune_item, true).unwrap();
    inventory
        .place(
            inv(6),
            sword(9),
            content.items.get(SWORD).unwrap().is_stack(),
        )
        .unwrap();
    player.inventory = inventory;
    let result = TcpMessage::InventoryMoveStackResult(player.move_result(inv(4), inv(6)).unwrap());
    let refresh = TcpMessage::InventoryRefresh(player.inventory_refresh());
    for (msg, dir) in [
        (&request, Dir::C2S),
        (&report, Dir::C2S),
        (&result, Dir::S2C),
        (&refresh, Dir::S2C),
    ] {
        let mut bytes = Vec::new();
        msg.encode(&mut bytes).unwrap();
        assert_eq!(&decode_tcp(dir, &bytes).unwrap(), msg, "round trip");
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode_tcp(dir, &long).is_err(), "a long frame: {msg:?}");
        if bytes.len() > 2 {
            assert!(
                decode_tcp(dir, &bytes[..bytes.len() - 1]).is_err(),
                "a short frame: {msg:?}"
            );
        }
    }
    // The 0x30/0x01 record is 156 bytes: two 73-byte slots (R3-01).
    let mut bytes = Vec::new();
    result.encode(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 156);
    // An unknown sub-opcode, an invalid item flag (payload offset 14) and an invalid rune type of
    // the first rune of the new slot (offset 45: the eight members end at 43, then the two rune
    // bools) are refused.
    for (offset, value) in [(1, 0x07), (14, 0xF0), (45, 0xF0)] {
        let mut bad = bytes.clone();
        bad[offset] = value;
        assert!(
            decode_tcp(Dir::S2C, &bad).is_err(),
            "byte {offset} = {value:#x} is refused"
        );
    }
    // A rune value beyond one byte does not fit the record: refused, never truncated.
    player.inventory = Inventory::new();
    let mut wide = potions(1, 1);
    wide.runes[0].value = 256;
    player.inventory.place(inv(0), wide, true).unwrap();
    assert!(player.move_result(inv(0), inv(1)).is_err());
}

/// Round trip and malformed input of the inventory RPC parameters: write then read gives the same
/// parameters; a truncated stream is refused, never a panic.
#[test]
fn inventory_rpcs_round_trip_and_refuse_truncated_parameters() {
    fn check<R: Rpc + PartialEq + std::fmt::Debug>(rpc: &R) {
        let mut w = BitWriter::new();
        rpc.write_params(&mut w, &mut ue_client::AnyRefs).unwrap();
        let bits = w.num_bits();
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, bits);
        let back = R::read_params(&mut r, &mut ue_client::AnyRefs).unwrap();
        assert_eq!(&back, rpc, "{}", R::INFO.name);
        if bits > 1 {
            let mut short = BitReader::new(&bytes, bits - 1);
            let read = R::read_params(&mut short, &mut ue_client::AnyRefs);
            assert!(
                read.as_ref().ok() != Some(rpc),
                "{}: a truncated stream is refused or reads another call",
                R::INFO.name
            );
        }
    }
    let slot = ro_game::item::wire::slot_info(&ro_game::player::ItemSlot {
        item_num: POTION.0,
        amount: 3,
        slot_number: 2,
        ..Default::default()
    });
    check(&pawn::DestroyInventoryStackParams { slot: Some(3) });
    check(&pawn::DestroyInventoryStackClinetParams {
        succes: true,
        slot: Some(3),
    });
    check(&pawn::InventorySortServerParams {});
    check(&pawn::InventoryYenileServerParams {});
    check(&pawn::MoveItemFailedParams {});
    check(&pawn::UpdateInventoryParams {
        items_array: Some(vec![slot.clone()]),
    });
    check(&pawn::UpdateSortInventoryParams {
        new_inventory: Some(vec![slot.clone()]),
    });
    check(&pawn::InventoryFullErrorParams {
        why_full: Some(FString::new("Your inventory is full.")),
    });
    check(&pawn::UseItemErrorParams { item_not: true });
    check(&pawn::UpdateInventoryNativeGiveItemParams {
        change_inventtiry_list: Some(vec![slot.clone()]),
        item_num: Some(POTION.0),
        amount: Some(3),
    });
    check(&pawn::UpdateInventoryNativeRobItemClinetParams {
        slot: Some(2),
        amount: Some(1),
        is_remove: false,
    });
    // A zero parameter is not sent (the engine's send rule), so the round trip uses non-zero ones.
    check(&pawn::AddDeleteItemLogCppParams {
        slot_index: Some(2),
        item_slot_info: Some(slot.clone()),
        item_slot_info_new: Some(slot),
        delete_type: Some(EItemDeleteType::Bank),
        delete_operation_type: Some(EItemDeleteOperationType::DeleteOperationUserSelf),
    });
    check(&pawn::ServerBagProcessParams {
        opr: Some(MmoBagInvOpr::InvToBag),
        source_bag_tab: Some(1),
        source_slot_index: Some(2),
        target_slot_index: Some(3),
        amount: Some(4),
    });
    check(&pawn::RobBagExpansionSlotsParams {
        i_bag_index: Some(1),
    });
    check(&social::ServerClearMyInventoryRequestParams {});
    check(&social::ClientClearInventoryUserParams {
        p_target: Some(ObjectRef::new(12)),
    });
}

/// A malformed inventory call from the client (its parameters cut short) is a violation and
/// changes nothing (R-PROTO-7).
#[tokio::test]
async fn a_malformed_inventory_call_is_a_violation() {
    let mut w = wire().await;
    let before = w.state();
    let channel = w.h.pawn_channel();
    // A destroy whose slot parameter is cut after its send bit.
    let mut field = call(
        &pawn::DestroyInventoryStackParams { slot: Some(1) },
        &udp::MODULAR_PLAYER_CHARACTER_C,
    );
    let bits = field.num_bits();
    let bytes = field.finish(false);
    let mut cut = BitWriter::new();
    let mut r = BitReader::new(&bytes, bits);
    for _ in 0..bits.saturating_sub(20) {
        cut.write_bit(r.read_bit().unwrap());
    }
    field = cut;
    let bunch = w.h.client.actor_calls(channel, false, &[field]);
    w.h.send(&[bunch]);
    assert_eq!(w.state(), before);
    assert!(w.violations("malformed_packet") >= 1.0);
    w.no_job();
}

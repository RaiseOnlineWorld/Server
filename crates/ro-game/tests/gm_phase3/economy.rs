//! The GM item and gold grants: an exchange that is logged, the gold cap and the refusal while the
//! target is offline.

use super::*;

/// D-1, spec 11.4, K133: a GM's give is an Exchange of the item core: the item is locked, the
/// transaction goes to persistence with its economy row (`EGiveItemType::GMCommand`, counterpart
/// `Gm`) in the same job, and the inventory changes only when the commit arrives. The panel's
/// `Server_GmGiveRewardItem` (through World) and the admin API's `give_item` take the same path; a
/// give with a time or runes is not served, an unknown item is refused by the item core.
// covers: rpc:SocialSystemComponent_C.Server_GmGiveRewardItem
#[tokio::test]
async fn give_item_is_an_exchange_and_logged() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let me = g.name();
    g.panel(&[call(
        &social::ServerGmGiveRewardItemParams {
            str_player_name: name(&me),
            item_id: Some(POTION.0),
            i_reward_count: Some(5),
            rune_slot_data: Some(no_runes()),
            i_reward_duration: Some(0),
            expiration_time: Some(0),
            rental_time: Some(0),
            item_flag: Some(0),
        },
        component(),
    )]);
    assert_eq!(g.forwarded().await, Ok(GmOutcome::Accepted));
    assert_eq!(g.potions(), 0, "applied only after the commit");
    let job = g.next_job();
    assert_eq!(job.record.character, g.h.character);
    assert_eq!(
        job.record.counterpart,
        Some(LogCounterpart {
            kind: u8::from(EconomyCounterpartKind::Gm),
            id: None,
        })
    );
    assert!(job.record.gold.is_none());
    assert_eq!(job.record.log.len(), 1);
    match job.record.log[0] {
        EconomyLogEntry::Item {
            item_id,
            amount,
            reason,
            ..
        } => {
            assert_eq!(item_id, POTION.0);
            assert_eq!(amount.get(), 5);
            assert_eq!(reason.get(), i16::from(u8::from(EGiveItemType::GmCommand)));
        }
        other => panic!("an item row, not {other:?}"),
    }
    let mark = g.mark();
    job.done.send(Ok(())).unwrap();
    g.h.tick();
    g.h.ack();
    assert_eq!(g.potions(), 5);
    assert_eq!(
        g.pawn_rpcs::<pawn::UpdateInventoryNativeGiveItemParams>(mark)
            .len(),
        1
    );

    // The admin API's give takes the same path.
    let outcome = g
        .execute(GmCommand::GiveItem {
            character: g.h.character,
            item: POTION,
            count: 2,
        })
        .await;
    assert_eq!(outcome, Ok(GmOutcome::Accepted));
    let job = g.next_job();
    job.done.send(Ok(())).unwrap();
    g.h.tick();
    assert_eq!(g.potions(), 7);

    // A timed give is not served; an unknown item is refused; nothing is queued.
    g.panel(&[call(
        &social::ServerGmGiveRewardItemParams {
            str_player_name: name(&me),
            item_id: Some(POTION.0),
            i_reward_count: Some(1),
            rune_slot_data: Some(no_runes()),
            i_reward_duration: Some(3600),
            expiration_time: None,
            rental_time: None,
            item_flag: None,
        },
        component(),
    )]);
    assert!(
        g.forwards.try_recv().is_err(),
        "a timed give stays in the instance"
    );
    let unknown = g
        .execute(GmCommand::GiveItem {
            character: g.h.character,
            item: ItemId(1),
            count: 1,
        })
        .await;
    assert_eq!(
        unknown,
        Err(GmError::Refused(GmRefusal::Txn(TxnError::UnknownItem(
            ItemId(1)
        ))))
    );
    g.no_item_job();
    assert_eq!(g.potions(), 7);
}

/// Task 29 (live bug 2026-12-21: eleven admin gives were in the server's slots 3, 4 and 23-31 and in
/// none of the client's until a relog). `UpdateInventoryNativeGiveItem` alone writes no slot on the
/// client: its native body hands the list to the event `UpdateInventoryBluePrintGiveItem`, which no
/// Blueprint of the client overrides, so the event's empty native body runs. A give therefore tells
/// every inventory slot it filled with `ClientReceiveLoot(NewItem, false)`, the slot as the server
/// holds it now (the record a purchase is delivered with, observed), then the give record. Read
/// over the wire from the client's side: gives into the gaps of an inventory (slots 1 and 3 between
/// held items) and into a stack.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeGiveItem
// covers: rpc:ModularPlayerCharacter_C.ClientReceiveLoot
#[tokio::test]
async fn an_admin_give_writes_the_slots_it_filled_on_the_client() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    {
        let player = g.h.instance.player_mut(g.h.viewer).unwrap();
        for (slot, serial) in [(0_u16, 501_i64), (2, 502)] {
            let at = SlotRef::new(Container::Inventory, slot).unwrap();
            let held = ItemInstance::plain(ItemSerial(serial), ARMOUR, 1, 100);
            player.inventory.place(at, held, false).unwrap();
        }
    }
    let mut told = Vec::new();
    for (item, count, slot) in [
        (ARMOUR, 1_u32, 1_i32),
        (ARMOUR, 1, 3),
        (POTION, 3, 4),
        (POTION, 2, 4),
    ] {
        let mark = g.mark();
        let outcome = g
            .execute(GmCommand::GiveItem {
                character: g.h.character,
                item,
                count,
            })
            .await;
        assert_eq!(outcome, Ok(GmOutcome::Accepted), "{item:?}");
        g.next_job().done.send(Ok(())).unwrap();
        g.h.tick();
        g.h.ack();
        // The slot as the server holds it now.
        let at = SlotRef::new(Container::Inventory, u16::try_from(slot).unwrap()).unwrap();
        let held = *g
            .player()
            .inventory
            .get(at)
            .expect("the give filled the slot");
        assert_eq!(held.item, item);
        let loot = g.pawn_rpcs::<pawn::ClientReceiveLootParams>(mark);
        let written: Vec<(i32, i32, i32, i64)> = loot
            .iter()
            .map(|call| {
                assert!(!call.picket, "a give is told as a purchase, not a pick-up");
                let s = call.new_item.as_ref().expect("the slot");
                (s.slot_number, s.item_num, s.amount, s.serial_num)
            })
            .collect();
        let serial = if item == POTION { 0 } else { held.serial.0 };
        assert_eq!(
            written,
            vec![(slot, item.0, i32::try_from(held.amount).unwrap(), serial)],
            "one slot record per filled slot, the slot as it is now ({item:?})"
        );
        let given = g.pawn_rpcs::<pawn::UpdateInventoryNativeGiveItemParams>(mark);
        assert_eq!(given.len(), 1, "the give record follows");
        let list: Vec<(i32, i32, i32)> = given[0]
            .change_inventtiry_list
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|s| (s.slot_number, s.item_num, s.amount))
            .collect();
        assert_eq!(list, vec![(written[0].0, written[0].1, written[0].2)]);
        assert_eq!(
            (given[0].item_num, given[0].amount),
            (Some(item.0), Some(i32::try_from(count).unwrap()))
        );
        told.extend(written);
    }
    // Vacuum guard: four gives, four slot records; the stack holds both potion gives.
    assert_eq!(told.len(), 4);
    assert_eq!(g.potions(), 5);
}

/// K129 money enforcement: a GM's gold is an Exchange with its gold row (`EGoldLossType::GMProcess`,
/// counterpart `Gm`); a gain that would pass the carry cap (2,100,000,000) and a loss below 0 are
/// refused, never clamped, and nothing is queued; a gift within the cap is applied after its
/// commit and announced with `ChangeGoldClinetSend`.
#[tokio::test]
async fn give_gold_respects_the_cap() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    g.h.instance.player_mut(g.h.viewer).unwrap().gold = Gold(CAP.0 - 100);
    let over = g
        .execute(GmCommand::GiveGold {
            character: g.h.character,
            amount: Gold(101),
        })
        .await;
    assert_eq!(
        over,
        Err(GmError::Refused(GmRefusal::Txn(TxnError::GoldCap)))
    );
    let below = g
        .execute(GmCommand::GiveGold {
            character: g.h.character,
            amount: Gold(-(CAP.0 - 99)),
        })
        .await;
    assert_eq!(
        below,
        Err(GmError::Refused(GmRefusal::Txn(TxnError::NotEnoughGold)))
    );
    let zero = g
        .execute(GmCommand::GiveGold {
            character: g.h.character,
            amount: Gold(0),
        })
        .await;
    assert_eq!(zero, Err(GmError::OutOfRange("amount")));
    g.no_item_job();
    assert_eq!(g.player().gold, Gold(CAP.0 - 100));

    let within = g
        .execute(GmCommand::GiveGold {
            character: g.h.character,
            amount: Gold(100),
        })
        .await;
    assert_eq!(within, Ok(GmOutcome::Accepted));
    let job = g.next_job();
    assert_eq!(
        job.record.gold.as_ref().map(|c| (c.delta.get(), c.cap)),
        Some((100, CAP.0))
    );
    assert_eq!(
        job.record.counterpart,
        Some(LogCounterpart {
            kind: u8::from(EconomyCounterpartKind::Gm),
            id: None,
        })
    );
    match job.record.log.as_slice() {
        [EconomyLogEntry::Gold { delta, reason }] => {
            assert_eq!(delta.get(), 100);
            assert_eq!(reason.get(), i16::from(u8::from(EGoldLossType::GmProcess)));
        }
        other => panic!("one gold row, not {other:?}"),
    }
    assert_eq!(
        g.player().gold,
        Gold(CAP.0 - 100),
        "applied after the commit"
    );
    let mark = g.mark();
    job.done.send(Ok(())).unwrap();
    g.h.tick();
    g.h.ack();
    assert_eq!(g.player().gold, CAP);
    let changes = g.pawn_rpcs::<pawn::ChangeGoldClinetSendParams>(mark);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].new_gold, changes[0].current_gold),
        (Some(100), Some(u64::try_from(CAP.0).unwrap()))
    );
}

/// An offline character's items and gold never change: the command is refused with "log in first"
/// before anything is planned, so no side door bypasses the instance's item core, the economy log
/// and the anti-dupe rules; nothing is queued.
#[tokio::test]
async fn offline_item_or_gold_change_is_refused() {
    let mut g = gm(Authority::AuthorityGameMaster).await;
    let offline = CharacterId(999_999);
    for command in [
        GmCommand::GiveItem {
            character: offline,
            item: POTION,
            count: 1,
        },
        GmCommand::GiveGold {
            character: offline,
            amount: Gold(500),
        },
    ] {
        let outcome = g.execute(command.clone()).await;
        assert_eq!(outcome, Err(GmError::LogInFirst(offline.0)), "{command:?}");
        let text = outcome.unwrap_err().to_string();
        assert!(text.contains("log in first"), "{text}");
    }
    g.no_item_job();
}

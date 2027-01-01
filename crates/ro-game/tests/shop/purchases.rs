//! Purchases from the NPC's list as Exchanges, with the anti-dupe rules.

use super::*;

// ---------------------------------------------------------------- purchases

// covers: rpc:ModularPlayerCharacter_C.SendServerShopBuying rpc:ModularPlayerCharacter_C.ChangeGoldClinetSend
// covers: rpc:ModularPlayerCharacter_C.ClientReceiveLoot
#[tokio::test]
async fn buy_from_the_npcs_list_deducts_the_price() {
    let mut s = shop().await;
    let mark = s.mark();
    s.buy(&[(POTION, 3)]);
    // Locked first, applied after the commit (D-1): nothing yet.
    let job = s.next_job();
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-600));
    assert_eq!(s.gold(), 1000);
    assert!(s.names(mark).is_empty());
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 400);
    assert_eq!(s.state(), [(0, POTION.0, 3)]);
    // The official order: the gold record, then the received slot (official session §11).
    assert_eq!(s.names(mark), ["ChangeGoldClinetSend", "ClientReceiveLoot"]);
    assert_eq!(s.gold_changes(mark), [(1, 600, 400)]);
    let loot = s.calls::<pawn::ClientReceiveLootParams>(mark);
    let item = loot[0].new_item.as_ref().unwrap();
    assert_eq!((item.item_num, item.amount), (POTION.0, 3));
    assert!(!loot[0].picket);
}

// covers: rpc:ModularPlayerCharacter_C.BuyingError
#[tokio::test]
async fn buy_of_an_item_outside_the_list_is_refused_and_recorded() {
    let mut s = shop().await;
    let mark = s.mark();
    s.buy(&[(UNLISTED, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::ItemNotOffered]);
    assert_eq!(s.violations("unexpected_message"), 1.0);
    s.no_job();
    assert_eq!(s.gold(), 1000);
}

#[tokio::test]
async fn price_times_count_overflow_is_refused() {
    let mut s = shop().await;
    s.set(&[], Gold(2_000_000_000));
    let mark = s.mark();
    // E-5's case: the client would charge 232,704 for 3,068 scrolls worth 4,295,200,000.
    s.buy(&[(SCROLL, 3068)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::TotalAboveCap]);
    assert_eq!(s.violations("unexpected_message"), 1.0);
    s.no_job();
    assert_eq!(s.gold(), 2_000_000_000);
}

#[tokio::test]
async fn buy_without_gold_space_or_weight_answers_the_client_code() {
    let mut s = shop().await;
    // Not enough gold: 6.
    s.set(&[], Gold(199));
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::NotEnoughGold]);
    // No free slot: 7 (every inventory slot holds a sword).
    let full: Vec<(u16, ItemInstance)> = (0..Container::Inventory.slot_count())
        .map(|i| {
            (
                i,
                ItemInstance::plain(ItemSerial(i64::from(i) + 1), SWORD, 1, 0),
            )
        })
        .collect();
    s.set(&full, Gold(1000));
    s.player_mut().weight.maximum = i32::MAX;
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::NoFreeSlot]);
    // The weight: 4 (31 swords of 30 pass 900).
    s.set(&[], Gold(100_000));
    s.player_mut().weight.maximum = 900;
    let mark = s.mark();
    s.buy(&[(SWORD, 1); 31]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::Overweight]);
    s.no_job();
    // None of them is a client violation: a state the client may not have seen yet.
    assert_eq!(s.violations("unexpected_message"), 0.0);
}

#[tokio::test]
async fn double_buy_in_one_tick_never_overdraws() {
    let mut s = shop().await;
    // Gold for exactly one potion.
    s.set(&[], Gold(200));
    let npc = s.npc(MERCHANT);
    let one = buying(npc, &[(POTION, 1)]);
    let mark = s.mark();
    s.pawn_rpcs(&[
        call(&one, &udp::MODULAR_PLAYER_CHARACTER_C),
        call(&one, &udp::MODULAR_PLAYER_CHARACTER_C),
    ]);
    // One exchange is pending; the second request finds the player busy with it.
    let job = s.next_job();
    s.no_job();
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::BuyerBusy]);
    job.done.send(Ok(())).unwrap();
    s.h.tick();
    assert_eq!(s.gold(), 0);
    assert_eq!(s.state(), [(0, POTION.0, 1)]);
    // A third request now has no gold: refused, never below zero.
    let mark = s.mark();
    s.buy(&[(POTION, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::NotEnoughGold]);
    s.no_job();
}

#[tokio::test]
async fn buy_validates_every_line_before_anything_is_applied() {
    let mut s = shop().await;
    let mark = s.mark();
    // The first line is valid, the second is not in the list: nothing is planned.
    s.buy(&[(POTION, 2), (UNLISTED, 1)]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::ItemNotOffered]);
    s.no_job();
    assert!(s.state().is_empty());
    assert_eq!(s.gold(), 1000);
    // Both valid: one exchange with both items.
    s.buy(&[(POTION, 2), (ARROW, 10)]);
    let job = s.next_job();
    assert_eq!(job.record.ops.len(), 2);
    assert_eq!(job.record.gold.map(|g| g.delta.get()), Some(-420));
}

#[tokio::test]
async fn bought_item_lands_in_a_server_chosen_slot() {
    let mut s = shop().await;
    // A potion stack with room in slot 3, slot 0 free: BuyingPacket names no slot.
    s.set(&[(3, stack(1, POTION, 10))], Gold(10_000));
    let mark = s.mark();
    s.buy(&[(POTION, 5), (SWORD, 1)]);
    s.commit();
    // The potions join the stack, the sword takes the first free slot.
    assert_eq!(s.state(), [(0, SWORD.0, 1), (3, POTION.0, 15)]);
    let slots: Vec<(i32, i32, i32)> = s
        .calls::<pawn::ClientReceiveLootParams>(mark)
        .iter()
        .map(|c| {
            let item = c.new_item.as_ref().unwrap();
            (item.slot_number, item.item_num, item.amount)
        })
        .collect();
    assert_eq!(slots.len(), 2);
    assert!(slots.contains(&(3, POTION.0, 15)), "{slots:?}");
    assert!(slots.contains(&(0, SWORD.0, 1)), "{slots:?}");
}

/// Anti-dupe (spec 11.4, K145) on a purchase: a refused commit changes nothing and answers
/// `BuyingError(112)`; an unknown outcome disconnects the player without an answer; a pending one
/// holds the handover until its reply.
#[tokio::test]
async fn a_purchase_keeps_the_anti_dupe_rules() {
    // A refused commit.
    let mut s = shop().await;
    let mark = s.mark();
    s.buy(&[(POTION, 2)]);
    s.next_job()
        .done
        .send(Err(ItemTxnFailure::Conflict))
        .unwrap();
    s.h.tick();
    assert!(s.state().is_empty());
    assert_eq!(s.gold(), 1000);
    assert!(!s.player().inventory.has_locks());
    assert_eq!(s.player().inventory.reserve().gold_out, 0);
    assert_eq!(s.names(mark), ["BuyingError"]);
    assert_eq!(s.buying_errors(mark), [BuyingErrorCode::BuyerBusy]);
    // The gold it held back is free again.
    s.buy(&[(POTION, 5)]);
    s.commit();
    assert_eq!(s.gold(), 0);

    // An unknown outcome: disconnected, nothing announced.
    let mut s = shop().await;
    let mark = s.mark();
    s.buy(&[(POTION, 2)]);
    s.next_job()
        .done
        .send(Err(ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    s.h.tick();
    assert_eq!(s.h.instance.player_count(), 0, "disconnected");
    assert!(s.names(mark).is_empty());

    // A pending purchase holds the handover.
    let mut s = shop().await;
    s.buy(&[(POTION, 2)]);
    let purchase = s.next_job();
    s.h.input(InstanceInput::PlayerLeave {
        character: s.h.character,
        admission: s.h.admission,
        reason: LeaveReason::Transfer,
    });
    assert_eq!(s.h.instance.player_count(), 1, "the handover waits");
    purchase.done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!(s.h.instance.player_count(), 0, "it leaves after the reply");
    // Its final save was queued after the purchase (the writer keeps a character's order), and no
    // transaction follows it.
    let mut saw_final = false;
    while let Ok(job) = s.jobs.try_recv() {
        match job {
            PersistJob::FinalSave { .. } => saw_final = true,
            PersistJob::ItemTxn(_) => panic!("no transaction after the leave"),
            PersistJob::Snapshot(_) | PersistJob::NoticedSnapshot { .. } => {}
            PersistJob::Barrier { .. } => {
                panic!("no fence: the instance reported the leave itself")
            }
            PersistJob::Trade(_) => panic!("nobody traded"),
            PersistJob::Social(_) => panic!("nobody paid a social service"),
            PersistJob::Quest(_) => panic!("nobody has a quest"),
            PersistJob::DetachedPoints { .. } => panic!("no detached stay"),
        }
    }
    assert!(saw_final);
}

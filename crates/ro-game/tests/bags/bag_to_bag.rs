//! Operation 0 `BagToBag`, and the requests no operation serves.

use ro_db::ItemOpRecord;
use ro_game::effect::Effect;
use ro_game::item::Container;
use ro_game::item::bag::{BagRequest, bag_process};
use ro_protocol::enums::{MmoBagInvOpr, PlayerResHpType};

use super::*;

/// Operation 0 moves or swaps any two bag slots (the official handler checks no tab and no bag);
/// nothing merges (K192, `merge.rs`). A slot with itself or two empty slots are answered unchanged with nothing written; an
/// index outside the bags is ignored.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess rpc:ModularPlayerCharacter_C.ClinetBagProcess
#[tokio::test]
async fn bag_to_bag_moves_and_swaps() {
    let mut w = wire().await;
    w.set_items(&[(bag(0, 0), potions(1, 10)), (bag(0, 1), arrows(2, 20))]);
    // Two items change places.
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0)).await;
    assert_eq!(answers.len(), 1);
    assert_eq!(
        w.state(),
        vec![
            (Container::Bag, 0, 2, ARROW.0, 20),
            (Container::Bag, 1, 1, POTION.0, 10)
        ]
    );
    let job = w.next_job();
    assert!(matches!(job.record.ops[..], [ItemOpRecord::Swap { .. }]));
    job.done.send(Ok(())).unwrap();
    // Into an empty slot of tab 3, whose bag is not worn.
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagToBag, 3, 1, 99, 0)).await;
    let a = &answers[0];
    assert_eq!(
        (
            a.source_slot_info.as_ref().unwrap().slot_number,
            a.target_slot_info.as_ref().unwrap().slot_number
        ),
        (-1, 99)
    );
    w.next_job().done.send(Ok(())).unwrap();
    // From an empty slot onto a filled one: the item comes to the source.
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 50, 99, 0)).await;
    assert_eq!(
        answers[0].source_slot_info.as_ref().unwrap().slot_number,
        50
    );
    w.next_job().done.send(Ok(())).unwrap();
    // A slot with itself, two empty slots: answered, nothing written.
    for (source, target) in [(50, 50), (60, 61)] {
        let before = w.state();
        let (answers, texts) = w
            .bag(&request(MmoBagInvOpr::BagToBag, 0, source, target, 0))
            .await;
        assert_eq!((answers.len(), texts.len()), (1, 0), "{source} -> {target}");
        assert_eq!(w.state(), before);
        w.no_job();
    }
    // Outside the bags: ignored.
    for (source, target) in [(100, 0), (0, -1)] {
        let (answers, texts) = w
            .bag(&request(MmoBagInvOpr::BagToBag, 0, source, target, 0))
            .await;
        assert!(
            answers.is_empty() && texts.is_empty(),
            "{source} -> {target}"
        );
        w.no_job();
    }
}

/// Operations 4 and 5 have no official branch; a dead or gathering player's request is ignored.
// covers: rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn unserved_operations_and_a_dead_or_busy_player_are_ignored() {
    let mut w = wire().await;
    let worn_bag = tab0_bag(&w);
    w.set_items(&[
        (bag(0, 0), potions(1, 10)),
        (inv(0), potions(2, 5)),
        worn_bag,
    ]);
    let before = w.state();
    for opr in [MmoBagInvOpr::BagItemRemove, MmoBagInvOpr::None] {
        let (answers, texts) = w.bag(&request(opr, 0, 0, -1, 10)).await;
        assert!(answers.is_empty() && texts.is_empty(), "{opr:?}");
    }
    assert_eq!(w.state(), before);
    w.no_job();
    for posture in [
        PlayerResHpType::PlayerUserDead,
        PlayerResHpType::PlayerUserIsMining,
    ] {
        w.h.instance
            .player_mut(w.h.viewer)
            .unwrap()
            .activity
            .posture = posture;
        let (answers, texts) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0)).await;
        assert!(answers.is_empty() && texts.is_empty(), "{posture:?}");
        assert_eq!(w.state(), before, "{posture:?}: nothing changed");
        w.no_job();
    }
    // Vacuum guard: the same move is served alive and standing.
    w.h.instance
        .player_mut(w.h.viewer)
        .unwrap()
        .activity
        .posture = PlayerResHpType::PlayerUserStanding;
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagToBag, 0, 0, 1, 0)).await;
    assert_eq!(answers.len(), 1, "alive: served");
    w.next_job().done.send(Ok(())).unwrap();
}

/// An item the content lacks is refused with `Item number not found!` in both directions (no such
/// item is ever loaded, so the handler is called with a content table without it).
#[tokio::test]
async fn an_item_the_content_lacks_is_refused_with_its_text() {
    let mut w = wire().await;
    let empty = common::content_builder(common::dorion()).build().unwrap();
    for (held, opr, source, target) in [
        (inv(0), MmoBagInvOpr::InvToBag, 0, 3),
        (bag(0, 3), MmoBagInvOpr::BagtoToInv, 3, 0),
    ] {
        let tab = tab0_bag(&w);
        w.set_items(&[(held, potions(1, 40)), tab]);
        let limits = w.h.instance.txn_limits(w.h.viewer).unwrap();
        let ask = BagRequest::of(&request(opr, 0, source, target, 40));
        let run = |items| bag_process(w.player(), w.h.viewer, &ask, items, &limits, w.now());
        let refused = run(&empty.items);
        let sent: Vec<TcpMessage> = refused
            .into_iter()
            .map(|effect| match effect {
                Effect::SendTcp { msg, .. } => msg,
                other => panic!("{opr:?}: only the text is sent, got {other:?}"),
            })
            .collect();
        assert_eq!(texts(&sent), text(facts::UDP_BAG_TEXT_ITEM_NOT_FOUND));
        // Vacuum guard: with the item's row the same request is planned.
        assert!(matches!(
            run(&w.content.items)[..],
            [Effect::ItemTxnNoticed { .. }]
        ));
    }
}

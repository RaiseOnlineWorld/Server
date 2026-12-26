//! What ends a gathering (Phase 5 Task 15b): a step, a hit at half health or less, a death, a leave, a tool
//! that is gone or broken, a bag that filled up. Every end stands the player up, because the client offers a
//! node to a standing player only.

use std::time::Duration;

use ro_game::instance::LeaveReason;
use ro_game::item::ItemInstance;
use ro_protocol::enums::{EObjectErrorMessageType as Code, MmoObjeStatus, PlayerResHpType};

use crate::gathering::{
    BRANCHES, COPPER, ORE, PICK, TURN_S, ask, at_the_quarry, codes, fill_bag, fill_weight,
    pick_slot, pieces, posture, shown, wait,
};
use crate::{Services, held};

/// What happens, how, and the code that ends the gathering (`None`: the player is told nothing).
type EndCase = (&'static str, fn(&mut Services), Option<Code>);

/// Damage that leaves `health`.
fn hit(s: &mut Services, health: i32) {
    let now = ro_util::Clock::now(&*s.h.clock);
    let unit = &mut s.player_mut().unit;
    unit.health = health;
    unit.combat.last_damage_taken_at = Some(now);
}

/// A logout asked between two ticks while the turn is due: the tick applies the leave before it reads the
/// gatherers' clocks, so the turn starts no transaction beside the leave. The twin run without the leave
/// proves that the turn was due in that tick.
#[tokio::test]
async fn a_logout_asked_while_the_turn_is_due_starts_no_turn() {
    for leaves in [false, true] {
        let mut s = at_the_quarry().await;
        s.social_rpc(&ask(COPPER));
        s.h.clock.advance(Duration::from_secs(TURN_S));
        if leaves {
            s.leave(LeaveReason::Logout);
        }
        s.h.tick();
        if leaves {
            s.no_item_job();
        } else {
            s.next_item_job();
        }
    }
}

/// A player with more than half of its health goes on working when it is hit.
#[tokio::test]
async fn a_hit_above_half_health_does_not_end_the_gathering() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, 3);
    let above = s.player().unit.max_health / 2 + 1;
    hit(&mut s, above);
    wait(&mut s, TURN_S);
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsMining);
    s.next_item_job();
}

#[tokio::test]
async fn every_end_stands_the_player_up_and_takes_no_turn() {
    let cases: [EndCase; 7] = [
        (
            "a step",
            |s| s.player_mut().unit.position.x += 51.0,
            Some(Code::SuccessUnPosses),
        ),
        (
            "a hit",
            |s| {
                let half = s.player().unit.max_health / 2;
                hit(s, half);
            },
            Some(Code::SuccessUnPosses),
        ),
        (
            "a death",
            |s| s.player_mut().activity.posture = PlayerResHpType::PlayerUserDead,
            None,
        ),
        (
            "the tool taken off",
            |s| s.set_items(&[]),
            Some(Code::RequiredItemDataNotFound),
        ),
        (
            "another tool",
            |s| s.set_items(&[(pick_slot(), held(9, PICK, 1))]),
            Some(Code::RequiredItemDataNotFound),
        ),
        (
            "a broken tool",
            |s| {
                let broken = ItemInstance {
                    duration: 0,
                    ..held(1, PICK, 1)
                };
                s.set_items(&[(pick_slot(), broken)]);
            },
            Some(Code::RequiredItemDurationBurned),
        ),
        ("a leave", |s| s.leave(LeaveReason::Logout), None),
    ];
    for (what, happen, code) in cases {
        let mut s = at_the_quarry().await;
        let mark = s.mark();
        s.social_rpc(&ask(COPPER));
        assert_eq!(posture(&s), PlayerResHpType::PlayerUserIsMining, "{what}");
        wait(&mut s, 3);
        happen(&mut s);
        // Seen at once, before the turn would be over.
        s.h.tick();
        wait(&mut s, TURN_S);
        if what == "a leave" {
            // No session is left to be told anything.
            assert!(s.h.instance.player(s.h.viewer).is_none(), "{what}");
            s.no_item_job();
            assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 2), "{what}");
            continue;
        }
        let told: Vec<Code> = [Some(Code::SuccessPosses), code]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(codes(&s, mark), told, "{what}");
        assert_ne!(posture(&s), PlayerResHpType::PlayerUserIsMining, "{what}");
        s.no_item_job();
        assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 2), "{what}");
    }
}

/// The turn that breaks the tool still gives its item; then the gathering ends.
#[tokio::test]
async fn a_tool_that_breaks_ends_the_gathering_after_its_turn() {
    let mut s = at_the_quarry().await;
    let last = ItemInstance {
        duration: 1,
        ..held(1, PICK, 1)
    };
    s.set_items(&[(pick_slot(), last)]);
    let mark = s.mark();
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!(s.item(pick_slot()).unwrap().duration, 0);
    assert!(pieces(&s, ORE) >= 1);
    assert_eq!(
        codes(&s, mark),
        [Code::SuccessPosses, Code::RequiredItemDurationBurned]
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
}

/// At a node that also takes the bare hands, the tool the gathering began with ends it with its own code when it
/// breaks; it does not become the bare hands, which would end it as a tool that is gone (audit C-5).
#[tokio::test]
async fn a_tool_that_breaks_at_a_bare_hand_node_ends_with_its_code() {
    let mut s = at_the_quarry().await;
    let last = ItemInstance {
        duration: 1,
        ..held(1, PICK, 1)
    };
    s.set_items(&[(pick_slot(), last)]);
    let mark = s.mark();
    s.social_rpc(&ask(BRANCHES));
    wait(&mut s, TURN_S + 1);
    s.next_item_job().done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    assert_eq!(s.item(pick_slot()).unwrap().duration, 0);
    assert_eq!(
        codes(&s, mark),
        [Code::SuccessPosses, Code::RequiredItemDurationBurned]
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.no_item_job();
}

/// A bag that filled up meanwhile: the turn goes back to the node, and the player learns nothing.
#[tokio::test]
async fn a_turn_without_room_ends_the_gathering_and_goes_back() {
    let full: fn(&mut Services) = fill_bag;
    let heavy: fn(&mut Services) = fill_weight;
    for (what, fill, code) in [
        ("full", full, Code::InventoryFull),
        ("heavy", heavy, Code::WeightFull),
    ] {
        let mut s = at_the_quarry().await;
        let mark = s.mark();
        s.social_rpc(&ask(COPPER));
        fill(&mut s);
        wait(&mut s, TURN_S + 1);
        assert_eq!(codes(&s, mark), [Code::SuccessPosses, code], "{what}");
        assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding, "{what}");
        s.no_item_job();
        assert_eq!(shown(&s, COPPER), (MmoObjeStatus::WaitPosses, 2), "{what}");
        assert_eq!(pieces(&s, ORE), 0, "{what}");
        let mining = ro_protocol::enums::CraftSytemType::MineCraft;
        assert_eq!(s.player().professions.get(mining).unwrap().experience, 0);
    }
}

/// While the item of a turn waits for its commit the next turn waits with it.
#[tokio::test]
async fn a_turn_waits_for_the_one_before_it() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    let first = s.next_item_job();
    wait(&mut s, TURN_S + 1);
    s.no_item_job();
    assert_eq!(shown(&s, COPPER).1, 1, "one turn is taken");
    first.done.send(Ok(())).unwrap();
    s.h.tick();
    s.h.tick();
    s.next_item_job();
    assert_eq!(shown(&s, COPPER).1, 0);
}

/// A player that leaves while its item waits for the commit still gets it, and no second one.
#[tokio::test]
async fn a_gatherer_on_its_way_out_stops() {
    let mut s = at_the_quarry().await;
    s.social_rpc(&ask(COPPER));
    wait(&mut s, TURN_S + 1);
    assert!(s.player().has_pending_txn(), "the ore waits");
    s.leave(LeaveReason::Logout);
    s.h.tick();
    s.h.tick();
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.next_item_job();
    wait(&mut s, TURN_S + 1);
    s.no_item_job();
}

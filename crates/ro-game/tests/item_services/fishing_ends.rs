//! What ends the fishing (Phase 4 Task 32), and what a catch meets at its limits: a channel without fishing,
//! a swapped or a broken rod, no room, the end of the experience list.

use ro_content::ChannelRule;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::{CraftSytemType, MmoFishingState, PlayerResHpType};
use ro_protocol::rpcs::social_system_component_c as social;

use crate::fishing::{
    CATCH, GIVE, HERRING, HIGH_ROD, ROD, ROD_DURATION, ask, at_the_shore, at_the_shore_with, bait,
    hand, messages, posture, wait, watched,
};
use crate::{Services, held, inv, rows};

#[tokio::test]
async fn a_channel_without_fishing_gives_no_slot() {
    for (is_row_enable, text) in [
        (true, "Fishing System Disabled"),
        (false, "Start Fishing Mode"),
    ] {
        let mut s = at_the_shore_with(ChannelRule {
            is_row_enable,
            is_fishing_disabled: true,
            ..ChannelRule::default()
        })
        .await;
        let mark = s.mark();
        s.social_rpc(&ask(CATCH));
        assert_eq!(messages(&s, mark), [text]);
    }
}

/// Another rod in the hand ends the fishing (`guessed`: the official slot keeps the bonuses of the rod it
/// began with).
#[tokio::test]
async fn a_rod_swapped_while_fishing_ends_it() {
    let mut s = at_the_shore().await;
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    assert_eq!(watched(&s, mark), [MmoFishingState::FishWatch]);
    let other = ItemInstance {
        duration: ROD_DURATION,
        ..held(9, HIGH_ROD, 1)
    };
    s.set_items(&[(hand(), other), (inv(0), bait(2))]);
    wait(&mut s, 6);
    assert_eq!(watched(&s, mark).len(), 1, "no pull");
    assert_eq!(
        messages(&s, mark),
        ["Start Fishing Mode", "Your weapon is not allowed!"]
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    s.no_item_job();
}

/// No room at the catch: the fishing ends with the body's text and nothing is given.
#[tokio::test]
async fn a_catch_without_room_ends_the_fishing() {
    let full: fn(&mut Services) = |s| {
        let mut items = s.items();
        let free = (1..).map_while(|index| SlotRef::new(Container::Inventory, index));
        items.extend(
            (100..)
                .zip(free)
                .map(|(serial, at)| (at, held(serial, ROD, 1))),
        );
        s.set_items(&items);
        s.player_mut().weight.carried = 0;
    };
    let heavy: fn(&mut Services) = |s| {
        let weight = &mut s.player_mut().weight;
        weight.carried = weight.maximum - 4;
    };
    for (what, fill) in [("full", full), ("heavy", heavy)] {
        let mut s = at_the_shore().await;
        let mark = s.mark();
        s.social_rpc(&ask(CATCH));
        wait(&mut s, 11);
        fill(&mut s);
        wait(&mut s, 6);
        assert_eq!(watched(&s, mark).len(), 2, "{what}: the fish is pulled");
        assert_eq!(
            messages(&s, mark),
            [
                "Start Fishing Mode",
                "Your Inventory is full or you have exceeded weight."
            ],
            "{what}"
        );
        assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding, "{what}");
        s.no_item_job();
        assert!(s.items().iter().all(|(_, item)| item.item != HERRING));
    }
}

/// The catch that breaks the rod still gives its fish, then the fishing ends.
#[tokio::test]
async fn a_rod_that_breaks_at_the_catch_ends_the_fishing() {
    let mut s = at_the_shore().await;
    let worn_out = ItemInstance {
        duration: 5,
        ..held(1, ROD, 1)
    };
    s.set_items(&[(hand(), worn_out), (inv(0), bait(3))]);
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    wait(&mut s, 6);
    assert_eq!(s.item(hand()).unwrap().duration, 0);
    assert_eq!(
        messages(&s, mark),
        ["Start Fishing Mode", "Your weapon is not allowed!"]
    );
    assert_eq!(posture(&s), PlayerResHpType::PlayerUserStanding);
    let record = s.answer(Ok(()));
    assert!(matches!(rows(&record).0[..], [(item, _, GIVE)] if item == HERRING.0));
}

/// At the end of the experience list a catch teaches nothing; the total is told.
#[tokio::test]
async fn a_master_angler_learns_nothing_more() {
    let mut s = at_the_shore().await;
    let fishing = CraftSytemType::FishCraft;
    s.player_mut().professions.set_experience(fishing, 1_000);
    // Level 1 is the only level of the list, so the rod still fits.
    let mark = s.mark();
    s.social_rpc(&ask(CATCH));
    wait(&mut s, 11);
    wait(&mut s, 6);
    let told = s.controller_calls::<social::ClientCraftSytemXpParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(
        (told[0].new_xp.unwrap_or(0), told[0].current_xp),
        (0, Some(1_000))
    );
    assert_eq!(
        s.player().professions.get(fishing).unwrap().experience,
        1_000
    );
    assert!(s.player().has_pending_txn(), "the fish is given");
}

//! The loot flow through the instance: the drop at the death, the box, the pick-up's Exchange and
//! its anti-dupe cases (spec §11.4, K145).

use std::time::Duration;

use glam::Vec3;
use ro_content::{BoxMode, ChannelRule, RawBoxLife};
use ro_game::effect::Effect;
use ro_game::instance::{LeaveReason, LootRpc};
use ro_game::item::{Container, ItemTxnFailure, SlotRef};
use ro_game::loot::container::{BoxContents, EntryState};
use ro_game::loot::pickup::LootRefusal;
use ro_game::loot::{GOLD_ITEM, eligible};
use ro_game::npc::NpcKey;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::{EChannelCloseReason, ELootErrorCodes};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId};

use super::{POTION, SWORD, content, harness, later, loot_stat, next_job, the_box};
use crate::remote::{Harness, VIEWER};
use crate::ue_client::call;

/// The viewer kills the monster with one hit of its whole HP.
pub(super) fn kill(h: &mut Harness, npc: NpcKey) {
    let hp = h.instance.npc(npc).unwrap().unit.health;
    let mut effects = vec![Effect::Damage {
        from: UnitRef::Player(h.viewer),
        to: UnitRef::Npc(npc),
        amount: hp,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }];
    h.instance.apply(&mut effects);
    h.ack();
}

/// The client calls the pawn RPC `rpc` (one tick).
pub(super) fn pawn_rpc<R: ro_protocol::rep::Rpc>(h: &mut Harness, rpc: &R) {
    let channel = h.pawn_channel();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
    );
    h.send(&[bunch]);
}

/// `TryToLootBox` of the box (one tick).
pub(super) fn open(h: &mut Harness) {
    let (_, bx) = the_box(h);
    pawn_rpc(
        h,
        &pawn::TryToLootBoxParams {
            target_box: Some(ObjectRef::new(bx.net_guid.0)),
        },
    );
}

/// `LootItem(slot)` (one tick).
pub(super) fn take(h: &mut Harness, slot: i32) {
    pawn_rpc(h, &pawn::LootItemParams { slot: Some(slot) });
}

/// The calls of `R` on the pawn's channel since `mark`.
pub(super) fn calls<R: ro_protocol::rep::Rpc>(h: &Harness, mark: usize) -> Vec<R> {
    h.calls_since::<R>(mark, h.pawn_channel())
}

/// The entries of `player`'s list in the only box: item, count, state.
pub(super) fn entries(h: &Harness, player: PlayerId) -> Vec<(ItemId, i32, EntryState)> {
    let (_, bx) = the_box(h);
    bx.entries_for(player)
        .iter()
        .map(|e| (e.drop.item, e.drop.count, e.state))
        .collect()
}

#[tokio::test]
async fn drop_is_rolled_once_at_the_death() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    let viewer = h.viewer;
    kill(&mut h, npc);
    // Gold (money 100) then the potion, the owner the top damager.
    let got = entries(&h, viewer);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].0, GOLD_ITEM);
    assert!((71..=109).contains(&got[0].1), "{got:?}");
    assert_eq!((got[1].0, got[1].1), (POTION, 1));
    // A second credit of the body life rolls nothing more.
    let template = h.instance.npc(npc).unwrap().template;
    let mut effects = vec![Effect::KillCredit {
        npc,
        template,
        owner: Some(viewer),
    }];
    h.instance.apply(&mut effects);
    assert_eq!(h.instance.loot_boxes().count(), 1);
}

#[tokio::test]
async fn box_holds_lean_contents_and_the_serial_is_drawn_at_the_pick_up() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let before = h.instance.player(h.viewer).unwrap().player.inventory.len();
    open(&mut h);
    take(&mut h, 1);
    // Locked, not created: the inventory waits for the commit.
    assert_eq!(
        h.instance.player(h.viewer).unwrap().player.inventory.len(),
        before
    );
    let job = next_job(&mut jobs);
    job.done.send(Ok(())).unwrap();
    h.tick();
    let player = &h.instance.player(h.viewer).unwrap().player;
    let (_, made) = player
        .inventory
        .iter(Container::Inventory)
        .find(|(_, i)| i.item == POTION)
        .unwrap();
    assert_eq!(
        made.serial.0, 5_000,
        "the first serial of the source, drawn at the pick-up"
    );
}

#[tokio::test]
async fn box_life_comes_from_the_template_where_it_is_set() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    assert_eq!(
        bx.expires_at - bx.created_at,
        Duration::from_secs(30),
        "LootBoxLifeMs"
    );
    let mut template = super::world::template();
    template.box_life = RawBoxLife(180.0);
    let (mut h, npc, _jobs) = harness(content(|b| b.npc(template))).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    assert_eq!(bx.expires_at - bx.created_at, Duration::from_secs(180));
}

#[tokio::test]
async fn eligibility_is_one_function() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    assert!(eligible(&bx, h.viewer, bx.created_at));
    assert!(!eligible(&bx, other, bx.created_at));
    assert!(eligible(&bx, other, bx.owner_until));
}

#[tokio::test]
async fn only_the_owner_loots_inside_the_window() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    h.instance
        .loot_request(other, LootRpc::TryToLootBox(ObjectRef::new(bx.net_guid.0)));
    h.instance.loot_request(other, LootRpc::LootItem(1));
    assert!(
        jobs.try_recv().is_err(),
        "nothing for another player inside the window"
    );
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Available);
}

#[tokio::test]
async fn anyone_loots_after_the_window() {
    let mut life = super::world::template();
    life.box_life = RawBoxLife(180.0);
    let (mut h, npc, mut jobs) = harness(content(|b| b.npc(life))).await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    h.instance.player_mut(other).unwrap().weight.maximum = 5000;
    kill(&mut h, npc);
    later(&mut h, Duration::from_secs(31));
    let (_, bx) = the_box(&h);
    h.instance
        .loot_request(other, LootRpc::TryToLootBox(ObjectRef::new(bx.net_guid.0)));
    h.instance.loot_request(other, LootRpc::LootItem(1));
    let _job = next_job(&mut jobs);
    assert!(
        matches!(entries(&h, h.viewer)[1].2, EntryState::Claimed { player } if player == other)
    );
}

#[tokio::test]
async fn loot_from_too_far_is_refused() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    // The viewer walks out of the loot range (and out of the box's view, beyond 150 m).
    let viewer = h.viewer;
    h.move_to(viewer, VIEWER + Vec3::X * 40_000.0);
    later(&mut h, Duration::from_secs(1));
    let mark = h.client.delivered.len();
    open(&mut h);
    assert!(calls::<pawn::OpenLootContainerParams>(&h, mark).is_empty());
}

// covers: rpc:ModularPlayerCharacter_C.TryToLootBox rpc:ModularPlayerCharacter_C.LootItem
// covers: rpc:ModularPlayerCharacter_C.OpenLootContainer rpc:ModularPlayerCharacter_C.DropItemSucces
#[tokio::test]
async fn pick_up_creates_the_item_after_commit_and_empties_the_slot() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let mark = h.client.delivered.len();
    open(&mut h);
    let opened = calls::<pawn::OpenLootContainerParams>(&h, mark);
    assert_eq!(opened.len(), 1);
    let items = opened[0].items_array.clone().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(
        (items[1].item_num, items[1].amount, items[1].slot_number),
        (POTION.0, 1, -1)
    );
    assert!(opened[0].name.is_none() && !opened[0].is_special);
    let mark = h.client.delivered.len();
    take(&mut h, 1);
    assert!(
        calls::<pawn::DropItemSuccesParams>(&h, mark).is_empty(),
        "nothing before the commit"
    );
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    let got = calls::<pawn::ClientReceiveLootParams>(&h, mark);
    assert_eq!(got.len(), 1);
    assert!(got[0].picket);
    assert_eq!(got[0].new_item.as_ref().unwrap().item_num, POTION.0);
    assert_eq!(
        calls::<pawn::DropItemSuccesParams>(&h, mark),
        vec![pawn::DropItemSuccesParams { slot: Some(1) }]
    );
    // Opened again: the taken entry is the empty record.
    let mark = h.client.delivered.len();
    open(&mut h);
    let again = calls::<pawn::OpenLootContainerParams>(&h, mark)[0]
        .items_array
        .clone()
        .unwrap();
    assert_eq!(
        (again[1].item_num, again[1].amount, again[1].slot_number),
        (0, 0, 0)
    );
    // The gold: ChangeGoldClinetSend type 3, then DropItemSucces(0).
    let gold_before = h.instance.player(h.viewer).unwrap().player.gold;
    let mark = h.client.delivered.len();
    take(&mut h, 0);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    let changes = calls::<pawn::ChangeGoldClinetSendParams>(&h, mark);
    assert_eq!(changes[0].type_value, Some(3));
    let gained = h.instance.player(h.viewer).unwrap().player.gold.0 - gold_before.0;
    assert_eq!(changes[0].new_gold, Some(u64::try_from(gained).unwrap()));
}

#[tokio::test]
async fn two_players_looting_one_item_in_one_tick_get_it_once() {
    let mut life = super::world::template();
    life.box_life = RawBoxLife(180.0);
    let (mut h, npc, mut jobs) = harness(content(|b| b.npc(life))).await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    h.instance.player_mut(other).unwrap().weight.maximum = 5000;
    kill(&mut h, npc);
    later(&mut h, Duration::from_secs(31));
    let (_, bx) = the_box(&h);
    let target = ObjectRef::new(bx.net_guid.0);
    let viewer = h.viewer;
    // Both open and take slot 1 in one apply pass.
    for player in [viewer, other] {
        h.instance
            .loot_request(player, LootRpc::TryToLootBox(target.clone()));
    }
    for player in [viewer, other] {
        h.instance.loot_request(player, LootRpc::LootItem(1));
    }
    let job = next_job(&mut jobs);
    assert!(jobs.try_recv().is_err(), "one Exchange only");
    job.done.send(Ok(())).unwrap();
    h.tick();
    let count = |p: PlayerId, h: &Harness| {
        h.instance
            .player(p)
            .unwrap()
            .player
            .inventory
            .iter(Container::Inventory)
            .filter(|(_, i)| i.item == POTION)
            .count()
    };
    assert_eq!(count(viewer, &h) + count(other, &h), 1);
    assert_eq!(entries(&h, viewer)[1].2, EntryState::Taken);
}

#[tokio::test]
async fn full_inventory_keeps_the_item_in_the_box_and_answers_loot_no_room() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    // Every slot of the inventory holds a sword.
    {
        let player = h.instance.player_mut(h.viewer).unwrap();
        for index in 0..Container::Inventory.slot_count() {
            let at = SlotRef::new(Container::Inventory, index).unwrap();
            let sword = ro_game::item::ItemInstance::plain(
                ro_util::ItemSerial(100 + i64::from(index)),
                SWORD,
                1,
                0,
            );
            player.inventory.place(at, sword, false).unwrap();
        }
    }
    open(&mut h);
    take(&mut h, 1);
    assert!(jobs.try_recv().is_err());
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Available);
    assert_eq!(LootRefusal::NoRoom.code(), ELootErrorCodes::LootNoRoom);
}

/// K404 (2), P9-504 (replaces the P9-162 pin that no `LootError` is sent): a pick-up refused for a full inventory
/// is answered with `LootError` and our "no room" text, once, on the pawn's channel.
#[tokio::test]
async fn a_refused_loot_is_answered_with_a_loot_error_call() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    {
        let player = h.instance.player_mut(h.viewer).unwrap();
        for index in 0..Container::Inventory.slot_count() {
            let at = SlotRef::new(Container::Inventory, index).unwrap();
            let sword = ro_game::item::ItemInstance::plain(
                ro_util::ItemSerial(100 + i64::from(index)),
                SWORD,
                1,
                0,
            );
            player.inventory.place(at, sword, false).unwrap();
        }
    }
    let mark = h.client.delivered.len();
    open(&mut h);
    take(&mut h, 1);
    assert!(jobs.try_recv().is_err(), "refused: nothing planned");
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Available);
    let channel = h.pawn_channel();
    let names: Vec<&'static str> = h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| crate::ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
        .filter_map(|item| match item {
            crate::ue_client::Item::Rpc(name, _) | crate::ue_client::Item::SubRpc(_, name, _) => {
                Some(name)
            }
            _ => None,
        })
        .collect();
    // Vacuum guard (R-TEST-3): the channel is read, the box's opening is on it.
    assert!(
        names.contains(&"OpenLootContainer"),
        "the opening is delivered: {names:?}"
    );
    assert_eq!(
        names.iter().filter(|name| **name == "LootError").count(),
        1,
        "one LootError answers the refusal: {names:?}"
    );
    assert_eq!(
        calls::<pawn::LootErrorParams>(&h, mark),
        [pawn::LootErrorParams {
            failed: Some(ro_protocol::ue::SourceText::literal(
                "LootNoRoom",
                "There is no room for this item."
            )),
        }]
    );
}

#[tokio::test]
async fn loot_request_names_the_box_and_the_slot() {
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let malformed = || super::malformed(&metrics);
    let (mut h, npc, mut jobs) = super::harness_with(content(|b| b), Some(&recorder)).await;
    kill(&mut h, npc);
    // An unknown box and a slot without an open box are refused.
    let mark = h.client.delivered.len();
    pawn_rpc(
        &mut h,
        &pawn::TryToLootBoxParams {
            target_box: Some(ObjectRef::new(999_999)),
        },
    );
    take(&mut h, 1);
    assert!(calls::<pawn::OpenLootContainerParams>(&h, mark).is_empty());
    assert!(jobs.try_recv().is_err());
    // A slot beyond the list (it may have changed), and one that no list has: a violation.
    open(&mut h);
    take(&mut h, 7);
    assert_eq!(malformed(), 0.0);
    take(&mut h, -1);
    assert_eq!(malformed(), 1.0);
    assert!(jobs.try_recv().is_err());
}

#[tokio::test]
async fn box_opens_and_closes_as_a_dynamic_actor() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    let from = h.client.delivered.len();
    kill(&mut h, npc);
    h.update();
    let (_, bx) = the_box(&h);
    assert!(bx.net_guid.is_dynamic());
    let opens = h.opens_of(bx.net_guid);
    assert_eq!(opens.len(), 1, "the box opens for the viewer");
    let channel = h.channel_of(bx.net_guid);
    // The life ends: the box goes, its channel closes Destroyed.
    for _ in 0..31 {
        later(&mut h, Duration::from_secs(1));
    }
    assert_eq!(h.instance.loot_boxes().count(), 0, "expired box disappears");
    assert_eq!(
        h.closes_since(channel, from),
        vec![Some(EChannelCloseReason::Destroyed)]
    );
}

#[tokio::test]
async fn box_life_restarts_at_the_owners_first_open_of_a_box_with_content() {
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    later(&mut h, Duration::from_secs(10));
    open(&mut h);
    let (_, bx) = the_box(&h);
    assert!(bx.restarted);
    assert!(bx.expires_at - bx.created_at >= Duration::from_secs(40));
}

#[tokio::test]
async fn box_mode_no_drops_shared_and_per_player() {
    let (mut h, npc, _jobs) =
        harness(content(|b| b.npc_stat(loot_stat(BoxMode::NoDrops, 100.0)))).await;
    kill(&mut h, npc);
    assert_eq!(h.instance.loot_boxes().count(), 0);
    let (mut h, npc, _jobs) = harness(content(|b| {
        b.npc_stat(loot_stat(BoxMode::PerPlayer, 100.0))
    }))
    .await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let BoxContents::PerPlayer(lists) = &bx.contents else {
        panic!("per-player box");
    };
    assert!(lists.contains_key(&h.viewer) && lists.contains_key(&other));
    assert!(!bx.entries_for(other).is_empty());
}

#[tokio::test]
async fn families_180_181_252_never_drop_a_box() {
    for family in [180, 181, 252] {
        let mut stat = loot_stat(BoxMode::Shared, 100.0);
        stat.family_type = Some(ro_content::Stat {
            value: family,
            status: ro_content::ValueStatus::Guessed,
        });
        let (mut h, npc, _jobs) = harness(content(|b| b.npc_stat(stat))).await;
        kill(&mut h, npc);
        assert_eq!(h.instance.loot_boxes().count(), 0, "family {family}");
    }
}

#[tokio::test]
async fn channel_rule_disables_drops() {
    // `IsRowEnable` is about the player helper only: the drop flags of a row count without it.
    let rule = |gold: bool, items: bool, all: bool| ChannelRule {
        is_row_enable: gold,
        is_crafting_disabled: false,
        is_fishing_disabled: false,
        is_all_drop_disabled: all,
        is_item_drop_disabled: items,
        is_gold_drop_disabled: gold,
    };
    let zone = ro_util::ZoneId(super::common::DORION);
    let (mut h, npc, _jobs) = harness(content(|b| {
        b.channel_rule(zone, 1, rule(true, false, false))
    }))
    .await;
    kill(&mut h, npc);
    assert_eq!(
        entries(&h, h.viewer)
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>(),
        [POTION]
    );
    let (mut h, npc, _jobs) = harness(content(|b| {
        b.channel_rule(zone, 1, rule(false, true, false))
    }))
    .await;
    kill(&mut h, npc);
    assert_eq!(
        entries(&h, h.viewer)
            .iter()
            .map(|e| e.0)
            .collect::<Vec<_>>(),
        [GOLD_ITEM]
    );
    let (mut h, npc, _jobs) = harness(content(|b| {
        b.channel_rule(zone, 1, rule(false, false, true))
    }))
    .await;
    kill(&mut h, npc);
    assert_eq!(h.instance.loot_boxes().count(), 0);
}

#[tokio::test]
async fn a_refused_commit_offers_the_entry_again() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    next_job(&mut jobs)
        .done
        .send(Err(ItemTxnFailure::Conflict))
        .unwrap();
    h.tick();
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Available);
    take(&mut h, 1);
    let _again = next_job(&mut jobs);
}

#[tokio::test]
async fn an_unknown_outcome_disconnects_and_never_offers_the_entry_again() {
    let mut life = super::world::template();
    life.box_life = RawBoxLife(180.0);
    let (mut h, npc, mut jobs) = harness(content(|b| b.npc(life))).await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    next_job(&mut jobs)
        .done
        .send(Err(ItemTxnFailure::OutcomeUnknown))
        .unwrap();
    h.tick();
    assert!(
        h.instance.player(h.viewer).is_none(),
        "the player is disconnected (K145)"
    );
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Taken);
}

#[tokio::test]
async fn a_pending_pick_up_holds_the_handover() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    let job = next_job(&mut jobs);
    let character = h.instance.player(h.viewer).unwrap().player.character;
    let admission = h.instance.player(h.viewer).unwrap().admission;
    let mut effects = vec![Effect::Leave {
        character,
        admission,
        reason: LeaveReason::Logout,
    }];
    h.instance.apply(&mut effects);
    assert!(
        h.instance.player(h.viewer).is_some_and(|p| p.is_leaving()),
        "the leave waits"
    );
    job.done.send(Ok(())).unwrap();
    h.tick();
    h.tick();
    assert!(
        h.instance.player(h.viewer).is_none(),
        "it leaves once the pick-up committed"
    );
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Taken);
}

#[tokio::test]
async fn a_box_that_expires_mid_commit_gives_the_item_once() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    let job = next_job(&mut jobs);
    for _ in 0..61 {
        later(&mut h, Duration::from_secs(1));
    }
    assert_eq!(h.instance.loot_boxes().count(), 0, "the box is gone");
    job.done.send(Ok(())).unwrap();
    h.tick();
    let potions = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, i)| i.item == POTION)
        .count();
    assert_eq!(potions, 1);
    // No second Exchange of the entry is ever queued.
    while let Ok(job) = jobs.try_recv() {
        assert!(
            !matches!(job, ro_game::persist::PersistJob::ItemTxn(_)),
            "{job:?}"
        );
    }
}

/// Spec §11.4 ("a refused commit releases the lock and nothing changes"; Task 33 ruling): a
/// pick-up whose player left before its answer (here at the leave's `pending_deadline`) is still
/// settled when the answer arrives. A refusal offers the entry again, a commit takes it, an unknown
/// outcome takes it for good (K145).
#[tokio::test]
async fn a_pick_up_whose_player_left_is_settled_when_its_answer_arrives() {
    // `None`: the writer ends without an answer (`Lost`).
    for (answer, expected) in [
        (Some(Err(ItemTxnFailure::Conflict)), EntryState::Available),
        (Some(Ok(())), EntryState::Taken),
        (Some(Err(ItemTxnFailure::OutcomeUnknown)), EntryState::Taken),
        (None, EntryState::Taken),
    ] {
        let mut life = super::world::template();
        life.box_life = RawBoxLife(180.0);
        let (mut h, npc, mut jobs) = harness(content(|b| b.npc(life))).await;
        kill(&mut h, npc);
        open(&mut h);
        take(&mut h, 1);
        let job = next_job(&mut jobs);
        let viewer = h.viewer;
        let character = h.instance.player(viewer).unwrap().player.character;
        let admission = h.instance.player(viewer).unwrap().admission;
        h.instance.apply(&mut vec![Effect::Leave {
            character,
            admission,
            reason: LeaveReason::Logout,
        }]);
        assert!(h.instance.player(viewer).is_some_and(|p| p.is_leaving()));
        // The leave's deadline passes without an answer: the player leaves without it.
        h.clock.advance(Duration::from_secs(31));
        h.tick();
        assert!(h.instance.player(viewer).is_none(), "{answer:?}: it left");
        assert!(matches!(
            entries(&h, viewer)[1].2,
            EntryState::Claimed { .. }
        ));
        // The answer arrives after the player left (the instance still listens for it).
        assert!(
            !job.done.is_closed(),
            "{answer:?}: nobody waits for the answer"
        );
        match answer {
            Some(answer) => job.done.send(answer).unwrap(),
            None => drop(job.done),
        }
        h.tick();
        assert_eq!(entries(&h, viewer)[1].2, expected, "{answer:?}");
    }
}

/// The bug-only arm of a committed Exchange that does not fit the inventory (re-review m-11): the
/// database holds the pick-up, so its entry is taken, and the player is disconnected (K145).
#[tokio::test]
async fn a_committed_pick_up_that_does_not_fit_takes_its_entry() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    let job = next_job(&mut jobs);
    // The slot the pick-up holds is filled behind its lock (test support only), so the committed
    // pick-up no longer fits.
    let Some(ro_db::ItemOpRecord::Create { at, .. }) = job.record.ops.first() else {
        panic!("the pick-up creates its item: {:?}", job.record.ops);
    };
    let at = SlotRef::new(Container::Inventory, u16::try_from(at.slot_number).unwrap()).unwrap();
    let sword = ro_game::item::ItemInstance::plain(ro_util::ItemSerial(99), SWORD, 1, 0);
    h.instance
        .player_mut(h.viewer)
        .unwrap()
        .inventory
        .place(at, sword, false)
        .unwrap();
    job.done.send(Ok(())).unwrap();
    h.tick();
    assert!(h.instance.player(h.viewer).is_none(), "disconnected");
    assert_eq!(entries(&h, h.viewer)[1].2, EntryState::Taken);
}

#[test]
fn gold_amounts_of_session_b_fit_the_gold_model() {
    // The 17 Mountain Harpie amounts of the official session 2026-12-12 (official-session-mining
    // §12): one `money` explains every amount under gold mode 3: (70..=100 × money) / 100 + 1..=9.
    const AMOUNTS: [i64; 17] = [
        1265, 1164, 1412, 1398, 1267, 1267, 1352, 1185, 1560, 1360, 1229, 1573, 1165, 1246, 1200,
        1247, 1511,
    ];
    let fits = |money: i64| {
        AMOUNTS
            .iter()
            .all(|g| (70 * money / 100 + 1..=100 * money / 100 + 9).contains(g))
    };
    let models: Vec<i64> = (1..=5000).filter(|m| fits(*m)).collect();
    assert!(!models.is_empty());
    // 1564 ..= 1662 (the body truncates: 70 × 1662 / 100 = 1163, + 1 = 1164, the least amount;
    // official-session-mining §12 bounds it at 1661 without the truncation).
    assert_eq!((models[0], *models.last().unwrap()), (1564, 1662));
    let _ = Gold(0);
}

/// The looter's set rows (`m_IncreaseDropRateItem`) and runes (`BOOSTDROPRATE`) each raise the chance of
/// a slot by their percentage of it: a slot of 1 in 10000 fires for a looter whose bonus makes it
/// certain (1 + 1 × 999900 / 100 = 10000), and not for one without (Phase 4 Task 12, review I-3).
#[tokio::test]
async fn the_looters_gear_raises_the_drop_chance() {
    use ro_content::{DropRate, DropReward, DropSlotDef, RuneLayout};
    let rare = |b: ro_content::test_support::ContentBuilder| {
        b.drop_slot(
            crate::world::MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(SWORD),
                rate: Some(DropRate(1)),
                rune_layout: RuneLayout::None,
            },
        )
    };
    for (set, rune, expected) in [(0, 0, 0), (999_900, 0, 1), (0, 999_900, 1)] {
        let (mut h, npc, _jobs) = harness(content(rare)).await;
        let viewer = h.viewer;
        {
            let gear = &mut h.instance.player_mut(viewer).unwrap().derived.gear;
            gear.set.drop_rate = set;
            gear.rune.drop_rate = rune;
        }
        kill(&mut h, npc);
        let swords = entries(&h, viewer)
            .iter()
            .filter(|(item, ..)| *item == SWORD)
            .count();
        assert_eq!(swords, expected, "set {set}, rune {rune}");
    }
}

/// K404 (2), P9-504: a refused pick-up is told with `LootError` in our own short text (a source text, guessed): the
/// second `LootItem` of the same entry, while the first pick-up holds it, is refused as taken. A pick-up that
/// goes on gets none.
// covers: rpc:ModularPlayerCharacter_C.LootError
#[tokio::test]
async fn a_refused_pick_up_is_told_with_its_text() {
    use ro_protocol::ue::SourceText;
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    let mark = h.client.delivered.len();
    take(&mut h, 1);
    assert!(
        calls::<pawn::LootErrorParams>(&h, mark).is_empty(),
        "vacuum guard: the first pick-up goes on"
    );
    take(&mut h, 1);
    assert_eq!(
        calls::<pawn::LootErrorParams>(&h, mark),
        [pawn::LootErrorParams {
            failed: Some(SourceText::literal(
                "LootTaken",
                "This item was taken already."
            )),
        }]
    );
}

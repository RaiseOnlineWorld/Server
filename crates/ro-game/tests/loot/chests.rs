//! A chest is not re-rolled by the room it finds (fix round 1 of Task 30's review, m-9): the room
//! for the chest's largest reward set is checked before any draw, so a refused opening draws
//! nothing and the opening that follows gives what it would have given without the refusal.

use ro_content::{
    ChestChance, ChestLot, DropGroupId, DropMember, DropReward, Expiration, ItemBase, Nation,
};
use ro_game::instance::LootRpc;
use ro_game::item::{Container, ItemInstance, SlotRef, TxnError};
use ro_game::loot::chest::{Opener, RewardRoom, largest_rewards};
use ro_game::persist::PersistJob;
use ro_protocol::enums::ItemFlag;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{TcpMessage, udp};
use ro_util::{ItemId, ItemSerial};
use tokio::sync::mpsc;

use super::{ARROW, CHEST, POTION, SPECIAL, SWORD, content, harness, next_job};
use crate::remote::Harness;
use crate::ue_client;

/// The inventory slot of the chest.
pub(super) const CHEST_SLOT: u8 = 3;

/// A lot of `item` with an independent chance of half (basis points).
pub(super) fn half_chance(slot_number: u16, item: ItemId) -> ChestLot {
    ChestLot {
        slot_number,
        reward: DropReward::Item(item),
        count: Some(1),
        duration: None,
        expiration: None,
        item_flag: ItemFlag::ItemFlagNone,
        nation: Nation::All,
        level_minimum: 0,
        level_maximum: 0,
        chance: Some(ChestChance::BasisPoints(5_000)),
        is_active: true,
    }
}

/// The flow's content and a chest of four lots of half a chance each (16 outcomes).
fn chest_content() -> ro_content::test_support::ContentBuilder {
    content(|b| {
        [SWORD, POTION, ARROW, SPECIAL]
            .into_iter()
            .zip(1..)
            .fold(b, |b, (item, n)| b.chest_lot(CHEST, half_chance(n, item)))
    })
}

/// The viewer holds two chests.
pub(super) fn hold_chests(h: &mut Harness) {
    let player = h.instance.player_mut(h.viewer).unwrap();
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let chests = ItemInstance::plain(ItemSerial(9), CHEST, 2, 0);
    player.inventory.place(at, chests, true).unwrap();
}

fn open_chest(h: &mut Harness) {
    let viewer = h.viewer;
    h.instance.loot_request(
        viewer,
        LootRpc::OpenChest {
            npc: ObjectRef::new(0),
            item: CHEST.0,
            slot: CHEST_SLOT,
        },
    );
}

/// The client's `AuthorizeEnterGame` on its controller (one tick).
pub(super) fn enter_game(h: &mut Harness) {
    let channel = h.pc_channel();
    let call = crate::ue_client::call(
        &ro_protocol::rpcs::mmo_player_controller_c::AuthorizeEnterGameParams {},
        &ro_protocol::udp::MMO_PLAYER_CONTROLLER_C,
    );
    let bunch = h.client.actor_calls(channel, true, &[call]);
    h.send(&[bunch]);
}

/// The `ResultCode`s of `Client_ExchangeItemRunResult` (on the controller's `SocialSystemComponent`)
/// since the client's delivery `mark`; an absent code is 0 (the engine does not send a zero).
pub(super) fn chest_results(h: &Harness, mark: usize) -> Vec<u8> {
    let channel = h.pc_channel();
    h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| crate::ue_client::items(d, &ro_protocol::udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            crate::ue_client::Item::Rpc(name, params)
            | crate::ue_client::Item::SubRpc(_, name, params)
                if name == social::ClientExchangeItemRunResultParams::INFO.name =>
            {
                Some(
                    crate::ue_client::decode::<social::ClientExchangeItemRunResultParams>(&params)
                        .result_code
                        .unwrap_or(0),
                )
            }
            _ => None,
        })
        .collect()
}

/// The item changes of the next queued Exchange.
fn made(jobs: &mut mpsc::Receiver<PersistJob>) -> String {
    format!("{:?}", next_job(jobs).record.ops)
}

// covers: rpc:SocialSystemComponent_C.Server_ExchangeItemRun
#[tokio::test]
async fn a_refused_chest_draws_nothing_and_the_retry_gives_the_same_rewards() {
    let (mut refused, _, mut refused_jobs) = harness(chest_content()).await;
    let (mut direct, _, mut direct_jobs) = harness(chest_content()).await;
    hold_chests(&mut refused);
    hold_chests(&mut direct);
    // No weight room: refused, nothing planned.
    let viewer = refused.viewer;
    refused.instance.player_mut(viewer).unwrap().weight.maximum = 0;
    open_chest(&mut refused);
    assert!(refused_jobs.try_recv().is_err(), "refused");
    // With room again, the opening gives what the same opening gives without the refusal.
    refused.instance.player_mut(viewer).unwrap().weight.maximum = 5000;
    open_chest(&mut refused);
    open_chest(&mut direct);
    assert_eq!(made(&mut refused_jobs), made(&mut direct_jobs));
}

/// The last chest is used up by its opening: the client is told to clear its slot beside the list with
/// the reward (`UpdateInventory` writes filled slots only).
#[tokio::test]
async fn a_used_up_chest_disappears_from_the_client_too() {
    let certain = ChestLot {
        chance: Some(ChestChance::BasisPoints(10_000)),
        ..half_chance(1, SWORD)
    };
    let (mut h, _, mut jobs) = harness(content(|b| b.chest_lot(CHEST, certain))).await;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let viewer = h.viewer;
    let player = h.instance.player_mut(viewer).unwrap();
    let chest = ItemInstance::plain(ItemSerial(9), CHEST, 1, 0);
    player.inventory.place(at, chest, true).unwrap();
    player.weight.maximum = 5000;
    let mark = h.client.delivered.len();
    open_chest(&mut h);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    let inventory = &h.instance.player(viewer).unwrap().player.inventory;
    assert!(inventory.get(at).is_none(), "vacuum guard: used up");
    assert_eq!(inventory.len(), 1, "vacuum guard: the reward");
    let pawn_channel = h.pawn_channel();
    let removed: Vec<(Option<i32>, bool)> = h
        .calls_since::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark, pawn_channel)
        .into_iter()
        .map(|r| (r.slot, r.is_remove))
        .collect();
    assert_eq!(removed, [(Some(i32::from(CHEST_SLOT)), true)]);
}

/// K198 (2): a protected chest is not opened. Nothing is drawn or used, and the player hears why; the
/// same chest opens when its protection is gone.
#[tokio::test]
async fn a_protected_chest_is_not_opened() {
    let (mut h, _, mut jobs) = harness(chest_content()).await;
    let (mut open, _, mut open_jobs) = harness(chest_content()).await;
    for (h, flag) in [
        (&mut h, ItemFlag::ItemFlagSealedNone),
        (&mut open, ItemFlag::ItemFlagNone),
    ] {
        let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
        let viewer = h.viewer;
        let player = h.instance.player_mut(viewer).unwrap();
        let chests = ItemInstance {
            flag,
            ..ItemInstance::plain(ItemSerial(9), CHEST, 2, 0)
        };
        player.inventory.place(at, chests, true).unwrap();
        player.weight.maximum = 5000;
    }
    // The client's own entry (`AuthorizeEnterGame`) makes the controller's `SocialSystemComponent`, on
    // which the wheel's result travels: before it the server writes no call there. A client can only
    // spin the wheel through that component, so it always exists then.
    enter_game(&mut h);
    h.tcp.drain().await;
    let mark = h.client.delivered.len();
    open_chest(&mut h);
    assert!(jobs.try_recv().is_err(), "refused");
    h.tick();
    // The wheel gets its result and no chat line: RE8-14's code 3 for every refusal but a busy or dead
    // player and a full bag (the mapping is ours).
    assert_eq!(chest_results(&h, mark), [3]);
    let lines = h
        .tcp
        .drain()
        .await
        .into_iter()
        .filter(|msg| matches!(msg, TcpMessage::WriteLogFromServer(_)))
        .count();
    assert_eq!(lines, 0, "no chat line beside the wheel's result");
    // Without the protection it opens, with the roll the refusal did not draw.
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let viewer = h.viewer;
    let player = h.instance.player_mut(viewer).unwrap();
    let protected = player.inventory.get(at).copied().unwrap();
    let mut inventory = ro_game::item::Inventory::new();
    let chests = ItemInstance {
        flag: ItemFlag::ItemFlagNone,
        ..protected
    };
    inventory.place(at, chests, true).unwrap();
    player.inventory = inventory;
    open_chest(&mut h);
    open_chest(&mut open);
    assert_eq!(made(&mut jobs), made(&mut open_jobs));
}

#[test]
fn chest_opening_is_one_exchange_of_chest_for_rewards() {
    let content = super::item_content(|b| {
        b.chest_lot(
            CHEST,
            ChestLot {
                slot_number: 1,
                reward: DropReward::Item(SWORD),
                count: Some(1),
                duration: None,
                expiration: None,
                item_flag: ItemFlag::ItemFlagNone,
                nation: Nation::All,
                level_minimum: 0,
                level_maximum: 0,
                chance: Some(ChestChance::BasisPoints(10_000)),
                is_active: true,
            },
        )
        .chest_lot(
            CHEST,
            ChestLot {
                slot_number: 2,
                reward: DropReward::Item(POTION),
                count: Some(1),
                duration: None,
                expiration: None,
                item_flag: ItemFlag::ItemFlagNone,
                nation: Nation::All,
                level_minimum: 0,
                level_maximum: 0,
                chance: None,
                is_active: true,
            },
        )
    });
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 5000;
    let at = SlotRef::new(Container::Inventory, 3).unwrap();
    player
        .inventory
        .place(
            at,
            ro_game::item::ItemInstance::plain(ro_util::ItemSerial(9), CHEST, 2, 0),
            true,
        )
        .unwrap();
    let txn = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || 1,
    )
    .unwrap();
    assert_eq!(txn.class(), ro_game::item::TxnClass::Exchange);
    // One piece of the chest given, the sword received; the lot without a chance never gives.
    let ops = txn.ops();
    assert!(
        ops.iter().any(
            |op| matches!(op, ro_game::item::ItemOp::SetAmount { at: a, to: 1, .. } if *a == at)
        )
    );
    assert!(ops.iter().any(
        |op| matches!(op, ro_game::item::ItemOp::Create { instance, .. } if instance.item == SWORD)
    ));
    assert!(!ops.iter().any(
        |op| matches!(op, ro_game::item::ItemOp::Create { instance, .. } if instance.item == POTION)
    ));
}

/// P9-165 (`docs/phase-9/re-p9-165-exchange-resultcode.md`): `Client_ExchangeItemRunResult.ResultCode`
/// is a plain byte that `WBP_ExchangeItem.ExchangeResult` switches on over 0 to 5, one success and
/// the failure texts. The number of each text is the bytecode trace of that switch (RE8-14,
/// `docs/phase-4/re-fortune-teller-exchange.md`, re-traced 2026-12-24): 0 success, 1 "You are busy or
/// dead, cannot use exchange system.", 2 "Your inventory was full or weight has maximum exceeded.",
/// 3/4/5 "Item materials do not match!". "Item do not match!" is the client's own pre-check
/// (`CanExchangeItem`) before any request, so no code of ours stands for it. Pinned: each outcome's
/// byte, every byte inside the switch, and which refusal of the opening's plan gets which outcome
/// (that choice is ours, `guessed`).
#[test]
fn chest_results_carry_the_codes_of_the_clients_exchange_result_switch() {
    use ro_game::loot::chest::ChestResult;

    let codes = [
        (ChestResult::Success, 0_u8),
        (ChestResult::BusyOrDead, 1),
        (ChestResult::BagFullOrWeight, 2),
        (ChestResult::Mismatch, 3),
        (ChestResult::NotAChest, 4),
    ];
    for (result, code) in codes {
        assert_eq!(result.code(), code, "{result:?}");
        assert!(code <= 5, "{result:?}: inside the client's 0..=5 switch");
    }
    assert_eq!(codes.len(), 5, "vacuum guard: success and four refusals");
    let at = SlotRef::new(Container::Inventory, 0).unwrap();
    let refusals = [
        (TxnError::NoRoom, ChestResult::BagFullOrWeight),
        (TxnError::Overweight, ChestResult::BagFullOrWeight),
        (TxnError::SlotLocked(at), ChestResult::BusyOrDead),
        (TxnError::EmptySlot(at), ChestResult::Mismatch),
        (TxnError::NotEnough(at), ChestResult::Mismatch),
        (TxnError::NotEnoughOf(CHEST), ChestResult::Mismatch),
        // P11-053: the official server answers 4 to an item that is no chest (recording of 2026-12-25).
        (TxnError::NotAChest(SWORD), ChestResult::NotAChest),
    ];
    for (error, result) in refusals {
        assert_eq!(ChestResult::of_refusal(error), result, "{error:?}");
        assert_ne!(
            ChestResult::of_refusal(error),
            ChestResult::Success,
            "{error:?}: a refusal is never code 0"
        );
    }
}

#[test]
fn a_chest_without_room_is_refused_before_its_seed_is_drawn() {
    let content = super::item_content(|b| {
        [SWORD, POTION]
            .into_iter()
            .zip(1..)
            .fold(b, |b, (item, n)| b.chest_lot(CHEST, half_chance(n, item)))
    });
    let opener = Opener {
        nation: Nation::All,
        level: 1,
    };
    // K294: one reward per opening, so one slot and the heavier item's weight (1 each).
    assert_eq!(
        largest_rewards(CHEST, &content, opener),
        RewardRoom {
            slots: 1,
            weight: 1
        }
    );
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 0;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
        .unwrap();
    let mut drawn = 0;
    let refused = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    );
    assert!(matches!(refused, Err(TxnError::Overweight)), "{refused:?}");
    assert_eq!(drawn, 0, "no seed drawn for a refused opening");
    player.weight.maximum = 5000;
    let opened = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    );
    assert!(opened.is_ok());
    assert_eq!(drawn, 1);
}

/// P11-053: a request that names an item without an exchange group (an equipment piece) is answered with
/// `ResultCode` 4, as the official server did on 2026-12-25 (`docs/phase-11/p11-d-recordings-sweep.md`);
/// nothing is planned. A slot that holds another item than the one named stays code 3.
// covers: rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult
#[tokio::test]
async fn an_item_that_is_no_chest_is_answered_with_code_4() {
    let (mut h, _, mut jobs) = harness(chest_content()).await;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    let viewer = h.viewer;
    let player = h.instance.player_mut(viewer).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), SWORD, 1, 0), true)
        .unwrap();
    player.weight.maximum = 5000;
    enter_game(&mut h);
    h.tcp.drain().await;
    let mark = h.client.delivered.len();
    let ask = |h: &mut Harness, item: ItemId| {
        let viewer = h.viewer;
        h.instance.loot_request(
            viewer,
            LootRpc::OpenChest {
                npc: ObjectRef::new(0),
                item: item.0,
                slot: CHEST_SLOT,
            },
        );
        h.tick();
    };
    ask(&mut h, SWORD);
    assert!(jobs.try_recv().is_err(), "nothing planned");
    assert_eq!(chest_results(&h, mark), [4]);
    // The slot holds the sword, the request names the chest: the materials do not match.
    let mark = h.client.delivered.len();
    ask(&mut h, CHEST);
    assert!(jobs.try_recv().is_err(), "nothing planned");
    assert_eq!(chest_results(&h, mark), [3]);
}

#[tokio::test]
async fn a_dead_player_opens_no_chest() {
    // Review n-7: like `TryToLootBox` and `LootItem`, the chest request of a dead player is refused.
    let (mut h, _, mut jobs) = harness(chest_content()).await;
    hold_chests(&mut h);
    let viewer = h.viewer;
    let now = ro_util::Clock::now(h.clock.as_ref());
    h.instance.player_mut(viewer).unwrap().unit.life = ro_game::unit::Life::Dead { since: now };
    open_chest(&mut h);
    assert!(
        jobs.try_recv().is_err(),
        "nothing planned for a dead player"
    );
    h.instance.player_mut(viewer).unwrap().unit.life = ro_game::unit::Life::Alive;
    open_chest(&mut h);
    let _opened = next_job(&mut jobs);
}

/// P9-302 (audit B-1): a reward whose `item_expiration` counts minutes ends that many minutes after the
/// opening (`exchange_reward.md`, verified: below 10,000,000 the minutes after the item is received, E-8),
/// as a picked-up and a crafted item do; a lot's own expiry and a group member's alike. An absolute end (a
/// Unix time) is kept as it is.
#[tokio::test]
async fn a_timed_chest_reward_ends_its_minutes_after_the_opening() {
    // 21,600 minutes (15 days): 66 of the 86 timed rows of client 17.0.0.
    const FIFTEEN_DAYS: u32 = 21_600;
    const SECONDS_PER_MINUTE: i64 = 60;
    // A Unix time in seconds (from 10,000,000 on, E-8).
    const END: u32 = 1_900_000_000;
    let always = Some(ChestChance::BasisPoints(10_000));
    let timed = |expiration| ChestLot {
        expiration: Some(expiration),
        ..lot(1, DropReward::Item(SWORD), Some(1), always)
    };
    let timed_member = DropMember {
        expiration: Expiration::Minutes(FIFTEEN_DAYS),
        ..member(POTION, 2)
    };
    let after_minutes = Some(i64::from(FIFTEEN_DAYS) * SECONDS_PER_MINUTE);
    let cases = [
        (
            "an item lot",
            timed(Expiration::Minutes(FIFTEEN_DAYS)),
            SWORD,
            after_minutes,
        ),
        (
            "a group member",
            lot(1, DropReward::Group(GROUP), None, always),
            POTION,
            after_minutes,
        ),
        (
            "an absolute end",
            timed(Expiration::UnixSeconds(END)),
            SWORD,
            None,
        ),
    ];
    let mut checked = 0;
    for (case, chest_lot, reward, seconds_after) in cases {
        let (mut h, _, mut jobs) = harness(content(|b| {
            b.chest_group(GROUP, vec![timed_member])
                .chest_lot(CHEST, chest_lot)
        }))
        .await;
        hold_chests(&mut h);
        let opened_at =
            jiff::Timestamp::from_millisecond(ro_util::Clock::unix_millis(h.clock.as_ref()))
                .unwrap();
        open_chest(&mut h);
        let created: Vec<(i32, Option<jiff::Timestamp>)> = next_job(&mut jobs)
            .record
            .ops
            .iter()
            .filter_map(|op| match op {
                ro_db::ItemOpRecord::Create { item, .. } => Some((item.item_id, item.expires_at)),
                _ => None,
            })
            .collect();
        let expected = match seconds_after {
            Some(seconds) => opened_at
                .checked_add(jiff::SignedDuration::from_secs(seconds))
                .unwrap(),
            None => jiff::Timestamp::from_second(i64::from(END)).unwrap(),
        };
        assert_eq!(created, [(reward.0, Some(expected))], "{case}");
        checked += 1;
    }
    assert_eq!(checked, 3, "vacuum guard");
}

/// The viewer's zone transfer starts (a GM's move, so nothing holds it back) and stays under way: the
/// harness has no World to answer it.
fn start_zone_transfer(h: &mut Harness) {
    let viewer = h.viewer;
    let at = ro_util::Clock::now(h.clock.as_ref());
    let here = h.instance.player(viewer).unwrap().player.unit.position;
    let mut effects = vec![ro_game::effect::Effect::StartTransfer {
        unit: ro_game::unit::UnitRef::Player(viewer),
        zone: ro_util::ZoneId(crate::common::DORION + 1),
        points: vec![ro_game::teleport::town::TownPoint {
            center: here,
            radius_cm: 0.0,
        }],
        at,
        cost: ro_util::Gold(0),
        is_gm_order: true,
    }];
    h.instance.apply(&mut effects);
    assert!(
        h.instance.player(viewer).unwrap().transfer_pending(),
        "vacuum guard: the transfer is under way"
    );
}

/// P9-328 (audit B-5): a chest opened without an NPC (the wheel with no `pTargetNpc`, as here, and the
/// right-click over c2s 0x29) is refused, as every other item service is, while the player keeps a stall,
/// gathers or is on its way to another zone: nothing is planned and the wheel hears RE8-14's code 1 (busy
/// or dead). A trade is the same predicate (`Player::is_busy`); only the trade window sets it.
#[tokio::test]
async fn a_busy_player_opens_no_chest_without_an_npc() {
    use ro_protocol::enums::{MerchantState, PlayerResHpType};
    type Busy = fn(&mut Harness);
    let cases: [(&str, Busy); 3] = [
        ("at a stall", |h| {
            let viewer = h.viewer;
            h.instance.player_mut(viewer).unwrap().activity.merchant =
                MerchantState::MerchantStateSelling;
        }),
        ("gathering", |h| {
            let viewer = h.viewer;
            h.instance.player_mut(viewer).unwrap().activity.posture =
                PlayerResHpType::PlayerUserIsMining;
        }),
        ("on its way to another zone", start_zone_transfer),
    ];
    let mut refused = 0;
    for (case, make_busy) in cases {
        let (mut h, _, mut jobs) = harness(chest_content()).await;
        hold_chests(&mut h);
        enter_game(&mut h);
        h.tcp.drain().await;
        make_busy(&mut h);
        let mark = h.client.delivered.len();
        open_chest(&mut h);
        assert!(jobs.try_recv().is_err(), "{case}: nothing planned");
        h.tick();
        assert_eq!(
            chest_results(&h, mark),
            [ro_game::loot::chest::ChestResult::BusyOrDead.code()],
            "{case}"
        );
        refused += 1;
    }
    assert_eq!(refused, 3, "vacuum guard");
    // The same chest opens for a player who is none of these.
    let (mut h, _, mut jobs) = harness(chest_content()).await;
    hold_chests(&mut h);
    open_chest(&mut h);
    let _opened = next_job(&mut jobs);
}

/// A lot of `reward` with `chance`.
fn lot(
    slot_number: u16,
    reward: DropReward,
    count: Option<u32>,
    chance: Option<ChestChance>,
) -> ChestLot {
    ChestLot {
        slot_number,
        reward,
        count,
        chance,
        ..half_chance(slot_number, SWORD)
    }
}

/// A chest group member: `amount` pieces of `item`, duration 0, never expiring.
fn member(item: ItemId, amount: u32) -> DropMember {
    DropMember {
        item,
        amount,
        duration: 0,
        expiration: Expiration::Never,
        weight: 1,
    }
}

/// The chest group of the room tests: a sword, then 30 potions (the heavier second).
const GROUP: DropGroupId = DropGroupId(41);

#[test]
fn the_largest_reward_set_counts_one_slot_per_choice_and_its_heaviest_candidate() {
    // Review r-1. Every test item weighs 1 a piece (a stack weighs its pieces). K294: an opening is one
    // choice among every lot that can give, so one slot and the heaviest candidate of them all.
    let content = super::item_content(|b| {
        b.chest_group(GROUP, vec![member(SWORD, 1), member(POTION, 30)])
            // The weighted pick: one choice between a sword (1) and 10 potions (10).
            .chest_lot(
                CHEST,
                lot(
                    1,
                    DropReward::Item(SWORD),
                    Some(1),
                    Some(ChestChance::Weight(5)),
                ),
            )
            .chest_lot(
                CHEST,
                lot(
                    2,
                    DropReward::Item(POTION),
                    Some(10),
                    Some(ChestChance::Weight(5)),
                ),
            )
            // A group lot on its own chance: one choice, its heaviest member (30 potions).
            .chest_lot(
                CHEST,
                lot(
                    3,
                    DropReward::Group(GROUP),
                    None,
                    Some(ChestChance::BasisPoints(5_000)),
                ),
            )
            // A lot that never gives: a chance of 0, and a lot without a chance.
            .chest_lot(
                CHEST,
                lot(
                    4,
                    DropReward::Item(ARROW),
                    Some(1),
                    Some(ChestChance::BasisPoints(0)),
                ),
            )
            .chest_lot(CHEST, lot(5, DropReward::Item(SPECIAL), Some(1), None))
    });
    let opener = Opener {
        nation: Nation::All,
        level: 1,
    };
    assert_eq!(
        largest_rewards(CHEST, &content, opener),
        RewardRoom {
            slots: 1,
            weight: 30
        }
    );
    assert_eq!(
        largest_rewards(ARROW, &content, opener),
        RewardRoom::default(),
        "no chest"
    );
}

#[test]
fn a_chest_without_free_slots_is_refused_as_no_room_before_its_seed_is_drawn() {
    // Review r-1, K294: an opening needs one free slot; the player keeps none beside the chest's own
    // stack (of two pieces, so the opening frees no slot).
    let content = super::item_content(|b| {
        [SWORD, POTION]
            .into_iter()
            .zip(1..)
            .fold(b, |b, (item, n)| b.chest_lot(CHEST, half_chance(n, item)))
    });
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 5000;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
        .unwrap();
    for index in (0..Container::Inventory.slot_count()).filter(|i| *i != u16::from(CHEST_SLOT)) {
        let slot = SlotRef::new(Container::Inventory, index).unwrap();
        let sword = ItemInstance::plain(ItemSerial(100 + i64::from(index)), SWORD, 1, 0);
        player.inventory.place(slot, sword, false).unwrap();
    }
    assert_eq!(player.inventory.free_slots(Container::Inventory), 0);
    let mut drawn = 0;
    let refused = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    );
    assert!(matches!(refused, Err(TxnError::NoRoom)), "{refused:?}");
    assert_eq!(drawn, 0, "no seed drawn");
}

#[test]
fn a_chest_reward_without_a_duration_gets_its_rows() {
    // Review r-2: an item lot without a duration and a group member of duration 0 both arrive with
    // their item row's (7500, `main.rs`), as a picked-up item does. K294: one lot per opening, so each
    // chest below holds one of the two.
    let always = Some(ChestChance::BasisPoints(10_000));
    for (chest_lot, expected) in [
        (lot(1, DropReward::Item(SWORD), Some(1), always), SWORD),
        (lot(2, DropReward::Group(GROUP), None, always), POTION),
    ] {
        let content = super::item_content(|b| {
            b.chest_group(GROUP, vec![member(POTION, 2)])
                .chest_lot(CHEST, chest_lot)
        });
        let mut player = crate::common::player(&crate::common::warrior_row(), 1);
        player.weight.maximum = 5000;
        let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
        player
            .inventory
            .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
            .unwrap();
        let txn = ro_game::loot::chest::open(
            &player,
            CHEST,
            at,
            &content,
            jiff::Timestamp::UNIX_EPOCH,
            || 1,
        )
        .unwrap();
        let made: Vec<(ItemId, i32)> = txn
            .ops()
            .iter()
            .filter_map(|op| match op {
                ro_game::item::ItemOp::Create { instance, .. } => {
                    Some((instance.item, instance.duration))
                }
                _ => None,
            })
            .collect();
        assert_eq!(made, [(expected, 7500)]);
    }
}

#[test]
fn a_chest_without_a_candidate_that_takes_part_is_refused_and_kept() {
    // Final review fix wave: `exchange_reward.md` 2d step 2: when no candidate takes part the
    // opening is refused and the chest is not consumed (before: the chest was taken for nothing).
    // None of these takes part: a lot without a chance, a lot of the other nation (the player is
    // Karus), a lot above the player's level, and a group lot whose group has no member (a lot that
    // names no group at all is refused by the content's checks).
    const EMPTY_GROUP: DropGroupId = DropGroupId(42);
    let lots = |b: ro_content::test_support::ContentBuilder| {
        b.chest_group(EMPTY_GROUP, Vec::new())
            .chest_lot(CHEST, lot(1, DropReward::Item(SWORD), Some(1), None))
            .chest_lot(
                CHEST,
                ChestLot {
                    nation: Nation::Elmorad,
                    ..half_chance(2, POTION)
                },
            )
            .chest_lot(
                CHEST,
                ChestLot {
                    level_minimum: 2,
                    ..half_chance(3, ARROW)
                },
            )
            .chest_lot(
                CHEST,
                lot(
                    4,
                    DropReward::Group(EMPTY_GROUP),
                    None,
                    Some(ChestChance::Weight(5)),
                ),
            )
    };
    let content = super::item_content(lots);
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 5000;
    assert_eq!(player.nation, Nation::Karus);
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
        .unwrap();
    let mut drawn = 0;
    let refused = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    );
    assert!(
        matches!(refused, Err(TxnError::NoCandidate(chest)) if chest == CHEST),
        "{refused:?}"
    );
    assert_eq!(drawn, 0, "no seed drawn for a refused opening");
    // Vacuum guard: the same chest with one lot that takes part opens, and takes one chest piece.
    let content = super::item_content(|b| lots(b).chest_lot(CHEST, half_chance(5, SPECIAL)));
    let txn = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    )
    .unwrap();
    assert_eq!(drawn, 1);
    assert!(
        txn.ops().iter().any(
            |op| matches!(op, ro_game::item::ItemOp::SetAmount { at: a, to: 1, .. } if *a == at)
        )
    );
}

/// The answers of the chest window since `mark`: the code, and the item, count and flag it shows.
fn told(h: &Harness, mark: usize) -> Vec<(u8, i32, i32, u8)> {
    let channel = h.pc_channel();
    h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter_map(|item| match item {
            ue_client::Item::SubRpc(_, "Client_ExchangeItemRunResult", params) => {
                let p = ue_client::decode::<social::ClientExchangeItemRunResultParams>(&params);
                // A parameter equal to its default is not sent (the engine's rule for RPC parameters): a
                // refusal's empty lot and the code 0 ("done") arrive as none.
                let (item, count, flag) = p.exchange_item_group.map_or((0, 0, 0), |lot| {
                    (lot.item_id, lot.item_count, lot.item_flag)
                });
                Some((p.result_code.unwrap_or(0), item, count, flag))
            }
            _ => None,
        })
        .collect()
}

/// Phase 8 Task 27: "done" is told with the reward, and only once the database has it; a commit that is
/// refused is told as busy.
// covers: rpc:SocialSystemComponent_C.Client_ExchangeItemRunResult
#[tokio::test]
async fn an_exchange_reports_success_only_after_its_commit() {
    let certain = ChestLot {
        chance: Some(ChestChance::BasisPoints(10_000)),
        count: Some(3),
        ..half_chance(1, POTION)
    };
    let (mut h, _, mut jobs) = harness(content(|b| b.chest_lot(CHEST, certain))).await;
    // The answers go to the social component, which exists once the entry is authorised.
    h.authorize_entry();
    hold_chests(&mut h);
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().weight.maximum = 5000;
    let mark = h.client.delivered.len();
    open_chest(&mut h);
    h.tick();
    assert_eq!(told(&h, mark), [], "not before the commit");
    let refused = ro_game::item::ItemTxnFailure::Conflict;
    next_job(&mut jobs).done.send(Err(refused)).unwrap();
    h.tick();
    assert_eq!(told(&h, mark), [(1, 0, 0, 0)]);

    let mark = h.client.delivered.len();
    open_chest(&mut h);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(told(&h, mark), [(0, POTION.0, 3, 0)]);
    // Three more pieces join the stack: the window shows what came, not what is there now.
    let mark = h.client.delivered.len();
    open_chest(&mut h);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(told(&h, mark), [(0, POTION.0, 3, 0)]);
}

#[tokio::test]
async fn each_refused_exchange_has_its_code() {
    let (mut h, _, mut jobs) = harness(chest_content()).await;
    h.authorize_entry();
    let viewer = h.viewer;
    let refused = |h: &mut Harness| {
        let mark = h.client.delivered.len();
        open_chest(h);
        h.tick();
        told(h, mark)
    };
    assert_eq!(refused(&mut h), [(3, 0, 0, 0)], "no chest there");
    hold_chests(&mut h);
    h.instance.player_mut(viewer).unwrap().weight.maximum = 0;
    assert_eq!(refused(&mut h), [(2, 0, 0, 0)], "too heavy");
    let player = h.instance.player_mut(viewer).unwrap();
    player.weight.maximum = 5000;
    player.activity.posture = ro_protocol::enums::PlayerResHpType::PlayerUserDead;
    assert_eq!(refused(&mut h), [(1, 0, 0, 0)], "dead");
    assert!(jobs.try_recv().is_err());
}

/// K294 (every opening gives exactly one reward; Phase 5 close audit D-13): a drawn group lot whose
/// member cannot be drawn refuses the opening and keeps the chest, where the opening used it up for
/// nothing before. A member of weight 0 makes one: the content's load refuses it
/// (`exchange_reward_group_item_weight_check`), so only a server fault reaches this.
#[test]
fn a_drawn_lot_that_gives_nothing_refuses_the_opening_and_keeps_the_chest() {
    const BROKEN_GROUP: DropGroupId = DropGroupId(43);
    let content = super::item_content(|b| {
        b.chest_group(
            BROKEN_GROUP,
            vec![DropMember {
                weight: 0,
                ..member(POTION, 2)
            }],
        )
        .chest_lot(
            CHEST,
            lot(
                1,
                DropReward::Group(BROKEN_GROUP),
                None,
                Some(ChestChance::Weight(5)),
            ),
        )
    });
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 5000;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
        .unwrap();
    let mut drawn = 0;
    let refused = ro_game::loot::chest::opening(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || {
            drawn += 1;
            1
        },
    );
    assert_eq!(drawn, 1, "vacuum guard: the lot took part and was drawn");
    assert!(
        matches!(refused, Err(TxnError::NoReward(chest)) if chest == CHEST),
        "the chest is used up without a reward: {refused:?}"
    );
}

/// `Mega health potion`: a single item that counts its uses in its duration (`Kind` 255).
const PACK: ItemId = ItemId(810_410_700);

/// The item row of [`PACK`] with its base.
fn with_pack(
    b: ro_content::test_support::ContentBuilder,
) -> ro_content::test_support::ContentBuilder {
    let mut pack = super::item(PACK, 0, 1);
    pack.item.kind = 255;
    pack.item.duration = 1000;
    b.item_base(ItemBase {
        item_base_id: ItemId(PACK.0 / 1000 * 1000),
        extension_number: 0,
    })
    .item_def(pack)
}

/// G-P4-180 (guessed): the pieces of a reward that counts its uses are the uses of one pack, from an item
/// lot and from a group; one piece without a duration gets its row's, and a stack keeps its pieces. K294:
/// each chest below holds one of the four lots, as an opening gives one.
#[test]
fn a_chest_gives_a_pack_of_uses_as_one_item() {
    let always = Some(ChestChance::BasisPoints(10_000));
    let lots = [
        (
            ChestLot {
                duration: Some(1),
                ..lot(1, DropReward::Item(PACK), Some(500), always)
            },
            (PACK, 1, 500),
            1,
        ),
        (
            lot(2, DropReward::Group(GROUP), None, always),
            (PACK, 1, 25),
            1,
        ),
        (
            lot(3, DropReward::Item(PACK), Some(1), always),
            (PACK, 1, 1000),
            1,
        ),
        (
            ChestLot {
                duration: Some(1),
                ..lot(4, DropReward::Item(POTION), Some(30), always)
            },
            (POTION, 30, 1),
            30,
        ),
    ];
    let opener = Opener {
        nation: Nation::All,
        level: 1,
    };
    for (chest_lot, expected, weight) in lots {
        let content = super::item_content(|b| {
            with_pack(b)
                .chest_group(
                    GROUP,
                    vec![DropMember {
                        duration: 1,
                        ..member(PACK, 25)
                    }],
                )
                .chest_lot(CHEST, chest_lot)
        });
        // A pack weighs one piece.
        assert_eq!(
            largest_rewards(CHEST, &content, opener),
            RewardRoom { slots: 1, weight },
            "{expected:?}"
        );
        let mut player = crate::common::player(&crate::common::warrior_row(), 1);
        // Exactly the room of the reward beside the two chests.
        player.weight.maximum = 2 + i32::try_from(weight).unwrap();
        let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
        player
            .inventory
            .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
            .unwrap();
        let txn = ro_game::loot::chest::open(
            &player,
            CHEST,
            at,
            &content,
            jiff::Timestamp::UNIX_EPOCH,
            || 1,
        )
        .unwrap();
        let made: Vec<(ItemId, u32, i32)> = txn
            .ops()
            .iter()
            .filter_map(|op| match op {
                ro_game::item::ItemOp::Create { instance, .. } => {
                    Some((instance.item, instance.amount, instance.duration))
                }
                _ => None,
            })
            .collect();
        assert_eq!(made, [expected]);
    }
}

/// An item whose row stands in another ext table than its base names cannot be looked up by the client, so
/// none may be made: its lot takes part in nothing, and the chest gives the rest instead of being refused
/// after the roll. Three chests of the build hold such a lot.
#[test]
fn a_lot_the_client_cannot_look_up_does_not_block_its_chest() {
    const LOST: ItemId = ItemId(136_160_041);
    let always = Some(ChestChance::BasisPoints(10_000));
    let with_lost = |b: ro_content::test_support::ContentBuilder| {
        b.item_base(ItemBase {
            item_base_id: ItemId(136_160_000),
            extension_number: 8,
        })
        .item_def(super::item(LOST, 0, 1))
        .chest_lot(CHEST, lot(1, DropReward::Item(LOST), Some(1), always))
    };
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    player.weight.maximum = 5000;
    let at = SlotRef::new(Container::Inventory, u16::from(CHEST_SLOT)).unwrap();
    player
        .inventory
        .place(at, ItemInstance::plain(ItemSerial(9), CHEST, 2, 0), true)
        .unwrap();
    let content = super::item_content(|b| {
        with_lost(b).chest_lot(CHEST, lot(2, DropReward::Item(SWORD), Some(1), always))
    });
    assert!(!content.items.is_reachable(LOST), "vacuum guard");
    let opener = Opener {
        nation: Nation::All,
        level: 1,
    };
    assert_eq!(largest_rewards(CHEST, &content, opener).slots, 1);
    let txn = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || 1,
    )
    .unwrap();
    let made: Vec<ItemId> = txn
        .ops()
        .iter()
        .filter_map(|op| match op {
            ro_game::item::ItemOp::Create { instance, .. } => Some(instance.item),
            _ => None,
        })
        .collect();
    assert_eq!(made, [SWORD]);
    // Alone it leaves nothing to give: the chest is refused and kept.
    let content = super::item_content(with_lost);
    let refused = ro_game::loot::chest::open(
        &player,
        CHEST,
        at,
        &content,
        jiff::Timestamp::UNIX_EPOCH,
        || 1,
    );
    assert!(
        matches!(refused, Err(TxnError::NoCandidate(chest)) if chest == CHEST),
        "{refused:?}"
    );
}

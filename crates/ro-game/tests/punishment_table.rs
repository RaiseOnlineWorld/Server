//! The punishments of `EPunishmentTypes` at their systems (Phase 8 Task 19, RE8-18): the client blocks nothing by
//! itself, so each kind that names a system stops it at the server. The table [`PunishedAction::ALL`] is walked
//! whole, and each action is in exactly one of three lists:
//!
//! - [`HERE`]: driven here through its system's own request. A punished player is refused with the client's line
//!   of the punishment (`Client_UpdatePunishment` of that kind); the same request without the punishment, after
//!   its end, or under another kind gets no such line. A gain (experience) is no request: it is checked by the
//!   player's experience instead.
//! - [`ELSEWHERE`]: driven by the named test of its own system.
//! - [`NOT_YET`]: gated or not, without a way in that a test can drive now; the reason stands beside it.
//!
//! Driven in an instance with the simulated engine client (`common/remote.rs`); the punishments are written onto
//! the player as World hands them over. No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/remote.rs"]
mod remote;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use remote::{Harness, empty_setup, tuning};
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::instance::LootRpc;
use ro_game::item::service::ServiceRpc;
use ro_game::moderation::punishment::Punishments;
use ro_game::punished_action::PunishedAction;
use ro_game::shop::ShopRpc;
use ro_game::upgrade::UpgradeRpc;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::ue::ObjectRef;
use ro_util::Clock as _;
use ro_util::Exp;

/// How long a punishment of a test lasts.
const LASTS: Duration = Duration::from_secs(20);

/// The actions driven here.
const HERE: [PunishedAction; 10] = [
    PunishedAction::Gather,
    PunishedAction::Fish,
    PunishedAction::Craft,
    PunishedAction::Dismantle,
    PunishedAction::TakeDrop,
    PunishedAction::ExchangeItem,
    PunishedAction::Upgrade,
    PunishedAction::SellToNpc,
    PunishedAction::BuyFromNpc,
    PunishedAction::EarnExperience,
];

/// The actions driven by the test of their own system.
const ELSEWHERE: [(PunishedAction, &str); 8] = [
    (
        PunishedAction::EarnBattlePoints,
        "death/pvp.rs a_killer_punished_in_battle_points_gains_none",
    ),
    (
        PunishedAction::Spin,
        "item_services/spin.rs a_spin_punished_player_is_refused_before_anything_is_written",
    ),
    (
        PunishedAction::AttackOrSkill,
        "magic_types/punished.rs an_attack_and_a_cast_are_refused_under_kind_5_and_go_after_the_lift",
    ),
    (
        PunishedAction::Teleport,
        "gate/punished.rs a_teleport_punished_player_uses_no_gate_and_no_town_return",
    ),
    (
        PunishedAction::EarnEventGift,
        "events/main.rs a_player_whose_gifts_are_forbidden_is_not_paid",
    ),
    (
        PunishedAction::EnterSoloDungeon,
        "rooms/dungeons.rs a_punished_player_enters_no_dungeon_of_that_kind",
    ),
    (
        PunishedAction::EnterGroupDungeon,
        "rooms/dungeons.rs a_punished_player_enters_no_dungeon_of_that_kind",
    ),
    (
        PunishedAction::UseWarehouse,
        "bank/gates.rs a_warehouse_block_closes_the_bank",
    ),
];

/// The actions no test drives yet, and why.
const NOT_YET: [(PunishedAction, &str); 3] = [
    (
        PunishedAction::EnterCastleWar,
        "the war's rule takes `is_punished` (event/castle_war/war.rs), its entry is not wired into an instance",
    ),
    (
        PunishedAction::EnterSevenfold,
        "the rule takes `is_punished` (event/sevenfold.rs), its entry is not wired into an instance",
    ),
    (
        PunishedAction::EnterTitanWar,
        "this server has no Titan War",
    ),
];

/// A harness whose viewer is the punished player.
async fn scene() -> Harness {
    Harness::new(empty_setup(), &tuning(128, 0)).await
}

fn wall(h: &Harness) -> Timestamp {
    Timestamp::from_millisecond(h.clock.unix_millis()).unwrap()
}

/// The viewer's punishments: one of `kind` from now on for [`LASTS`], or none.
fn punish(h: &mut Harness, kind: Option<Kind>) {
    let now = wall(h);
    let character = h.character;
    let rows: Vec<PunishmentRow> = kind
        .into_iter()
        .map(|kind| PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(character),
            kind: i16::from(u8::from(kind)),
            starts_at: now,
            ends_at: Some(now + LASTS),
        })
        .collect();
    h.instance.player_mut(h.viewer).unwrap().punishments = Arc::new(Punishments::from_rows(&rows));
}

/// The viewer asks its system for `action` once, as its client does.
fn ask(h: &mut Harness, action: PunishedAction) {
    let viewer = h.viewer;
    let nothing = ObjectRef::new(0);
    match action {
        PunishedAction::Gather => h.instance.service_request(
            viewer,
            ServiceRpc::GatherObject(social::ServerPossesObjectParams {
                posses_object: None,
            }),
        ),
        PunishedAction::Fish => h.instance.service_request(
            viewer,
            ServiceRpc::FishSlot(social::ServerPossesFishSlotParams {
                posses_object: None,
            }),
        ),
        PunishedAction::Craft => h.instance.service_request(
            viewer,
            ServiceRpc::CraftExchange(social::ServerRunCraftingExchangeParams {
                crafting_exchange_info: None,
            }),
        ),
        PunishedAction::Dismantle => h.instance.service_request(
            viewer,
            ServiceRpc::Dismantle(social::ServerRunDismantleParams {
                dismantle_asset: None,
                slot_index: Some(0),
                item_id: Some(0),
            }),
        ),
        PunishedAction::TakeDrop => h.instance.loot_request(viewer, LootRpc::LootItem(0)),
        PunishedAction::ExchangeItem => h.instance.loot_request(
            viewer,
            LootRpc::OpenChest {
                npc: nothing,
                item: 1,
                slot: 0,
            },
        ),
        PunishedAction::Upgrade => h.instance.upgrade_request(
            viewer,
            &UpgradeRpc::Anvil(Box::new(pawn::ServerUprageItemBpParams {
                type_value: None,
                itemslot: Some(0),
                slot_scroll_array: None,
                anvil_actor: None,
                price_type: None,
                price_value: None,
                ex_booster_percentage: None,
            })),
        ),
        PunishedAction::SellToNpc => h.instance.shop_request(
            viewer,
            ShopRpc::Sell(Box::new(pawn::SendServerShopSellingParams {
                selling_packet: None,
                shop_npc: None,
            })),
        ),
        PunishedAction::BuyFromNpc => h.instance.shop_request(
            viewer,
            ShopRpc::Buy(Box::new(pawn::SendServerShopBuyingParams {
                buying_packet: None,
                shop_npc: None,
            })),
        ),
        PunishedAction::EarnExperience => h.instance.experience_gain(viewer, Exp(10)),
        other => panic!("{other:?} is not driven here"),
    }
    h.ack();
}

/// The kinds of the punishment lines the viewer's client got since `mark`.
fn told(h: &Harness, mark: usize) -> Vec<Kind> {
    h.calls_since::<pawn::ClientUpdatePunishmentParams>(mark, h.pawn_channel())
        .iter()
        .filter_map(|call| call.punishment_type)
        .collect()
}

/// The viewer's level and experience.
fn experience(h: &Harness) -> (i32, i64) {
    let player = &h.instance.player(h.viewer).unwrap().player;
    (player.level, player.exp.0)
}

/// Whether the system was stopped for `action` the last time it was asked: the punishment's line of `kind` came,
/// or, for a gain, the experience stayed.
fn stopped(h: &mut Harness, action: PunishedAction, kind: Kind) -> bool {
    let mark = h.client.delivered.len();
    let before = experience(h);
    ask(h, action);
    if action == PunishedAction::EarnExperience {
        experience(h) == before
    } else {
        told(h, mark).contains(&kind)
    }
}

/// Every action is in exactly one list, and each list names each action once.
#[test]
fn the_table_names_every_action_once() {
    let mut seen = BTreeSet::new();
    let names = HERE
        .iter()
        .copied()
        .chain(ELSEWHERE.iter().map(|(action, _)| *action))
        .chain(NOT_YET.iter().map(|(action, _)| *action));
    for action in names {
        assert!(seen.insert(format!("{action:?}")), "{action:?} twice");
    }
    let all: BTreeSet<String> = PunishedAction::ALL
        .iter()
        .map(|action| format!("{action:?}"))
        .collect();
    assert_eq!(seen, all);
    for (action, why) in ELSEWHERE.iter().chain(NOT_YET.iter()) {
        assert!(!why.is_empty(), "{action:?}");
    }
}

/// Each punishment of [`HERE`] stops its own system and no other: the punished player is refused with the line of
/// its kind, and a player punished in another kind, or not at all, is not stopped (the vacuum guard of each row).
#[tokio::test]
async fn each_punishment_type_stops_its_system() {
    let mut driven = 0;
    for action in HERE {
        let kind = action.kind();
        let mut h = scene().await;
        punish(&mut h, None);
        assert!(
            !stopped(&mut h, action, kind),
            "{action:?} without a punishment"
        );
        // Another kind of this table stops nothing here.
        let other = HERE
            .iter()
            .map(|other| other.kind())
            .find(|other| *other != kind)
            .unwrap();
        punish(&mut h, Some(other));
        assert!(!stopped(&mut h, action, kind), "{action:?} under {other:?}");
        punish(&mut h, Some(kind));
        assert!(stopped(&mut h, action, kind), "{action:?} under {kind:?}");
        driven += 1;
    }
    assert_eq!(driven, HERE.len(), "vacuum guard");
}

/// A punishment that ended stops nothing: after [`LASTS`] each system of [`HERE`] goes again.
#[tokio::test]
async fn an_ended_punishment_stops_nothing() {
    for action in HERE {
        let kind = action.kind();
        let mut h = scene().await;
        punish(&mut h, Some(kind));
        assert!(stopped(&mut h, action, kind), "vacuum guard: {action:?}");
        h.clock.advance(LASTS);
        h.ack();
        assert!(!stopped(&mut h, action, kind), "{action:?} after the end");
    }
}

/// `PunishmentAll` (24) stops every system of [`HERE`]; the line the player reads names the asked kind, since the
/// client has none for a punishment of everything.
#[tokio::test]
async fn the_all_punishment_stops_every_system() {
    let mut stopped_count = 0;
    for action in HERE {
        let kind = action.kind();
        let mut h = scene().await;
        punish(&mut h, Some(Kind::PunishmentAll));
        assert!(stopped(&mut h, action, kind), "{action:?} under kind 24");
        stopped_count += 1;
    }
    assert_eq!(stopped_count, HERE.len(), "vacuum guard");
}

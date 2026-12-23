//! The loot range (K159: `LootRangeCm`, 1100 cm, guessed; the 38 official `TryToLootBox` calls
//! reached 41 / 182 / 774 cm): how far a player may be from a loot box, or from the NPC a chest
//! request names, for the request to be served. A refused request is logged with its
//! `ELootErrorCodes` and answered with nothing.

use std::sync::{Arc, Mutex};

use glam::Vec3;
use ro_content::{LevelActor, MechanicKey};
use ro_game::instance::LootRpc;
use ro_net_ue::NetGuid;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;

use super::chests::{CHEST_SLOT, half_chance, hold_chests};
use super::flow::{calls, kill, open, take};
use super::{CHEST, SWORD, content, harness, next_job, the_box};
use crate::remote::{Harness, VIEWER, WORLD_SETTINGS, npc_seed, placed};

/// Just inside the loot range of K159 (1100 cm).
const INSIDE_CM: f32 = 1099.0;
/// Just past it.
const PAST_CM: f32 = 1101.0;

/// A thread-local log capture (the instance runs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    /// The captured lines that contain every one of `parts`.
    fn count(&self, parts: &[&str]) -> usize {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter(|l| parts.iter().all(|p| l.contains(p)))
            .count()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A placed NPC of the level for the chest request to name (the gate resolves level NPCs; every
/// NPC type serves a chest): the potion merchant of `remote::npc_seed`, 20 m north of the viewer.
const MERCHANT: &str = "AltheaPotionMerchant3";
const MERCHANT_NPC: i32 = 7111;
const MERCHANT_AT: Vec3 = Vec3::new(VIEWER.x, VIEWER.y + 2000.0, VIEWER.z);

/// The reference of the level actor `name` in the instance's NetGUID cache.
fn level_npc(h: &Harness, name: &str) -> ObjectRef {
    let cache = h.instance.zone().unwrap().netguids();
    let guid = (1..=100_000u64)
        .map(NetGuid)
        .find(|guid| {
            cache
                .lookup(*guid)
                .and_then(|object| object.path.as_ref())
                .is_some_and(|path| path.name.to_text().ok().as_deref() == Some(name))
        })
        .unwrap_or_else(|| panic!("{name} is not in the cache"));
    ObjectRef::new(guid.0)
}

/// The refusal log of a loot request past the range: `LootError` (no code of its own).
const REFUSED: [&str; 2] = ["loot request refused", "code=LootError"];

#[tokio::test]
async fn a_loot_request_inside_the_loot_range_is_served_and_one_past_it_is_refused() {
    let logs = Captured::default();
    let _guard = logs.install();
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let viewer = h.viewer;
    // Past the range: `TryToLootBox` is refused, logged, and answered with nothing.
    h.move_to(viewer, bx.position + Vec3::X * PAST_CM);
    let mark = h.client.delivered.len();
    open(&mut h);
    assert!(calls::<pawn::OpenLootContainerParams>(&h, mark).is_empty());
    assert_eq!(logs.count(&REFUSED), 1);
    // Inside it: served.
    h.move_to(viewer, bx.position + Vec3::X * INSIDE_CM);
    let mark = h.client.delivered.len();
    open(&mut h);
    assert_eq!(calls::<pawn::OpenLootContainerParams>(&h, mark).len(), 1);
    // `LootItem` past the range: refused the same way, no Exchange.
    h.move_to(viewer, bx.position + Vec3::X * PAST_CM);
    take(&mut h, 1);
    assert!(jobs.try_recv().is_err());
    assert_eq!(logs.count(&REFUSED), 2);
    // Inside it: one Exchange.
    h.move_to(viewer, bx.position + Vec3::X * INSIDE_CM);
    take(&mut h, 1);
    let _picked = next_job(&mut jobs);
}

#[tokio::test]
async fn a_chest_request_names_an_npc_inside_the_loot_range() {
    // The NPC interaction range is set apart (500 cm), so only the loot range can serve 1099 cm.
    let logs = Captured::default();
    let _guard = logs.install();
    let (mut h, _, mut jobs) = harness(content(|b| {
        b.mechanic_value(MechanicKey::NpcInteractionRangeCm, "500")
            .chest_lot(CHEST, half_chance(1, SWORD))
            .level_actor(
                crate::common::DORION_LEVEL,
                placed(MERCHANT, udp::NPC_C.name, Some(MERCHANT_NPC), MERCHANT_AT),
            )
            .level_actor(
                crate::common::DORION_LEVEL,
                LevelActor {
                    placement: None,
                    ..placed(WORLD_SETTINGS, udp::WORLD_SETTINGS.name, None, Vec3::ZERO)
                },
            )
            .npc_init_seed(npc_seed(MERCHANT_NPC))
    }))
    .await;
    hold_chests(&mut h);
    let merchant = level_npc(&h, MERCHANT);
    let viewer = h.viewer;
    let request = || LootRpc::OpenChest {
        npc: merchant.clone(),
        item: CHEST.0,
        slot: CHEST_SLOT,
    };
    h.move_to(viewer, MERCHANT_AT + Vec3::X * PAST_CM);
    h.instance.loot_request(viewer, request());
    assert!(jobs.try_recv().is_err(), "nothing past the range");
    assert_eq!(
        logs.count(&["chest request refused at the NPC gate", "beyond 1100 cm"]),
        1
    );
    h.move_to(viewer, MERCHANT_AT + Vec3::X * INSIDE_CM);
    h.instance.loot_request(viewer, request());
    let _opened = next_job(&mut jobs);
}

/// A pet out does not lengthen its owner's own reach: the pet loots by itself (`pet.rs`; every hand
/// pick-up of the capture 2026-12-22 was within 232 cm).
#[tokio::test]
async fn a_pet_out_does_not_widen_its_owners_own_reach() {
    let logs = Captured::default();
    let _guard = logs.install();
    let (mut h, npc, _jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let viewer = h.viewer;
    h.instance.player_mut(viewer).unwrap().animals.pet = Some(ro_util::ItemId(508_149_100));
    for (away, refused, opened) in [(PAST_CM, 1, 0), (INSIDE_CM, 1, 1)] {
        h.move_to(viewer, bx.position + Vec3::X * away);
        let mark = h.client.delivered.len();
        open(&mut h);
        let refusals = logs.count(&["loot request refused", "beyond the loot range"]);
        assert_eq!(refusals, refused, "{away} cm");
        let shown = calls::<pawn::OpenLootContainerParams>(&h, mark).len();
        assert_eq!(shown, opened, "{away} cm");
    }
}

/// R-SEC-3, R-PROTO-7 (final review M-3): a loot slot no drop list can have (12 entries at most, `fpl`
/// §5.3) and a chest slot outside the inventory are recorded; a slot the open list does not fill is not.
#[tokio::test]
async fn a_loot_or_chest_slot_outside_its_container_is_recorded() {
    let logs = Captured::default();
    let _guard = logs.install();
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    // Every one is counted; of the repeats within a second only the number is logged
    // (`ro_game::violation::ViolationRecorder`).
    let recorded = || super::malformed(&metrics);
    let (mut h, npc, mut jobs) = super::harness_with(
        content(|b| b.chest_lot(CHEST, half_chance(1, SWORD))),
        Some(&recorder),
    )
    .await;
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 11);
    assert_eq!(logs.count(&["loot request refused"]), 1, "vacuum guard");
    assert_eq!(recorded(), 0.0, "an entry that is not there");
    for slot in [12, -1, i32::MAX] {
        take(&mut h, slot);
    }
    assert_eq!(recorded(), 3.0);
    assert_eq!(
        logs.count(&["WARN", "malformed_packet", "outside"]),
        1,
        "the first is logged with what it names"
    );
    let viewer = h.viewer;
    let slots = u8::try_from(ro_game::item::Container::Inventory.slot_count()).unwrap();
    for (slot, count) in [(slots - 1, 3.0), (slots, 4.0)] {
        h.instance.loot_request(
            viewer,
            LootRpc::OpenChest {
                npc: ObjectRef::new(0),
                item: CHEST.0,
                slot,
            },
        );
        assert_eq!(recorded(), count);
    }
    assert!(jobs.try_recv().is_err());
}

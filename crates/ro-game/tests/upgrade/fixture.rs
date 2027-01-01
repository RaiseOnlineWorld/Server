//! The dice and the joined player of the upgrade tests.

use std::convert::Infallible;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use rand::TryRng;
use ro_content::Content;
use ro_db::ItemTxnRecord;
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::{ItemTxnJob, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::random_stream::FRandomStream;
use ro_game::upgrade::chance;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::{EUpgradeRequestType, SpinBoardPriceType};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::{mmo_player_controller_c as pc, modular_player_character_c as pawn};
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};
use ro_util::{Gold, ItemId, ItemSerial};
use tokio::sync::mpsc;

pub use crate::content::*;
use crate::remote::{Harness, tuning};
use crate::ue_client::{self, call};

/// The instance's generator: the seeds a test put in, then a fixed sequence.
#[derive(Clone, Default)]
pub struct Dice {
    next: Arc<Mutex<Vec<u32>>>,
    rest: u32,
}

impl Dice {
    /// The next attempt draws the roll `roll`.
    pub fn set(&self, roll: i32) {
        let seed = (0..u32::MAX)
            .find(|seed| chance::roll(&mut FRandomStream::with_seed(*seed)) == roll)
            .unwrap();
        self.next.lock().unwrap().push(seed);
    }

    /// The next Christmas present box draws the roll `roll` (1 to 100, K412 (3)).
    pub fn set_box(&self, roll: i32) {
        let seed = (0..u32::MAX)
            .find(|seed| ro_game::broken_pool::roll(&mut FRandomStream::with_seed(*seed)) == roll)
            .unwrap();
        self.next.lock().unwrap().push(seed);
    }

    /// Forgets the seeds not drawn yet.
    pub fn clear(&self) {
        self.next.lock().unwrap().clear();
    }

    /// Seeds not drawn yet.
    pub fn left(&self) -> usize {
        self.next.lock().unwrap().len()
    }
}

impl TryRng for Dice {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        let mut next = self.next.lock().unwrap();
        if next.is_empty() {
            self.rest = self.rest.wrapping_mul(0x915F_77F5).wrapping_add(1);
            return Ok(self.rest);
        }
        Ok(next.remove(0))
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        let low = self.try_next_u32()?;
        Ok((u64::from(self.try_next_u32()?) << 32) | u64::from(low))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Infallible> {
        for chunk in dst.chunks_mut(4) {
            let word = self.try_next_u32()?.to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
        Ok(())
    }
}

pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// `amount` pieces of `item`; the duration is the item's own.
pub fn held(serial: i64, item: ItemId, amount: u32) -> ItemInstance {
    let duration = items()
        .iter()
        .find(|def| def.item.item_id == item)
        .unwrap()
        .item
        .duration;
    ItemInstance::plain(ItemSerial(serial), item, amount, duration)
}

/// The periodic save of the upgrade tests: longer than any of them runs, so no snapshot joins the queue.
const SAVE_INTERVAL: Duration = Duration::from_secs(3600);

/// The joined player, its persistence jobs, its violations and the dice.
pub struct Smith {
    pub h: Harness,
    pub dice: Dice,
    pub content: Arc<Content>,
    pub pawn: u32,
    authorized: bool,
    jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
}

pub async fn smith() -> Smith {
    smith_with(content()).await
}

pub async fn smith_with(content: Content) -> Smith {
    smith_built(content, None, None).await
}

/// [`smith`] whose instance draws the serials of new items from `first` on (K319: a claim of a kept item
/// creates one, and so does an accessory degrade with its second piece; the other upgrades do not, so their
/// tests run without a serial source).
pub async fn smith_drawing_serials(first: i64) -> Smith {
    smith_built(content(), Some(first), None).await
}

/// [`smith_with`] that draws the serials of new items from `first` on and whose New Year pool reads go to the
/// test (K412 (3)): the test answers each [`PoolQuery`](ro_game::broken_pool::desk::PoolQuery) itself.
pub async fn smith_with_pool(
    content: Content,
    first: i64,
) -> (Smith, mpsc::Receiver<ro_game::broken_pool::desk::PoolQuery>) {
    let (desk, queries) = mpsc::channel(4);
    (smith_built(content, Some(first), Some(desk)).await, queries)
}

async fn smith_built(
    content: Content,
    first_serial: Option<i64>,
    pool: Option<ro_game::broken_pool::desk::PoolDesk>,
) -> Smith {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let dice = Dice::default();
    let (given, rng) = (Arc::clone(&content), dice.clone());
    let h = Harness::new_using(
        crate::remote::empty_setup(),
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = given;
            deps.persist = persist;
            // The tests read the persistence queue job by job, so the periodic save must not come
            // between two item transactions: K324's fifty attempts let the cooldown pass for 100 s,
            // past the default 60 s interval, and its snapshot stood where an Exchange was expected.
            deps.save_interval = SAVE_INTERVAL;
            deps.items.gold_carry_cap = CAP;
            if let Some(first) = first_serial {
                deps.items.serials = Some(Box::new(CountingSerials::starting_at(first)));
            }
            deps.items.broken_pool = pool;
            deps.rng = Box::new(rng);
        },
    )
    .await;
    let pawn = h.pawn_channel();
    let mut smith = Smith {
        h,
        dice,
        content,
        pawn,
        authorized: false,
        jobs,
        metrics,
    };
    // The player stands at the anvil of the level.
    let viewer = smith.h.viewer;
    smith.h.move_to(viewer, ANVIL_AT);
    smith.set_items(&[]);
    smith.h.tcp.drain().await;
    smith
}

/// The slots `slots` as the client sends them.
fn bytes(slots: &[u8]) -> Option<Vec<u8>> {
    Some(slots.to_vec())
}

/// `ServerUprageItemBp` of the item in slot `item` with `laid`, without a paid chance; `kind` 1 is the
/// real upgrade, 2 the preview.
pub fn anvil(kind: u8, item: u8, laid: &[u8]) -> pawn::ServerUprageItemBpParams {
    pawn::ServerUprageItemBpParams {
        type_value: Some(kind),
        itemslot: Some(item),
        slot_scroll_array: bytes(laid),
        anvil_actor: None,
        price_type: Some(SpinBoardPriceType::PriceNone),
        price_value: Some(0),
        ex_booster_percentage: Some(0.0),
    }
}

pub fn accessory(
    kind: EUpgradeRequestType,
    (slot, item): (u8, ItemId),
    second: &[u8],
    materials: &[u8],
) -> pawn::ServerJewelryUpgradeRequestParams {
    pawn::ServerJewelryUpgradeRequestParams {
        upgrade_request_type: Some(kind),
        main_item_slot: Some(slot),
        main_item_id: Some(item.0),
        required_items: bytes(second),
        materials: bytes(materials),
    }
}

pub fn rewindable(
    kind: EUpgradeRequestType,
    (slot, item): (u8, ItemId),
    laid: &[u8],
) -> pawn::ServerRewindableUpgradeRequestParams {
    pawn::ServerRewindableUpgradeRequestParams {
        upgrade_request_type: Some(kind),
        main_item_slot: Some(slot),
        main_item_id: Some(item.0),
        required_items: bytes(laid),
        // An asset the client names; the server only asks that there is one.
        rewindable_upgrade_asset: Some(ObjectRef::new(8)),
    }
}

/// The object `name` in `outer` as a client that knows no NetGUID of it writes it.
fn by_path(outer: ObjectRef, name: &str, network_checksum: Option<u32>) -> ObjectRef {
    ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH
                | if network_checksum.is_some() {
                    ObjectRef::HAS_NETWORK_CHECKSUM
                } else {
                    0
                },
            path: Some(ObjectPath {
                outer,
                name: FString::new(name),
                network_checksum,
            }),
        })),
    }
}

/// The actor `name` in the World Partition cell `cell` of the level `level`, as client 17.0.0 names an
/// actor the cook put into a cell (`<level>/_Generated_/<cell>`, the world and its persistent level).
pub fn cell_actor(level: &str, cell: &str, name: &str) -> ObjectRef {
    let world = level.rsplit('/').next().unwrap();
    [
        format!("{level}/_Generated_/{cell}").as_str(),
        world,
        "PersistentLevel",
        name,
    ]
    .into_iter()
    .fold(ObjectRef::new(0), |outer, name| by_path(outer, name, None))
}

/// The level actor `name` of the test zone as the client names it.
pub fn level_actor(name: &str) -> ObjectRef {
    [
        "/Game/Maps/Dorion/L_Dorion",
        "L_Dorion",
        "PersistentLevel",
        name,
    ]
    .into_iter()
    .fold(ObjectRef::new(0), |outer, name| by_path(outer, name, None))
}

impl Smith {
    pub fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    pub fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    /// Replaces the player's items between ticks; the gold is [`GOLD`].
    pub fn set_items(&mut self, items: &[(u16, ItemInstance)]) {
        let mut inventory = Inventory::new();
        for (index, item) in items {
            let stack = self.content.items.get(item.item).unwrap().is_stack();
            inventory.place(inv(*index), *item, stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.player_mut();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = Gold(GOLD);
    }

    /// Every filled inventory slot as (slot, serial, item, pieces).
    pub fn state(&self) -> Vec<(u16, i64, i32, u32)> {
        self.player()
            .inventory
            .all()
            .map(|e| (e.at.index(), e.item.serial.0, e.item.item.0, e.item.amount))
            .collect()
    }

    pub fn item(&self, index: u16) -> ItemInstance {
        *self.player().inventory.get(inv(index)).unwrap()
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The names of the calls the client got on its pawn after `mark`, in order.
    pub fn names(&self, mark: usize) -> Vec<&'static str> {
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == self.pawn && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, _) => Some(name),
                _ => None,
            })
            .collect()
    }

    /// The calls `R` the client got on its pawn after `mark`.
    pub fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// The one call `R` after `mark`.
    pub fn one<R: Rpc>(&self, mark: usize) -> R {
        let mut calls = self.calls::<R>(mark);
        assert_eq!(calls.len(), 1, "{}", R::INFO.name);
        calls.remove(0)
    }

    /// The client calls `rpc` on its pawn (one tick).
    pub fn send<R: Rpc>(&mut self, rpc: &R) {
        let bunch = self.h.client.actor_calls(
            self.pawn,
            R::INFO.reliable.unwrap_or(true),
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
    }

    /// The client authorises its entry once (`AuthorizeEnterGame`, one tick), before its first social call.
    pub fn authorize(&mut self) {
        if !self.authorized {
            self.authorized = true;
            let channel = self.h.pc_channel();
            let enter = call(
                &pc::AuthorizeEnterGameParams {},
                &udp::MMO_PLAYER_CONTROLLER_C,
            );
            let bunch = self.h.client.actor_calls(channel, true, &[enter]);
            self.h.send(&[bunch]);
        }
    }

    /// The client calls `rpc` on its controller's `SocialSystemComponent`, once the entry is authorised.
    pub fn send_social<R: Rpc>(&mut self, rpc: &R) {
        self.authorize();
        let channel = self.h.pc_channel();
        let controller = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(by_path(
            ObjectRef::new(controller.0),
            "SocialSystemComponent",
            udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
        ));
        let fields = [call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C)];
        let bunch = self.h.client.object_calls(channel, &target, &fields);
        self.h.send(&[bunch]);
    }

    /// The calls `R` on the controller's `SocialSystemComponent` after `mark`.
    pub fn social_calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                ue_client::Item::SubRpc(_, name, params) if name == R::INFO.name => {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The client calls `rpc`, the attempt draws `roll`; the queued job.
    pub fn attempt<R: Rpc>(&mut self, rpc: &R, roll: i32) -> ItemTxnJob {
        self.dice.set(roll);
        self.send(rpc);
        assert_eq!(self.dice.left(), 0, "the attempt drew one seed");
        self.next_job()
    }

    /// The database answers `job` and the client gets what follows.
    pub fn answer(&mut self, job: ItemTxnJob, result: Result<(), ItemTxnFailure>) -> ItemTxnRecord {
        let record = job.record.clone();
        job.done.send(result).unwrap();
        self.h.ack();
        record
    }

    pub fn next_job(&mut self) -> ItemTxnJob {
        match self.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => job,
            other => panic!("expected an item transaction job, got {other:?}"),
        }
    }

    pub fn no_job(&mut self) {
        assert!(self.jobs.try_recv().is_err(), "no job is queued");
    }

    /// Lets the cooldown of the last attempt pass.
    pub fn rest(&mut self) {
        self.h.clock.advance(Duration::from_secs(2));
    }

    pub fn violations(&self, kind: &str) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\""))
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }
}

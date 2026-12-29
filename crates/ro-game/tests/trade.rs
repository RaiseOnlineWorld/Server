//! Player trade over the wire (plan Phase 4 Task 10; spec 11.4; `docs/phase-4/re-player-trade.md`): the
//! request, the window, the offers, the confirmations and the Exchange as the viewer's client sees them,
//! driven through the instance's tick with the simulated engine client (`common/remote.rs`). The partner is
//! a second player of the instance without a connection: its requests go through the inbound seam
//! (`Instance::trade_rpc`). The persistence handle has no writer: a test reads the trade's job and answers
//! it itself.
//!
//! No trade with a partner was captured, so there is no byte golden; the codec round trip is
//! `ro-protocol::udp_phase3` (`trade.rs`).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "trade/answers.rs"]
mod answers;
mod common;
#[path = "trade/ends.rs"]
mod ends;
#[path = "trade/event_windows.rs"]
mod event_windows;
#[path = "trade/flood.rs"]
mod flood;
#[path = "trade/flow.rs"]
mod flow;
#[path = "trade/marketplace.rs"]
mod marketplace;
#[path = "trade/merchant.rs"]
mod merchant;
#[path = "trade/no_room.rs"]
mod no_room;
#[path = "trade/punished.rs"]
mod punished;
#[path = "trade/refusals.rs"]
mod refusals;
#[path = "common/remote.rs"]
mod remote;
#[path = "trade/stall.rs"]
mod stall;
#[path = "trade/three.rs"]
mod three;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use remote::{Harness, VIEWER, placed, tuning};
use ro_content::{Content, Item, ItemBase, LevelActor};
use ro_db::ItemOpRecord;
use ro_game::instance::{InstanceDeps, InstanceInput};
use ro_game::item::{Container, CountingSerials, Inventory, ItemInstance, ItemTxnFailure, SlotRef};
use ro_game::persist::{PersistHandle, PersistJob, TradeJob};
use ro_game::trade::TradeRpc;
use ro_game::unit::PlayerId;
use ro_game::world::AdmissionId;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::{ETradeType, ItemFlag, PlayerResHpType};
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;
use ro_util::{Clock, Gold, ItemId, ItemSerial, ZoneId};
use tokio::sync::mpsc;
use ue_client::call;

/// Test items (not the real table).
const POTION: ItemId = ItemId(389_010_000);
const SWORD: ItemId = ItemId(120_010_041);
const MAX_WEIGHT: i32 = 500;
const CAP: Gold = Gold(2_100_000_000);
const NORMAL: ETradeType = ETradeType::Normal;
/// How long a leave waits for a pending Exchange (`ItemDeps::pending_deadline`), short for the tests.
const PENDING_DEADLINE: Duration = Duration::from_secs(2);

fn item(id: ItemId, countable: i32, weight: i32, duration: i32) -> Item {
    Item {
        item_id: id,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration,
        countable,
    }
}

fn content() -> Content {
    content_in(common::dorion())
}

/// The test content with the harness's zone defined as `zone`.
fn content_in(zone: ro_content::ZoneDefinition) -> Content {
    let mut builder = common::content_builder(zone);
    for (id, countable, weight, duration) in [(POTION, 1, 2, 0), (SWORD, 0, 30, 100)] {
        builder = builder
            .item(item(id, countable, weight, duration))
            .item_base(ItemBase {
                item_base_id: ItemId(id.0 / 1000 * 1000),
                extension_number: 0,
            });
    }
    builder
        .level_actor(
            common::DORION_LEVEL,
            placed(
                remote::NEAR_NPC,
                udp::NPC_C.name,
                Some(7114),
                VIEWER + Vec3::new(3000.0, 0.0, 0.0),
            ),
        )
        .level_actor(
            common::DORION_LEVEL,
            LevelActor {
                placement: None,
                ..placed(
                    remote::WORLD_SETTINGS,
                    udp::WORLD_SETTINGS.name,
                    None,
                    Vec3::ZERO,
                )
            },
        )
        .npc_init_seed(remote::npc_seed(7114))
        .build()
        .unwrap()
}

fn setup() -> ZoneSetup {
    ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
        1,
        None,
        remote::NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap()
}

fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

fn potions(serial: i64, amount: u32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), POTION, amount, 0)
}

fn sword(serial: i64) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), SWORD, 1, 100)
}

/// The viewer (connected) beside its partner (2 m east, no connection).
struct Trade {
    h: Harness,
    pawn: u32,
    jobs: mpsc::Receiver<PersistJob>,
    partner: PlayerId,
    partner_pawn: ObjectRef,
    partner_admission: AdmissionId,
    content: Content,
    metrics: PrometheusHandle,
}

async fn beside_a_partner() -> Trade {
    beside_a_partner_with(|_| {}).await
}

/// [`beside_a_partner`] in an instance with other dependencies.
async fn beside_a_partner_with(edit: impl FnOnce(&mut InstanceDeps) + 'static) -> Trade {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let mut h = Harness::new_using(setup(), &tuning(128, 0), Some(&recorder), move |deps| {
        deps.session.content = Arc::new(content());
        deps.persist = persist;
        deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        deps.items.gold_carry_cap = CAP;
        deps.items.pending_deadline = PENDING_DEADLINE;
        edit(deps);
    })
    .await;
    let pawn = h.pawn_channel();
    let (partner, ids) = h.subject(VIEWER + Vec3::new(200.0, 0.0, 0.0));
    let nation = h.instance.player(h.viewer).unwrap().player.nation;
    h.instance.player_mut(partner).unwrap().nation = nation;
    h.tcp.drain().await;
    let partner_admission = AdmissionId::new(10_000 + h.next_subject);
    let mut t = Trade {
        h,
        pawn,
        jobs,
        partner,
        partner_pawn: ObjectRef::new(ids.pawn.0),
        partner_admission,
        content: content(),
        metrics,
    };
    let viewer = t.h.viewer;
    t.set_items(
        viewer,
        &[(inv(0), potions(11, 40)), (inv(1), sword(12))],
        100,
    );
    t.set_items(partner, &[(inv(0), potions(21, 10))], 500);
    t.h.update();
    t
}

impl Trade {
    /// One more player beside the viewer, of its nation, with its pawn.
    fn another(&mut self, at: Vec3) -> (PlayerId, ObjectRef) {
        let (id, ids) = self.h.subject(at);
        let nation = self.viewer().nation;
        self.h.instance.player_mut(id).unwrap().nation = nation;
        (id, ObjectRef::new(ids.pawn.0))
    }

    /// One more player 3 m south of the viewer that enters holding `held` (so the instance's serial registry
    /// knows its items).
    fn holder_of(&mut self, held: &[(SlotRef, ItemInstance)]) -> PlayerId {
        self.h.next_subject += 1;
        let n = self.h.next_subject;
        let mut player = common::player(&common::warrior_row(), 1);
        player.character =
            ro_util::CharacterId(self.h.character.0 + 1000 + i64::try_from(n).unwrap());
        player.actor_id = ro_game::unit::ActorId::new(5000 + n).unwrap();
        player.unit.position = VIEWER + Vec3::new(0.0, -300.0, 0.0);
        for (at, item) in held {
            let stack = self.content.items.get(item.item).unwrap().is_stack();
            player.inventory.place(*at, *item, stack).unwrap();
        }
        self.h
            .instance
            .add_player(player, AdmissionId::new(10_000 + n))
            .unwrap()
    }

    /// The viewer's pawn as the other players name it.
    fn viewer_pawn(&self) -> ObjectRef {
        self.h.instance.pawn_ref(self.h.viewer).unwrap()
    }

    /// A request of `who` (no connection) to the player of `target`, then an acknowledged tick.
    fn ask_as(&mut self, who: PlayerId, target: &ObjectRef) {
        self.h.instance.trade_rpc(
            who,
            TradeRpc::Request {
                target: Some(target.clone()),
                kind: NORMAL,
            },
        );
        self.h.ack();
    }

    /// The players of the trade of `who`, the asker first.
    fn trade_of(&self, who: PlayerId) -> Option<[PlayerId; 2]> {
        self.h.instance.trade_of(who)
    }

    /// Lets the request cooldown of every player pass.
    fn later(&mut self) {
        self.h.clock.advance(Duration::from_secs(3));
        self.h.ack();
    }

    fn set_items(&mut self, who: PlayerId, items: &[(SlotRef, ItemInstance)], gold: i64) {
        let mut inventory = Inventory::new();
        for (at, held) in items {
            let stack = self.content.items.get(held.item).unwrap().is_stack();
            inventory.place(*at, *held, stack).unwrap();
        }
        let weight = i32::try_from(inventory.total_weight(&self.content.items).unwrap()).unwrap();
        let player = self.h.instance.player_mut(who).unwrap();
        player.inventory = inventory;
        player.weight.carried = weight;
        player.weight.maximum = MAX_WEIGHT;
        player.gold = Gold(gold);
    }

    fn violations(&self, kind: &str) -> f64 {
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

    fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    fn rpc<R: Rpc>(&mut self, rpc: &R) {
        let reliable = R::INFO.reliable.unwrap_or(true);
        let bunch = self.h.client.actor_calls(
            self.pawn,
            reliable,
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
        self.h.ack();
    }

    /// A request of the partner, then an acknowledged tick.
    fn partner(&mut self, rpc: TradeRpc) {
        self.h.instance.trade_rpc(self.partner, rpc);
        self.h.ack();
    }

    fn ask(&mut self) {
        self.rpc(&pawn::SendServerTradeTargetParams {
            trade_target_player: Some(self.partner_pawn.clone()),
            trade_type: Some(NORMAL),
        });
    }

    fn open(&mut self) {
        let mark = self.mark();
        self.ask();
        self.partner(TradeRpc::Agree { kind: NORMAL });
        assert_eq!(
            self.calls::<pawn::ExchangeAgreeTradeClinetSendParams>(mark)
                .len(),
            1,
            "vacuum guard: the window opened"
        );
    }

    fn offer(&mut self, slot: i32, count: i32) {
        self.rpc(&pawn::ServerTradeItemParams {
            slot: Some(slot),
            count: Some(count),
        });
    }

    fn decide(&mut self) {
        self.rpc(&pawn::ServerTradeDecideParams {
            trade_type: Some(NORMAL),
            players_count: Some(2),
        });
    }

    fn viewer(&self) -> &ro_game::player::Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    fn partner_player(&self) -> &ro_game::player::Player {
        &self.h.instance.player(self.partner).unwrap().player
    }

    fn trade_job(&mut self) -> Option<TradeJob> {
        while let Ok(job) = self.jobs.try_recv() {
            if let PersistJob::Trade(job) = job {
                return Some(*job);
            }
        }
        None
    }

    /// Whether the window closed with everything given back.
    fn ended_back(&self, mark: usize) -> bool {
        self.calls::<pawn::ClinetTradeItemlerVerildiParams>(mark)
            .iter()
            .any(|c| c.is_back)
    }
}

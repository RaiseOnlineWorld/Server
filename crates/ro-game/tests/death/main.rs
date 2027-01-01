//! Death and revive (plan Phase 3 Task 26; K141, K142, K151, R3-08): the death experience loss
//! against the observed death of the official session 2026-12-12 (`official-session-mining.md` §9),
//! the death funnel of players and monsters, the town revive, the town return's reasons 2 and 3,
//! the channel change in combat and the PvP reward. The instance runs hand-ticked with an injected
//! clock and a seeded RNG (R-ARCH-8); the wire records go through the simulated engine client
//! (`common/remote.rs`). No database, no fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/item_rows.rs"]
mod item_rows;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/never_sent.rs"]
mod unsent;
#[allow(
    dead_code,
    reason = "the combat tests' world; these tests use its content only"
)]
#[path = "../combat/world.rs"]
mod world;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod checks;
mod dungeon;
mod kill_coin;
mod loss;
mod monster;
mod never_sent;
mod player;
mod pvp;
mod revive;
mod skill_revive;
mod town;
mod town_force;

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::item::CountingSerials;
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::AbnormalType;
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::TcpMessage;
use ro_protocol::udp;
use ro_util::{Exp, ZoneId};
use tokio::sync::mpsc;

use crate::remote::{Harness, VIEWER, tuning};

/// `MaxExp[82]` of `content.level_exp` (`LEVEL_UP`, verified K68).
pub const MAX_EXP_82: i64 = 5_532_899_200;
/// `MaxExp[85]`.
pub const MAX_EXP_85: i64 = 7_987_211_031;
/// `content.awake_level` row 1 (`need_maximum_experience`).
pub const AWAKE_1: i64 = 8_865_804_244;
/// The observed death: the Priest's experience before it (`official-session-mining.md` §8, §9).
pub const EXP_BEFORE_DEATH: i64 = 4_133_322_085;
/// The observed loss (K142).
pub const OBSERVED_LOSS: i64 = 221_315_968;

/// The test content: one monster with `max_health` HP 3 m east of the viewer, the level rows of
/// the observed death and the first awake level.
pub fn content(max_health: i32) -> ContentBuilder {
    world::content_at(max_health, VIEWER + Vec3::X * 300.0)
        .level(1, Exp(30))
        .level(5, Exp(1_200))
        .level(6, Exp(2_000))
        .level(82, Exp(MAX_EXP_82))
        .level(85, Exp(MAX_EXP_85))
        .awake_level(1, 85, Exp(AWAKE_1))
}

/// The viewer of a zone TCP login joined over UDP, the monster spawned and in view, the viewer
/// normal (not blinking) at level 82 with the observed experience; the persistence queue takes the
/// item transactions of the wear.
pub async fn harness(content: ContentBuilder) -> (Harness, NpcKey, mpsc::Receiver<PersistJob>) {
    let (h, npc, jobs, _) = harness_with(content, None).await;
    (h, npc, jobs)
}

/// [`harness`] whose viewer is stored with `health` (the warrior's when `None`), and the metrics of
/// its instance (the violation counters).
pub async fn harness_with(
    content: ContentBuilder,
    health: Option<i32>,
) -> (
    Harness,
    NpcKey,
    mpsc::Receiver<PersistJob>,
    metrics_exporter_prometheus::PrometheusHandle,
) {
    let recorder = metrics_exporter_prometheus::PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let content = content.build().unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 1023,
        },
        ActorIdRange {
            first: 1024,
            last: 4095,
        },
    )
    .unwrap();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_entering(
        setup,
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = content;
            deps.persist = persist;
            // A new item (the Kill Coin of a kill) draws its serial here, as on the server.
            deps.items.serials = Some(Box::new(CountingSerials::starting_at(5_000)));
        },
        health,
    )
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(world::FIRST_DELAY);
    h.update();
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.abnormal_type = AbnormalType::Normal;
        viewer.level = 82;
        viewer.exp = Exp(EXP_BEFORE_DEATH);
    }
    let near: Vec<NpcKey> = h
        .instance
        .npcs()
        .iter()
        .filter(|(_, n)| n.unit.position.distance(VIEWER) < 1000.0)
        .map(|(k, _)| k)
        .collect();
    assert_eq!(near.len(), 1);
    let _ = h.tcp.drain().await;
    (h, near[0], jobs, metrics)
}

/// The violations of `kind` the instance counted.
pub fn violations(metrics: &metrics_exporter_prometheus::PrometheusHandle, kind: &str) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\"")))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}

/// A thread-local log capture (the tick runs on the test's thread).
#[derive(Clone, Default)]
pub struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);

impl Captured {
    /// Captures the debug lines of this thread until the guard drops.
    pub fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    /// How many captured lines contain `msg`.
    pub fn count(&self, msg: &str) -> usize {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter(|l| l.contains(msg))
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

/// Applies `effects` in one apply pass at the last tick's time (between ticks).
pub fn apply(h: &mut Harness, effects: Vec<Effect>) {
    let mut effects = effects;
    h.instance.apply(&mut effects);
}

/// A hit of `amount` from `from` on `to` (a basic swing's damage).
pub fn hit(from: UnitRef, to: UnitRef, amount: i32) -> Effect {
    Effect::Damage {
        from,
        to,
        amount,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }
}

/// The skill id of the test stun (no content row: the entry is applied as it is).
pub const STUN_MAGIC: i32 = 30_900_047;

/// A stun (`BuffType` 47, a freeze-slot lock) on the viewer for `lasting` from the clock's now: the
/// entry as a landing applies it (G-P3-23).
pub fn stun_viewer(h: &Harness, lasting: Duration) -> Effect {
    use ro_util::Clock;
    let viewer = UnitRef::Player(h.viewer);
    Effect::ApplyBuff {
        to: viewer,
        buff: ro_game::buff::Buff {
            magic: ro_content::MagicId(STUN_MAGIC),
            kind: ro_game::buff::BuffType::STUN,
            ends_at: h.clock.now() + lasting,
            caster: viewer,
            applied: ro_game::buff::AppliedAmounts::default(),
            debuff: true,
            speed_percent: 100,
        },
    }
}

/// Kills the viewer with a monster's hit of its whole HP.
pub fn kill_viewer(h: &mut Harness, npc: NpcKey) {
    let hp = h.instance.player(h.viewer).unwrap().player.unit.health;
    apply(
        h,
        vec![hit(UnitRef::Npc(npc), UnitRef::Player(h.viewer), hp)],
    );
}

/// The calls `R` the client got on a spawned NPC's `channel` after delivered index `from`.
pub fn npc_calls_since<R: ro_protocol::rep::Rpc>(h: &Harness, from: usize, channel: u32) -> Vec<R> {
    h.client.delivered[from..]
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::NPC_C))
        .filter_map(|item| match item {
            ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                Some(ue_client::decode::<R>(&params))
            }
            _ => None,
        })
        .collect()
}

/// The s2c 0x38 refusals among `msgs`: reason and value.
pub fn refusals(msgs: &[TcpMessage]) -> Vec<(u8, f32)> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::TownTeleportReject(r) => Some((r.reject_reason, r.reject_value)),
            _ => None,
        })
        .collect()
}

/// The s2c 0x05 transforms among `msgs`.
pub fn transforms(msgs: &[TcpMessage]) -> Vec<&ro_protocol::tcp::ActorInitTransform> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorInitTransform(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// Advances the clock by `by` and runs one acknowledged tick.
pub fn later(h: &mut Harness, by: Duration) {
    h.clock.advance(by);
    h.ack();
}

/// A second test player at `at` (actor NetGUIDs assigned, so the viewer opens its pawn), not
/// blinking, of `nation`.
pub fn other_player(h: &mut Harness, at: Vec3, nation: ro_content::Nation) -> PlayerId {
    other_player_with_ids(h, at, nation).0
}

/// [`other_player`] with its actor NetGUIDs.
pub fn other_player_with_ids(
    h: &mut Harness,
    at: Vec3,
    nation: ro_content::Nation,
) -> (PlayerId, ro_game::player::PlayerActorIds) {
    let (id, ids) = h.subject(at);
    let p = h.instance.player_mut(id).unwrap();
    p.abnormal_type = AbnormalType::Normal;
    p.nation = nation;
    p.unit.faction = ro_game::unit::Faction(nation);
    (id, ids)
}

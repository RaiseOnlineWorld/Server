//! The wire harness: the viewer of a zone TCP login joined over UDP, one monster 3 m east of it whose
//! box holds gold, the records its client gets and the calls it makes.

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_content::{BoxMode, NpcStat, Stat, ValueStatus};
use ro_game::gm::{GmCommand, GmError, GmOutcome, PremiumOrder, execute};
use ro_game::instance::ActorIdRange;
use ro_game::npc::{NpcConfig, NpcKey};
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::{AbnormalType, Player};
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::ESwitchPremiumResultCode as Code;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::udp;
use ro_util::{Clock, Gold, ZoneId};
use tokio::sync::mpsc;

use super::remote::{Harness, VIEWER, tuning};
use super::ue_client::{self, call};
use super::{common, content_builder, world};

pub struct Wire {
    pub h: Harness,
    pub npc: NpcKey,
    pub jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
}

pub async fn wire() -> Wire {
    let stat = NpcStat {
        money: Some(Stat {
            value: 100.0,
            status: ValueStatus::Guessed,
        }),
        box_mode: Some(Stat {
            value: BoxMode::Shared,
            status: ValueStatus::Guessed,
        }),
        ..world::stat(world::MAX_HEALTH)
    };
    let content = content_builder(VIEWER + Vec3::X * 300.0)
        .npc_stat(stat)
        .drop_link(world::MONSTER, world::MONSTER.0)
        .build()
        .unwrap();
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
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_entering(
        setup,
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = content;
            deps.persist = persist;
            deps.items.gold_carry_cap = Gold(2_100_000_000);
        },
        None,
    )
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(world::FIRST_DELAY);
    h.update();
    h.instance.player_mut(h.viewer).unwrap().abnormal_type = AbnormalType::Normal;
    let npc = h.instance.npcs().iter().next().map(|(k, _)| k).unwrap();
    let mut w = Wire {
        h,
        npc,
        jobs,
        metrics,
    };
    // The entry is authorised, so the controller's `SocialSystemComponent` exists.
    w.controller_call(&pc::AuthorizeEnterGameParams {});
    w.h.tcp.drain().await;
    w
}

impl Wire {
    pub fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    pub fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    /// The wall clock, Unix seconds.
    pub fn now_s(&self) -> i64 {
        self.h.clock.unix_millis() / 1000
    }

    /// The client calls `rpc` on its controller (one tick).
    pub fn controller_call<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pc_channel();
        let bunch =
            self.h
                .client
                .actor_calls(channel, true, &[call(rpc, &udp::MMO_PLAYER_CONTROLLER_C)]);
        self.h.send(&[bunch]);
    }

    /// `Server_SwitchPremiumType(index)`, then the codes and kinds answered to it.
    pub fn switch(&mut self, index: u8) -> Vec<(Code, u8)> {
        let mark = self.mark();
        self.controller_call(&pc::ServerSwitchPremiumTypeParams {
            premium_index: Some(index),
        });
        self.results(mark)
            .into_iter()
            .map(|r| {
                (
                    r.result_code.unwrap_or(Code::Success),
                    r.premium_type.unwrap_or(0),
                )
            })
            .collect()
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    pub fn results(&self, mark: usize) -> Vec<pc::ClientSwitchPremiumResultParams> {
        self.controller_items(mark)
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, params)
                    if name == pc::ClientSwitchPremiumResultParams::NAME =>
                {
                    Some(ue_client::decode(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The `Client_PremiumStateChange` calls on the controller's component since `mark`.
    pub fn changes(&self, mark: usize) -> Vec<social::ClientPremiumStateChangeParams> {
        self.social_calls(mark)
    }

    /// What arrived on the controller's channel since `mark`.
    fn controller_items(&self, mark: usize) -> impl Iterator<Item = ue_client::Item> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(move |d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
    }

    fn social_calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.controller_items(mark)
            .filter_map(|item| match item {
                ue_client::Item::SubRpc(_, name, params) if name == R::INFO.name => {
                    Some(ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The admin API's command, through World, while the instance ticks.
    pub async fn gm(&mut self, order: PremiumOrder) -> Result<GmOutcome, GmError> {
        let ctx = self.h.gm_context();
        let command = GmCommand::Premium {
            character: self.h.character,
            order,
        };
        let task = tokio::spawn(async move { execute(&ctx, command).await });
        let outcome = self.h.run_until(task).await;
        self.h.ack();
        outcome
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

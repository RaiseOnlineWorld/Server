//! The wire harness of the progression tests: a zone TCP login joined over UDP through the simulated
//! engine client (`common/remote.rs`), its pawn's records, its client calls and its violation
//! counters.

use std::num::NonZeroUsize;
use std::sync::Arc;

use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_content::test_support::ContentBuilder;
use ro_game::effect::Effect;
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::player::tcp_out::ServerEvents;
use ro_game::unit::PlayerId;
use ro_net_ue::replication::ContentObject;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_protocol::rep::Rpc;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{FString, udp};
use ro_util::Exp;
use tokio::sync::mpsc;

use crate::remote::{Harness, empty_setup, tuning};
use crate::ue_client::{self, call};
use crate::{common, with_levels};

/// The joined viewer of a harness, its persistence jobs and its violation counters.
pub(crate) struct Wire {
    pub(crate) h: Harness,
    pub(crate) pawn: u32,
    pub(crate) jobs: mpsc::Receiver<PersistJob>,
    metrics: PrometheusHandle,
    authorized: bool,
}

/// A joined viewer on the client's levels.
pub(crate) async fn wire() -> Wire {
    wire_with(with_levels(common::content_builder(common::dorion()))).await
}

/// A joined viewer on `builder`'s content; the persistence handle has no writer.
pub(crate) async fn wire_with(builder: ContentBuilder) -> Wire {
    wire_with_events(builder, ServerEvents::default()).await
}

/// [`wire_with`] on a server whose running events are `events` (a death match, a snow war).
pub(crate) async fn wire_with_events(builder: ContentBuilder, events: ServerEvents) -> Wire {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let (persist, jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = builder.build().unwrap();
    let h = Harness::new_using(
        empty_setup(),
        &tuning(128, 0),
        Some(&recorder),
        move |deps| {
            deps.session.content = Arc::new(content);
            deps.session.events = events;
            deps.persist = persist;
        },
    )
    .await;
    let pawn = h.pawn_channel();
    let mut w = Wire {
        h,
        pawn,
        jobs,
        metrics,
        authorized: false,
    };
    w.h.tcp.drain().await;
    w
}

impl Wire {
    pub(crate) fn player(&self) -> &Player {
        &self.h.instance.player(self.h.viewer).unwrap().player
    }

    pub(crate) fn player_mut(&mut self) -> &mut Player {
        self.h.instance.player_mut(self.h.viewer).unwrap()
    }

    pub(crate) fn set(&mut self, level: i32, exp: i64) {
        let p = self.player_mut();
        p.level = level;
        p.exp = Exp(exp);
    }

    pub(crate) fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The RPC names on `channel` after `mark`, in order.
    pub(crate) fn names_on(&self, channel: u32, mark: usize) -> Vec<&'static str> {
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                ue_client::Item::Rpc(name, _) => Some(name),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn names(&self, mark: usize) -> Vec<&'static str> {
        self.names_on(self.pawn, mark)
    }

    pub(crate) fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        self.h.calls_since::<R>(mark, self.pawn)
    }

    /// Applies `effects` between ticks, then one tick writes their records.
    pub(crate) fn apply(&mut self, effects: Vec<Effect>) {
        let mut effects = effects;
        self.h.instance.apply(&mut effects);
        self.h.tick();
    }

    pub(crate) fn gain(&mut self, player: PlayerId, amount: i64) {
        self.apply(vec![Effect::GainExp {
            player,
            amount: Exp(amount),
            reason: EExpChangeProcessTye::Monster,
        }]);
    }

    /// The client calls the pawn RPCs `rpcs` in one bunch (one tick).
    pub(crate) fn pawn_rpc<R: Rpc>(&mut self, rpc: &R) {
        let bunch = self.h.client.actor_calls(
            self.pawn,
            true,
            &[call(rpc, &udp::MODULAR_PLAYER_CHARACTER_C)],
        );
        self.h.send(&[bunch]);
    }

    /// The client calls `rpc` on its controller's `SocialSystemComponent` (one tick).
    pub(crate) fn social_rpc<R: Rpc>(&mut self, rpc: &R) {
        let pc_channel = self.h.pc_channel();
        if !self.authorized {
            self.authorized = true;
            let bunch = self.h.client.actor_calls(
                pc_channel,
                true,
                &[call(
                    &pc::AuthorizeEnterGameParams {},
                    &udp::MMO_PLAYER_CONTROLLER_C,
                )],
            );
            self.h.send(&[bunch]);
        }
        let controller = self.h.session().actor_ids().unwrap().controller;
        let target = ContentObject::ClientSubObject(ObjectRef {
            net_guid: ObjectRef::DEFAULT_GUID,
            export: Some(Box::new(ObjectExport {
                flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
                path: Some(ObjectPath {
                    outer: ObjectRef::new(controller.0),
                    name: FString::new("SocialSystemComponent"),
                    network_checksum: udp::SOCIAL_SYSTEM_COMPONENT_C.checksum,
                }),
            })),
        });
        let bunch = self.h.client.object_calls(
            pc_channel,
            &target,
            &[call(rpc, &udp::SOCIAL_SYSTEM_COMPONENT_C)],
        );
        self.h.send(&[bunch]);
    }

    /// The value of the metric `name` without a look at its labels.
    pub(crate) fn metric(&self, name: &str) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    pub(crate) fn violations(&self, kind: &str) -> f64 {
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

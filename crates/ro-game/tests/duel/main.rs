//! The duel and the anger gauge (plan Phase 7 Tasks 19 and 20; `docs/phase-7/re-duel.md`): the state
//! machine alone (`book`), who may harm and help whom (`rules`), and the duel through the instance with the
//! simulated engine client (`flow`, `ends`). The viewer is connected; its partner is a second player of the
//! instance without a connection, whose requests go through the inbound seam (`Instance::duel_rpc`).
//!
//! No duel was captured, so there is no byte golden.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "../common/mod.rs"]
mod common;
#[path = "../common/remote.rs"]
mod remote;
#[path = "../common/ue_client.rs"]
mod ue_client;
#[path = "../common/zone_join.rs"]
mod zone_join;

mod anger;
mod book;
mod ends;
mod flow;
mod rules;

use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_content::{Content, Nation, ZoneDefinition};
use ro_game::combat::DamageKind;
use ro_game::duel::{DuelPhase, DuelRpc, NO_STAKE_SLOT};
use ro_game::effect::Effect;
use ro_game::player::{AbnormalType, Player};
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::rep::Rpc;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;

use crate::remote::{Harness, VIEWER, empty_setup, tuning};
use crate::ue_client::{Item, call, decode, items};

/// The HP of both, far above every hit of the tests.
pub const HEALTH: i32 = 1_000;

/// The viewer (connected) and its partner 2 m east.
pub struct Pair {
    pub h: Harness,
    pub partner: PlayerId,
}

/// Two players of one nation, who may not fight in Dorion.
pub async fn pair() -> Pair {
    pair_in(common::content(), None).await
}

/// [`pair`] with `content`, the partner of `nation` (the viewer's when `None`).
pub async fn pair_in(content: Content, nation: Option<Nation>) -> Pair {
    let mut h = Harness::new_using(empty_setup(), &tuning(128, 0), None, move |deps| {
        deps.session.content = Arc::new(content);
    })
    .await;
    let own = h.instance.player(h.viewer).unwrap().player.nation;
    let (partner, _) = h.subject(VIEWER + Vec3::X * 200.0);
    let mut p = Pair { h, partner };
    for (who, nation) in [(p.h.viewer, own), (partner, nation.unwrap_or(own))] {
        p.ready_to_fight(who, nation);
    }
    p.h.update();
    p
}

/// Dorion changed by `edit`.
pub fn zone(edit: impl FnOnce(&mut ZoneDefinition)) -> Content {
    let mut zone = common::dorion();
    edit(&mut zone);
    common::content_with_zone(zone)
}

impl Pair {
    /// Gives `who` its HP and nation, and ends its spawn protection.
    pub fn ready_to_fight(&mut self, who: PlayerId, nation: Nation) {
        let player = self.h.instance.player_mut(who).unwrap();
        player.abnormal_type = AbnormalType::Normal;
        player.nation = nation;
        player.unit.faction = Faction(nation);
        player.unit.max_health = HEALTH;
        player.unit.health = HEALTH;
    }

    /// One more player at `at`, of the viewer's nation.
    pub fn another(&mut self, at: Vec3) -> PlayerId {
        let (id, _) = self.h.subject(at);
        let nation = self.player(self.h.viewer).nation;
        self.ready_to_fight(id, nation);
        id
    }

    pub fn player(&self, who: PlayerId) -> &Player {
        &self.h.instance.player(who).unwrap().player
    }

    pub fn pawn(&self, who: PlayerId) -> ObjectRef {
        self.h.instance.pawn_ref(who).unwrap()
    }

    /// The phase of the duel of `who`.
    pub fn phase(&self, who: PlayerId) -> Option<DuelPhase> {
        self.player(who).unit.combat.duel.map(|tie| tie.phase)
    }

    pub fn mark(&self) -> usize {
        self.h.client.delivered.len()
    }

    /// The calls `R` on the viewer's controller since `mark`.
    pub fn calls<R: Rpc>(&self, mark: usize) -> Vec<R> {
        let channel = self.h.pc_channel();
        self.h.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                Item::Rpc(name, params) if name == R::INFO.name => Some(decode::<R>(&params)),
                _ => None,
            })
            .collect()
    }

    /// The viewer's client calls `rpc` on its controller, then an acknowledged tick.
    pub fn rpc<R: Rpc>(&mut self, rpc: &R) {
        let channel = self.h.pc_channel();
        let bunch =
            self.h
                .client
                .actor_calls(channel, true, &[call(rpc, &udp::MMO_PLAYER_CONTROLLER_C)]);
        self.h.send(&[bunch]);
        self.h.ack();
    }

    /// A request of a player without a connection, then an acknowledged tick.
    pub fn as_player(&mut self, who: PlayerId, rpc: DuelRpc) {
        self.h.instance.duel_rpc(who, rpc);
        self.h.ack();
    }

    /// `asker` asks `asked`.
    pub fn ask(&mut self, asker: PlayerId, asked: PlayerId) {
        let target = Some(self.pawn(asked));
        self.as_player(asker, DuelRpc::Ask { target });
    }

    /// `who` accepts the question of `asker`.
    pub fn accept(&mut self, who: PlayerId, asker: PlayerId) {
        let asker = Some(self.pawn(asker));
        self.as_player(who, DuelRpc::Accept { asker });
    }

    /// `a` and `b` go through question, stake and ready: the countdown runs.
    pub fn agree(&mut self, a: PlayerId, b: PlayerId) {
        self.ask(a, b);
        self.accept(b, a);
        for who in [a, b] {
            self.as_player(
                who,
                DuelRpc::Stake {
                    slot: NO_STAKE_SLOT,
                    gold: 0,
                },
            );
        }
        for who in [a, b] {
            self.as_player(who, DuelRpc::Ready);
        }
        assert_eq!(
            self.phase(a),
            Some(DuelPhase::Countdown),
            "vacuum guard: the duel started"
        );
    }

    /// The viewer and its partner fight.
    pub fn fight(&mut self) {
        self.agree(self.h.viewer, self.partner);
        self.later(3);
        assert_eq!(self.phase(self.partner), Some(DuelPhase::Fight));
    }

    /// `seconds` pass, a tick each.
    pub fn later(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.h.clock.advance(Duration::from_secs(1));
            self.h.ack();
        }
    }

    /// One apply pass with a hit per `(from, to, amount)`, in this order.
    pub fn hits(&mut self, hits: &[(PlayerId, PlayerId, i32)]) {
        let mut effects = hits
            .iter()
            .map(|(from, to, amount)| Effect::Damage {
                from: UnitRef::Player(*from),
                to: UnitRef::Player(*to),
                amount: *amount,
                kind: DamageKind::Basic,
                magic: None,
            })
            .collect();
        self.h.instance.apply(&mut effects);
    }
}

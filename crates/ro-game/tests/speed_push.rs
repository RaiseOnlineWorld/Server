//! The s2c 0x24 run-cap push and the speed-modifier path (plan Phase 2 Task 23; K96, K99, K113 Q9;
//! R-10, R-11, G-P2-17):
//! - a change of a player's speed modifiers that moves its run cap pushes the entity's 0x24 in the
//!   same apply pass, and the speed check judges with the new cap from the next state on;
//! - an unchanged run cap pushes nothing, and nothing is pushed at entry;
//! - after a 0x24 the slot is neutral and a cast window ends (the client's `SpeedPercend` is 1.0),
//!   then the registered percent modifiers re-apply themselves after the 0x24;
//! - a lowered cap never refuses a move sent before it (history points keep their cap, Task 22);
//! - walk and run have no wire signal: a player is judged at the run cap.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::movement::{MountSpeed, PercentModifier, Reapplied, SpeedModifiers, SpeedSlot};
use ro_game::player::{Player, SkillShortcut};
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::enums::EWalkType;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    ActorMaxWalkSpeedSet, Pong, PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState,
    SkillCast,
};
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Clock, ZoneId};
use std::time::Duration;
use zone_join::Zone;

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
/// The pawn's run cap (`MaxWalkSpeed`, catalog fact `pawn.movement.max_walk_speed_cm_per_s`).
const RUN: f32 = 450.0;
/// A mount's run cap (test value, cm/s).
const MOUNT: f32 = 800.0;

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: common::DORION_LEVEL.to_owned(),
        world_settings: None,
        level_actors: Vec::new(),
        npc_actor_ids: ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    }
}

/// The logged-in player of a hand-ticked instance, moving east from where it entered.
struct Mover {
    z: Zone,
    id: PlayerId,
    start: Vec3,
    /// The owner timestamp of the last state (client seconds).
    ts: f64,
    /// How far east of `start` the client is (cm).
    east: f32,
}

impl Mover {
    async fn new() -> Self {
        let z = zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await;
        let id = z.instance.player_id(z.character).unwrap();
        let start = z.instance.unit(UnitRef::Player(id)).unwrap().position;
        let mut m = Self {
            z,
            id,
            start,
            ts: 0.0,
            east: 0.0,
        };
        m.advance(Duration::from_secs(1));
        m.tick();
        m.z.tcp.drain().await;
        m
    }

    fn advance(&self, by: Duration) {
        self.z.clock.advance(by);
    }

    fn tick(&mut self) {
        self.z.instance.tick(self.z.clock.now());
    }

    fn player(&self) -> &Player {
        &self.z.instance.player(self.id).unwrap().player
    }

    fn modifiers(&self) -> SpeedModifiers {
        self.player().unit.speed
    }

    /// Applies new modifiers as a system's effect would (the apply phase), then runs a tick, which
    /// sends what apply queued.
    fn set(&mut self, modifiers: SpeedModifiers) {
        self.z.instance.apply(&mut vec![Effect::SetSpeedModifiers {
            unit: UnitRef::Player(self.id),
            modifiers,
        }]);
        self.tick();
    }

    fn mounted(&self, speed: f32) -> SpeedModifiers {
        SpeedModifiers {
            mount: Some(MountSpeed::Known(speed)),
            ..self.modifiers()
        }
    }

    fn queue(&mut self, msg: TcpMessage) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.z.character,
                admission: self.z.admission,
                msg,
            })
            .unwrap();
    }

    /// Runs `states` states east at `speed` cm/s, five a second; returns how many were refused.
    fn run(&mut self, speed: f32, states: u16) -> u32 {
        let mut refused = 0;
        for _ in 0..states {
            self.advance(Duration::from_millis(200));
            self.east += speed * 0.2;
            self.ts += 0.2;
            let to = self.start + Vec3::X * self.east;
            self.queue(state(to, self.ts));
            self.tick();
            if self
                .z
                .instance
                .unit(UnitRef::Player(self.id))
                .unwrap()
                .position
                != to
            {
                refused += 1;
                // the client goes on from where the server holds it
                self.east = self
                    .z
                    .instance
                    .unit(UnitRef::Player(self.id))
                    .unwrap()
                    .position
                    .x
                    - self.start.x;
            }
        }
        refused
    }

    async fn received(&mut self) -> Vec<TcpMessage> {
        self.z.tcp.drain().await
    }
}

/// A c2s 0x02 state at `position` with owner timestamp `ts`.
fn state(position: Vec3, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(0),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

fn pushes(msgs: &[TcpMessage]) -> Vec<ActorMaxWalkSpeedSet> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorMaxWalkSpeedSet(p) => Some(p.clone()),
            _ => None,
        })
        .collect()
}

// covers: tcp:0x24:actor_max_walk_speed_set
#[tokio::test]
async fn cap_change_pushes_0x24_in_the_same_tick() {
    let mut m = Mover::new().await;
    assert_eq!(m.modifiers().max_walk_speed(), RUN);
    let mounted = m.mounted(MOUNT);
    m.set(mounted);
    let got = pushes(&m.received().await);
    assert_eq!(
        got,
        [ActorMaxWalkSpeedSet {
            actor_id: m.player().actor_id.get(),
            max_walk_speed: MOUNT,
        }]
    );
    // and back: the lowered cap is pushed too
    let on_foot = SpeedModifiers {
        mount: None,
        ..m.modifiers()
    };
    m.set(on_foot);
    let got = pushes(&m.received().await);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].max_walk_speed, RUN);
}

#[tokio::test]
async fn unchanged_cap_pushes_nothing() {
    let mut m = Mover::new().await;
    // the same modifiers again
    let same = m.modifiers();
    m.set(same);
    // a percent change: the client keeps it in `SpeedPercend`, not in `MaxWalkSpeed`
    let percent = SpeedModifiers {
        slot: SpeedSlot::Percent(150),
        ..m.modifiers()
    };
    m.set(percent);
    let got = m.received().await;
    assert!(pushes(&got).is_empty(), "{got:?}");
    assert_eq!(m.modifiers().slot, SpeedSlot::Percent(150), "applied");
    // vacuum guard: a run-cap change does push
    let mounted = m.mounted(MOUNT);
    m.set(mounted);
    assert_eq!(pushes(&m.received().await).len(), 1);
}

/// Nothing pushes 0x24 at entry: none of the 9 captured sessions holds one (blockers C-8). The
/// login helper reads the 7 messages of the entry burst (Task 32); nothing else follows them, so
/// no 0x24 hides in or after the burst, for the first player or for one entering later.
#[tokio::test]
async fn no_0x24_at_entry() {
    let mut z = zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await;
    let mut second = z.login("Ikinci", common::KARUS_TOWN).await;
    for _ in 0..10 {
        z.clock.advance(Duration::from_millis(33));
        z.instance.tick(z.clock.now());
    }
    let first = z.tcp.drain().await;
    let later = second.tcp.drain().await;
    assert!(first.is_empty(), "{first:?}");
    assert!(later.is_empty(), "{later:?}");
    // vacuum guard: a run-cap change reaches the same connection
    let id = z.instance.player_id(z.character).unwrap();
    let modifiers = SpeedModifiers {
        mount: Some(MountSpeed::Known(MOUNT)),
        ..z.instance.player(id).unwrap().player.unit.speed
    };
    z.instance.apply(&mut vec![Effect::SetSpeedModifiers {
        unit: UnitRef::Player(id),
        modifiers,
    }]);
    z.instance.tick(z.clock.now());
    assert_eq!(pushes(&z.tcp.drain().await).len(), 1);
}

#[tokio::test]
async fn speed_check_follows_the_pushed_cap() {
    let mut m = Mover::new().await;
    // vacuum guard: on foot, the mount's speed is refused
    assert!(m.run(MOUNT, 15) > 0, "800 cm/s on foot");
    m.advance(Duration::from_secs(2));
    m.tick();
    let mounted = m.mounted(MOUNT);
    m.set(mounted);
    m.advance(Duration::from_secs(1));
    assert_eq!(m.run(MOUNT, 25), 0, "the mounted cap from the push on");
    assert!(m.run(MOUNT * 1.5, 25) > 0, "and no more");
}

/// Review Focus 4 (holds by design since Task 22: every history point keeps the cap it was judged
/// with): the cap drops while the client still runs at the old one; the states sent before it are
/// not refused, the sustained old speed is.
#[tokio::test]
async fn lowered_cap_does_not_refuse_moves_sent_before_it() {
    let mut m = Mover::new().await;
    let mounted = m.mounted(MOUNT);
    m.set(mounted);
    m.advance(Duration::from_secs(1));
    assert_eq!(m.run(MOUNT, 10), 0, "mounted");
    let on_foot = SpeedModifiers {
        mount: None,
        ..m.modifiers()
    };
    m.set(on_foot);
    // the state the client sent at the mounted speed just before the dismount
    assert_eq!(m.run(MOUNT, 1), 0, "not refused");
    // vacuum guard: the mounted speed sustained on foot is refused
    assert!(m.run(MOUNT, 25) > 0);
}

/// R-10: no wire signal toggles walk and run (a native field swap; the client sends no
/// `ServerMove*`), so the player stays judged at the run cap, whatever it sends.
#[tokio::test]
async fn walk_run_judgement_follows_the_evidence() {
    let mut m = Mover::new().await;
    assert_eq!(m.modifiers().walk_type, EWalkType::Sprint);
    assert_eq!(m.run(150.0, 10), 0, "walking");
    assert_eq!(m.run(RUN, 25), 0, "running");
    assert_eq!(
        m.modifiers().walk_type,
        EWalkType::Sprint,
        "still judged as running"
    );
    // vacuum guard: beyond the run cap and its tolerance
    assert!(m.run(RUN * 1.5, 25) > 0);
}

/// A test-only percent modifier: +50 %, told to the client with a marker message.
struct Boost;

/// The marker the test modifier sends (any s2c message would do).
const MARKER: TcpMessage = TcpMessage::Pong(Pong {
    sub_op: 1,
    qpc_ticks: 4242,
    widget_ping: false,
});

impl PercentModifier for Boost {
    fn name(&self) -> &'static str {
        "test boost"
    }

    fn reapply(&self, _player: &Player) -> Option<Reapplied> {
        Some(Reapplied {
            slot: SpeedSlot::Percent(150),
            messages: vec![MARKER],
        })
    }
}

/// The client's `SpeedPercend` is 1.0 after a 0x24, so a registered percent modifier re-applies
/// itself after it: its message follows the 0x24 and its slot is the server's again.
#[tokio::test]
async fn percent_modifiers_are_resent_after_0x24() {
    let mut m = Mover::new().await;
    m.z.instance.register_percent_modifier(Box::new(Boost));
    let mounted = m.mounted(MOUNT);
    m.set(mounted);
    let got = m.received().await;
    let push = got
        .iter()
        .position(|msg| matches!(msg, TcpMessage::ActorMaxWalkSpeedSet(_)))
        .expect("the 0x24");
    let marker = got.iter().position(|msg| *msg == MARKER).expect("re-sent");
    assert!(push < marker, "after the 0x24: {got:?}");
    assert_eq!(m.modifiers().slot, SpeedSlot::Percent(150));
    m.advance(Duration::from_secs(1));
    assert_eq!(m.run(MOUNT * 1.5, 25), 0, "judged at the re-applied +50 %");
}

/// Without a registered modifier the slot is neutral after a 0x24 (the client's `SpeedPercend` is
/// 1.0), even if it was set before: the check judges base × 1.0 from that tick.
#[tokio::test]
async fn after_0x24_the_check_judges_base_times_one() {
    let mut m = Mover::new().await;
    let boosted = SpeedModifiers {
        slot: SpeedSlot::Percent(150),
        mount: Some(MountSpeed::Known(MOUNT)),
        ..m.modifiers()
    };
    m.set(boosted);
    assert_eq!(pushes(&m.received().await).len(), 1);
    assert_eq!(m.modifiers().slot, SpeedSlot::Neutral);
    m.advance(Duration::from_secs(1));
    assert!(m.run(MOUNT * 1.5, 25) > 0, "the slot is gone");
}

/// A speed buff is the client's `SpeedPercend` too: a 0x24 resets it, and the buff layer re-applies
/// it at once (Task 28): its s2c 0x23 follows the 0x24 and the check keeps the raised limit.
#[tokio::test]
async fn a_0x24_is_followed_by_the_speed_buff_again() {
    let mut m = Mover::new().await;
    m.z.instance.player_mut(m.id).unwrap().skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: common::SPRINT,
    }];
    m.queue(TcpMessage::SkillCast(SkillCast {
        phase: ro_protocol::enums::MagicOpcodeBluePrint::MagicCasting,
        cast_mode: ro_protocol::enums::MagicSendType::TargetLocation,
        skill_id: u32::try_from(common::SPRINT).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(0.0),
        target_pos_y: Some(0.0),
        target_pos_z: Some(0.0),
    }));
    m.tick();
    // vacuum guard: the buff raises the limit
    assert_eq!(m.run(RUN * 1.5, 10), 0, "Sprint");
    let _ = m.received().await;
    let mounted = m.mounted(RUN + 1.0);
    m.set(mounted);
    let got = m.received().await;
    let push = got
        .iter()
        .position(|msg| matches!(msg, TcpMessage::ActorMaxWalkSpeedSet(_)))
        .expect("the 0x24");
    let again = got
        .iter()
        .position(|msg| matches!(msg, TcpMessage::MagicType4Damage(_)))
        .expect("the speed buff's 0x23 again");
    assert!(push < again, "after the 0x24: {got:?}");
    assert_eq!(m.modifiers().slot, SpeedSlot::Percent(150));
    assert_eq!(
        m.run((RUN + 1.0) * 1.5, 10),
        0,
        "the buff's +50 % holds after the 0x24"
    );
}

/// s2c 0x24 is `[0x24][u64 actor id][f32 max walk speed]`, 13 bytes; it round trips, a frame one
/// byte short or long is refused, and it has its catalog frame kind.
#[test]
fn max_walk_speed_round_trips_and_refuses_malformed_frames() {
    let msg = TcpMessage::ActorMaxWalkSpeedSet(ActorMaxWalkSpeedSet {
        actor_id: 9001,
        max_walk_speed: 450.0,
    });
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    let mut expected = vec![0x24];
    expected.extend_from_slice(&9001_u64.to_le_bytes());
    expected.extend_from_slice(&450.0_f32.to_le_bytes());
    assert_eq!(bytes, expected);
    assert_eq!(bytes.len(), 13);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
    assert!(decode_tcp(Dir::S2C, &bytes[..12]).is_err());
    let mut long = bytes.clone();
    long.push(0);
    assert!(decode_tcp(Dir::S2C, &long).is_err());
    assert!(
        ro_game::player::tcp_out::framing(&msg).is_some(),
        "0x24 has its catalog frame kind (guessed: plain)"
    );
}

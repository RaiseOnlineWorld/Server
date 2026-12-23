//! Where a caster comes to rest (Phase 4 Task 23, round 2), on the wire: the client stops at once at
//! a cast (`NativeStopAllMovement`, before the request leaves), but its last movement state still
//! says that it runs, and the next one, at most 0.183 s later, carries the place where it stands.
//! Official captures: 24 of 61 own cast bars opened while the last state said 440 to 685 cm/s; the next
//! state of every one of them said 0, 0 to 90 cm further on, and the 20 that came to their landing were
//! all accepted. A client that walks on sends c2s 0x16 and no landing.

use std::time::Duration;

use glam::Vec3;
use ro_game::npc::NpcKey;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EMovementMode, ReplicationType};
use ro_protocol::tcp::{
    PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState, SendRemoveSkillLock,
    ServerPlayerMagicAttackArrowTargeted,
};
use ro_util::Clock;

use crate::harness::{CASTING, EFFECTING, capture_logs, on_self, targeted};
use crate::remote::Harness;
use crate::rows::{ARROW_ITEM, HEALING_SPRING, healing_spring, paladin_arrow};
use crate::wire::{caster_and_monster, give, kinds};

const SHOT: i32 = 30_900_041;
/// The base run speed (`MaxWalkSpeed`).
const RUN: f32 = 450.0;
const MS: fn(u64) -> Duration = Duration::from_millis;

/// A caster with a shot and a heal, its clock and the way it has run (along +Y, across the line to the
/// monster).
struct Runner {
    h: Harness,
    npc: NpcKey,
    from: Vec3,
    opened: std::time::Instant,
    stamp: f64,
    _jobs: tokio::sync::mpsc::Receiver<ro_game::persist::PersistJob>,
}

impl Runner {
    async fn new() -> Self {
        let skills = vec![paladin_arrow(SHOT, 1, 100, 35, 0.0), healing_spring()];
        let (mut h, npc, jobs) = caster_and_monster(1_000_000, skills).await;
        give(&mut h, 0, ARROW_ITEM, 10, 9_000_002);
        let from = h.viewer_at();
        let opened = h.clock.now();
        Self {
            h,
            npc,
            from,
            opened,
            stamp: 1.0,
            _jobs: jobs,
        }
    }

    /// The message of a movement state `way` cm along the run, at `speed`.
    fn state(&mut self, way: f32, speed: f32) -> TcpMessage {
        self.stamp += 0.05;
        let at = self.from + Vec3::Y * way;
        let [x, y, z] = ro_game::movement::broadcast::velocity_bytes(Vec3::Y * speed);
        TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
            smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
                sync_flags: 0x01 | 0x02 | 0x08 | 0x20,
                owner_timestamp: self.stamp,
                world_time_seconds: self.stamp,
                movement_mode: Some(EMovementMode::MoveWalking),
                position_x: Some(at.x),
                position_y: Some(at.y),
                position_z: Some(at.z),
                yaw_byte: Some(0),
                velocity_x_byte: Some(x),
                velocity_y_byte: Some(y),
                velocity_z_byte: Some(z),
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        })
    }

    fn report(&mut self, way: f32, speed: f32) {
        let msg = self.state(way, speed);
        self.h.send_tcp(msg);
    }

    /// Moves the clock to `ms` after the open, less the tick the next message runs in.
    fn at(&mut self, ms: u64) {
        let due = self.opened + MS(ms);
        let now = self.h.clock.now();
        self.h.clock.advance(due.saturating_duration_since(now));
    }

    /// Runs up to `way` 0 at the run speed, one state each 0.18 s.
    fn run_up(&mut self) {
        for step in [-243.0, -162.0, -81.0, 0.0] {
            self.report(step + 243.0, RUN);
            self.h.clock.advance(MS(130));
        }
        self.from += Vec3::Y * 243.0;
        assert_eq!(self.h.viewer_at(), self.from, "vacuum guard: it ran");
    }

    fn actor(&self) -> u64 {
        self.h.instance.npc(self.npc).unwrap().actor_id.get()
    }

    fn shot(&self) -> TcpMessage {
        TcpMessage::ServerPlayerMagicAttackArrowTargeted(ServerPlayerMagicAttackArrowTargeted {
            skill_id: SHOT,
            target_actor_id: self.actor(),
            target_realm: ReplicationType::AiRep,
        })
    }

    async fn open(&mut self, skill: i32) {
        let cast = if skill == SHOT {
            targeted(CASTING, SHOT, self.actor())
        } else {
            on_self(CASTING, skill)
        };
        self.h.send_tcp(TcpMessage::SkillCast(cast));
        self.opened = self.h.clock.now();
        let told = kinds(&self.h.tcp.drain().await);
        assert!(told.contains(&"0x19"), "vacuum guard: opened: {told:?}");
    }

    /// The landing request of `skill`; whether it was accepted (s2c 0x20).
    async fn land(&mut self, skill: i32) -> bool {
        let mana = self.mana();
        let msg = if skill == SHOT {
            self.shot()
        } else {
            TcpMessage::SkillCast(on_self(EFFECTING, skill))
        };
        self.h.send_tcp(msg);
        let accepted = self.accepted().await;
        assert_eq!(
            self.mana() < mana,
            accepted,
            "a refused landing costs nothing, an accepted one its MP"
        );
        accepted
    }

    async fn accepted(&mut self) -> bool {
        let results: Vec<bool> = self
            .h
            .tcp
            .drain()
            .await
            .iter()
            .filter_map(|m| match m {
                TcpMessage::MagicAttackResult(r) => Some(r.is_success),
                _ => None,
            })
            .collect();
        assert_eq!(results.len(), 1, "one answer: {results:?}");
        results[0]
    }

    fn mana(&self) -> i32 {
        self.h
            .instance
            .player(self.h.viewer)
            .unwrap()
            .player
            .unit
            .mana
    }
}

/// The case of the user's log (2026-12-20 20:31:21): it runs into range and shoots; its state before
/// the shot says it runs, the next one says it stands 76 cm further on.
#[tokio::test]
async fn a_runner_that_stops_for_its_shot_hits() {
    let mut r = Runner::new().await;
    r.run_up();
    r.open(SHOT).await;
    r.at(20);
    r.report(76.0, 0.0);
    r.at(400);
    assert!(r.land(SHOT).await);
}

/// The same with a cast bar, and the braking spread over the next states.
#[tokio::test]
async fn a_runner_that_brakes_over_the_next_states_lands_its_cast_bar() {
    let mut r = Runner::new().await;
    r.run_up();
    r.open(HEALING_SPRING).await;
    for (ms, way, speed) in [(60, 40.0, 300.0), (150, 70.0, 120.0), (260, 80.0, 0.0)] {
        r.at(ms);
        r.report(way, speed);
    }
    r.at(1470);
    assert!(r.land(HEALING_SPRING).await);
}

/// A caster that runs on lands nothing, whatever it says of its speed at the end.
#[tokio::test]
async fn a_runner_that_keeps_running_lands_nothing() {
    for (skill, end) in [(SHOT, 400), (HEALING_SPRING, 1470)] {
        let mut r = Runner::new().await;
        r.run_up();
        r.open(skill).await;
        for ms in (60..end).step_by(180) {
            r.at(ms);
            #[expect(clippy::cast_precision_loss, reason = "a small test number")]
            let way = RUN * ms as f32 / 1000.0;
            r.report(way, RUN);
        }
        r.at(end);
        assert!(!r.land(skill).await, "{skill}");
    }
}

/// Without any state after the open the server does not know that the runner stopped.
#[tokio::test]
async fn a_runner_that_never_reports_its_rest_lands_nothing() {
    let mut r = Runner::new().await;
    r.run_up();
    r.open(SHOT).await;
    r.at(400);
    assert!(!r.land(SHOT).await);
}

/// The way to the rest: what the caster runs in 0.2 s (90 cm) and the tolerance (30 cm).
#[tokio::test]
async fn the_rest_lies_within_the_way_of_one_state_interval() {
    for (way, lands) in [(119.0, true), (121.0, false)] {
        let mut r = Runner::new().await;
        r.run_up();
        r.open(SHOT).await;
        r.at(200);
        r.report(way, 0.0);
        r.at(400);
        assert_eq!(r.land(SHOT).await, lands, "{way} cm");
    }
}

/// The time of the braking: a state that still moves 0.2 s after the open, or later, is a caster that
/// walks, however slowly.
#[tokio::test]
async fn a_caster_that_still_moves_after_one_state_interval_walks() {
    for (ms, lands) in [(200, true), (260, false)] {
        let mut r = Runner::new().await;
        r.run_up();
        r.open(HEALING_SPRING).await;
        r.at(ms - 50);
        r.report(10.0, 60.0);
        r.at(600);
        r.report(20.0, 0.0);
        r.at(1470);
        assert_eq!(r.land(HEALING_SPRING).await, lands, "{ms} ms");
    }
}

/// A caster whose last state said 0 ran for up to one state interval before the open (official frames
/// 153457 and 164895: 29 and 21 cm on).
#[tokio::test]
async fn a_caster_that_started_to_run_since_its_last_state_lands() {
    let mut r = Runner::new().await;
    r.report(0.0, 0.0);
    r.open(SHOT).await;
    r.at(100);
    r.report(80.0, 0.0);
    r.at(400);
    assert!(r.land(SHOT).await);
}

/// After its rest the caster may not leave it: the tolerance counts from there, once and for all.
#[tokio::test]
async fn the_rest_is_taken_once() {
    for (way, lands) in [(105.0, true), (107.0, false)] {
        let mut r = Runner::new().await;
        r.run_up();
        r.open(HEALING_SPRING).await;
        r.at(50);
        r.report(76.0, 0.0);
        r.at(900);
        r.report(way, 0.0);
        r.at(1470);
        assert_eq!(r.land(HEALING_SPRING).await, lands, "{way} cm");
    }
}

/// A stalled connection delivers everything at once: the run, the open, the rest and the shot of one
/// tick are judged in their order.
#[tokio::test]
async fn a_burst_of_one_tick_is_judged_in_its_order() {
    for (rest, lands) in [(76.0, true), (200.0, false)] {
        let mut r = Runner::new().await;
        r.run_up();
        let msgs = [
            r.state(60.0, RUN),
            TcpMessage::SkillCast(targeted(CASTING, SHOT, r.actor())),
            r.state(60.0 + rest, 0.0),
        ];
        for msg in msgs {
            r.h.inbound
                .try_send(ro_game::instance::InstanceInput::Tcp {
                    character: r.h.character,
                    admission: r.h.admission,
                    msg,
                })
                .unwrap();
        }
        r.h.tick();
        let _ = r.h.tcp.drain().await;
        r.opened = r.h.clock.now();
        r.at(400);
        assert_eq!(r.land(SHOT).await, lands, "{rest} cm");
    }
}

/// The rest and the shot of one tick: the shot is judged after the rest, also one that came too far.
#[tokio::test]
async fn a_rest_that_comes_with_its_shot_counts() {
    for (rest, lands) in [(76.0, true), (200.0, false)] {
        let mut r = Runner::new().await;
        r.run_up();
        r.open(SHOT).await;
        r.at(400);
        let mana = r.mana();
        for msg in [r.state(rest, 0.0), r.shot()] {
            r.h.inbound
                .try_send(ro_game::instance::InstanceInput::Tcp {
                    character: r.h.character,
                    admission: r.h.admission,
                    msg,
                })
                .unwrap();
        }
        r.h.tick();
        assert_eq!(r.accepted().await, lands, "{rest} cm");
        assert_eq!(r.mana() < mana, lands);
    }
}

fn release(skill: i32) -> TcpMessage {
    TcpMessage::SendRemoveSkillLock(SendRemoveSkillLock {
        skill_id: u32::try_from(skill).unwrap(),
    })
}

/// c2s 0x16 does not close the cast on the server. Official frames 197567 → 197570 and 49411 → 49414:
/// the client released the lock as it walked off at the end of the bar, sent the landing 18 ms later
/// and was answered with success. A release of 0 cuts the end of the previous shot's animation: an
/// archer's 0x16 with 0 right after the next open did not stop that shot.
// covers: tcp:0x16:send_remove_skill_lock
#[tokio::test]
async fn a_released_lock_does_not_close_the_cast() {
    for (skill, end, released) in [
        (HEALING_SPRING, 1450, HEALING_SPRING),
        (HEALING_SPRING, 1270, HEALING_SPRING),
        (SHOT, 100, 0),
        (SHOT, 380, SHOT),
    ] {
        let mut r = Runner::new().await;
        r.open(skill).await;
        r.at(end);
        r.h.send_tcp(release(released));
        let _ = r.h.tcp.drain().await;
        r.at(if skill == SHOT { 400 } else { 1470 });
        assert!(r.land(skill).await, "{skill} after a release of {released}");
    }
}

/// A landing that comes later than one state interval after the release of its skill was not on its way:
/// the observers were told that the caster gave the cast up, so it lands nothing and costs nothing.
#[tokio::test]
async fn a_cast_that_was_given_up_lands_nothing() {
    for (skill, end, landing) in [(HEALING_SPRING, 1260, 1470), (SHOT, 100, 400)] {
        let mut r = Runner::new().await;
        r.open(skill).await;
        r.at(end);
        r.h.send_tcp(release(skill));
        let _ = r.h.tcp.drain().await;
        r.at(landing);
        assert!(!r.land(skill).await, "{skill}");
    }
}

/// Two releases of one tick are told once.
#[tokio::test]
async fn two_releases_of_one_tick_are_told_once() {
    let mut r = Runner::new().await;
    r.open(HEALING_SPRING).await;
    for _ in 0..2 {
        r.h.inbound
            .try_send(ro_game::instance::InstanceInput::Tcp {
                character: r.h.character,
                admission: r.h.admission,
                msg: release(HEALING_SPRING),
            })
            .unwrap();
    }
    r.h.tick();
    let told =
        r.h.tcp
            .drain()
            .await
            .iter()
            .filter(|m| matches!(m, TcpMessage::SkillLockRemovedBroadcast(_)))
            .count();
    assert_eq!(told, 1);
}

/// The message of a state in the air, `way` cm along the run and `height` cm above the ground.
fn falling(r: &mut Runner, way: f32, height: f32, speed: f32) -> TcpMessage {
    let TcpMessage::PositionSmoothsyncState(mut msg) = r.state(way, speed) else {
        unreachable!()
    };
    let s = &mut msg.smooth_sync_state;
    s.movement_mode = Some(EMovementMode::MoveFalling);
    s.position_z = s.position_z.map(|z| z + height);
    TcpMessage::PositionSmoothsyncState(msg)
}

/// A shot in a jump. The client does not stop in the air (`MMOWaitSkillMove` returns while it falls)
/// and gives the cast up in its next tick there (`OnNativeTick`), so a landing only comes when it
/// touched the ground first: it then still brakes, for one state interval from the touch, and its rest
/// counts by the way along the ground. One that stays in the air, or runs on, lands nothing.
#[tokio::test]
async fn a_jumper_lands_its_cast_only_from_its_rest_on_the_ground() {
    /// (ms after the open, way, height, speed, in the air)
    type State = (u64, f32, f32, f32, bool);
    let cases: [(&str, f32, &[State], bool); 6] = [
        (
            "a running jump that touches down and brakes",
            RUN,
            &[
                (150, 60.0, 30.0, RUN, true),
                (330, 100.0, 0.0, 150.0, false),
                (500, 110.0, 0.0, 0.0, false),
            ],
            true,
        ),
        (
            "a jump on the spot",
            0.0,
            &[(150, 0.0, 10.0, 0.0, true), (330, 0.0, 0.0, 0.0, false)],
            true,
        ),
        (
            "still in the air",
            RUN,
            &[(150, 60.0, 90.0, RUN, true), (1400, 100.0, 60.0, RUN, true)],
            false,
        ),
        (
            "runs on after the touch",
            RUN,
            &[
                (150, 60.0, 30.0, RUN, true),
                (330, 90.0, 0.0, 100.0, false),
                (510, 100.0, 0.0, 100.0, false),
                (900, 110.0, 0.0, 0.0, false),
            ],
            false,
        ),
        ("at the top of a jump, and never down", 0.0, &[], false),
        (
            "comes to rest too far away",
            RUN,
            &[(150, 60.0, 30.0, RUN, true), (330, 130.0, 0.0, 0.0, false)],
            false,
        ),
    ];
    for (case, speed, states, lands) in cases {
        let mut r = Runner::new().await;
        let jump = falling(&mut r, 0.0, 140.0, speed);
        r.h.send_tcp(jump);
        r.open(HEALING_SPRING).await;
        for &(ms, way, height, speed, air) in states {
            r.at(ms);
            let msg = if air {
                falling(&mut r, way, height, speed)
            } else {
                r.state(way, speed)
            };
            r.h.send_tcp(msg);
        }
        r.at(1470);
        assert_eq!(r.land(HEALING_SPRING).await, lands, "{case}");
    }
}

/// The measured time of a shot: the arrow leaves with the bow's animation, 0.31 to 0.53 s after the
/// open whatever the skill's `CastTime` (117 official shots), so only one before 0.2 s is early.
#[tokio::test]
async fn a_shot_is_early_only_before_half_of_the_bows_draw() {
    for (ms, early) in [(300, false), (210, false), (150, true)] {
        let mut r = Runner::new().await;
        r.open(SHOT).await;
        r.at(ms);
        let (logs, _guard) = capture_logs();
        assert!(r.land(SHOT).await, "it lands either way");
        assert_eq!(
            logs.text().contains("arrow released sooner"),
            early,
            "{ms} ms: {}",
            logs.text()
        );
    }
}

/// The log of a refused landing tells what it was judged by (the next report is read from it).
#[tokio::test]
async fn a_refused_landing_logs_its_distance_and_its_way() {
    let mut r = Runner::new().await;
    r.run_up();
    r.open(SHOT).await;
    r.at(200);
    r.report(150.0, 0.0);
    r.at(400);
    let (logs, _guard) = capture_logs();
    assert!(!r.land(SHOT).await);
    let lines = logs.lines("DEBUG", "arrow release refused");
    assert_eq!(lines.len(), 1, "{}", logs.text());
    for part in ["interrupted", "distance_m=", "way_cm=150", "since_open_ms="] {
        assert!(lines[0].contains(part), "{part}: {}", lines[0]);
    }
}

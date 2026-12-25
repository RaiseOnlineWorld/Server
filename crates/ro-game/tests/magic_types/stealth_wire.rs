//! What the clients are told of a stealth (Phase 4 Task 23; G-P3-132): the two carriers the official
//! server used for other players' stealths in the capture `full-proxy-20261206-190608` (three starts
//! and three ends): s2c 0x09 `actor_state_delta` with `state_tag` 7 and the state (the row's
//! `state_change`; 0 at the end) and the pawn's replicated `m_bInvisibilityType` with the same value;
//! and the owner's skill panel, s2c 0x10 `stealth_skill_notice` (`OnInitializeStealth`). The server
//! sends every observer the same: the client itself hides a hostile player and shows a friendly one
//! translucent (`SteahChange`, `docs/phase-4/re-combat.md` RE-22).

use std::time::Duration;

use glam::Vec3;
use ro_content::{MagicId, Nation};
use ro_game::combat::hp_change::DamageKind;
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::magic::type9::{Detection, Stealth, StealthState};
use ro_game::player::{AbnormalType, SkillShortcut};
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::SteahSkillInitTye;
use ro_protocol::tcp::{ActorStateDelta, StealthSkillNotice};
use ro_protocol::udp::ModularPlayerCharacterCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Clock, ItemId, ItemSerial};

use crate::remote::{Harness, empty_setup, tuning};
use crate::rows;
use crate::ue_client::{actor_props, actor_tape};
use crate::zone_join::Login;

/// The viewer of the harness (the one that hides) and two players that see it: a friendly one of its
/// nation and a hostile one of the other.
struct Seen {
    h: Harness,
    friend: Login,
    enemy: Login,
}

impl Seen {
    async fn new() -> Self {
        let content = crate::common::content_builder(crate::common::dorion());
        let (base, effects) = rows::vanish();
        let (potion, hides) = rows::stealth_potion();
        let content = content
            .magic_def(base, effects)
            .magic_def(potion, hides)
            .item_def(crate::harness::stackable(rows::STEALTH_POTION_USE))
            .build()
            .unwrap();
        let mut h = Harness::with_content(empty_setup(), &tuning(128, 0), content).await;
        let at = h.viewer_at();
        let friend = h.zone_login("friend", at + Vec3::Y * 200.0).await;
        let enemy = h.zone_login("enemy", at + Vec3::Y * 400.0).await;
        for login in [&friend, &enemy] {
            let id = h.instance.player_id(login.character).unwrap();
            h.instance.set_view_ready(id);
            h.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
        }
        h.instance.player_mut(h.viewer).unwrap().abnormal_type = AbnormalType::Normal;
        let nation = h.instance.player(h.viewer).unwrap().player.nation;
        assert_eq!(nation, Nation::Karus);
        let id = h.instance.player_id(enemy.character).unwrap();
        let player = h.instance.player_mut(id).unwrap();
        player.nation = Nation::Elmorad;
        player.unit.faction = Faction(Nation::Elmorad);
        h.update();
        let mut seen = Self { h, friend, enemy };
        let _ = seen.records().await;
        seen
    }

    /// The records of a stealth each client got since the last call: the hider, the friend, the
    /// enemy.
    async fn records(&mut self) -> [Vec<TcpMessage>; 3] {
        let of = |msgs: Vec<TcpMessage>| {
            msgs.into_iter()
                .filter(|m| {
                    matches!(
                        m,
                        TcpMessage::ActorStateDelta(_)
                            | TcpMessage::StealthSkillNotice(_)
                            | TcpMessage::ActorInvisibilityUpdate(_)
                    )
                })
                .collect::<Vec<_>>()
        };
        [
            of(self.h.tcp.drain().await),
            of(self.friend.tcp.drain().await),
            of(self.enemy.tcp.drain().await),
        ]
    }

    fn me(&self) -> UnitRef {
        UnitRef::Player(self.h.viewer)
    }

    /// s2c 0x09 of the hider with `value`.
    fn delta(&self, value: u32) -> TcpMessage {
        TcpMessage::ActorStateDelta(ActorStateDelta {
            actor_id: self
                .h
                .instance
                .player(self.h.viewer)
                .unwrap()
                .player
                .actor_id
                .get(),
            table_selector: 0,
            state_tag: 7,
            state_value: value,
        })
    }

    fn hide(&mut self, state: StealthState, secs: u64) {
        let stealth = Stealth {
            magic: MagicId(rows::VANISH),
            state,
            until: self.h.clock.now() + Duration::from_secs(secs),
        };
        let unit = self.me();
        self.h
            .instance
            .apply(&mut vec![Effect::Stealth { unit, stealth }]);
    }

    /// The values of `m_bInvisibilityType` the hider's own client got for its pawn, in order.
    fn replicated(&self, channel: u32) -> Vec<u8> {
        invisibility(&self.h, channel)
    }
}

fn invisibility(h: &Harness, channel: u32) -> Vec<u8> {
    h.client
        .delivered
        .iter()
        .filter(|d| d.channel == channel)
        .filter_map(actor_props::<ModularPlayerCharacterCRep>)
        .filter_map(|tape| tape.values.m_b_invisibility_type.value().copied())
        .collect()
}

fn notice(init_type: SteahSkillInitTye, skill: i32) -> TcpMessage {
    TcpMessage::StealthSkillNotice(StealthSkillNotice {
        init_type,
        skill_id: u32::try_from(skill).unwrap(),
    })
}

/// `Vanish` right after running, as the user casts it: the last state before the cast says that it
/// runs, the next one that it stands. The cast bar runs 1.5 s and hides nobody before its landing.
// covers: tcp:0x09:actor_state_delta tcp:0x10:stealth_skill_notice
// covers-skill: stealth-1
#[tokio::test]
async fn a_cast_vanish_reaches_its_caster_a_friend_and_an_enemy() {
    let mut s = Seen::new().await;
    s.h.instance.player_mut(s.h.viewer).unwrap().skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: rows::VANISH,
    }];
    let from = s.h.viewer_at();
    s.h.clock.advance(Duration::from_secs(1));
    s.h.send_tcp(moving(from + Vec3::X * 80.0, 0.1, 450.0));
    let cast = |phase| TcpMessage::SkillCast(crate::harness::on_self(phase, rows::VANISH));
    s.h.send_tcp(cast(crate::harness::CASTING));
    s.h.clock.advance(Duration::from_millis(150));
    let rest = from + Vec3::X * 150.0;
    s.h.send_tcp(moving(rest, 0.25, 0.0));
    assert_eq!(s.h.viewer_at(), rest, "vacuum guard: it ran on and stopped");
    s.h.clock.advance(Duration::from_millis(1320));
    s.h.update();
    let hidden = |s: &Seen| s.h.instance.unit(s.me()).unwrap().combat.stealth;
    assert_eq!(hidden(&s), None, "the cast bar hides nobody");
    assert!(s.records().await.iter().all(Vec::is_empty));
    s.h.send_tcp(cast(crate::harness::EFFECTING));
    s.h.update();
    let stealth = hidden(&s);
    assert_eq!(
        stealth.map(|x| x.state),
        Some(StealthState::UntilMoving),
        "vacuum guard: it hides"
    );
    let [own, friend, enemy] = s.records().await;
    let on = s.delta(1);
    assert_eq!(
        own,
        [
            on.clone(),
            notice(SteahSkillInitTye::SteahInit, rows::VANISH)
        ]
    );
    assert_eq!(friend, std::slice::from_ref(&on), "the friendly observer");
    assert_eq!(enemy, [on], "the hostile observer");
    assert_eq!(s.replicated(s.h.pawn_channel()), [1], "the own pawn");
    // It moves: every one of them learns of the end.
    s.h.clock.advance(Duration::from_secs(1));
    let to = s.h.viewer_at() + Vec3::X * 100.0;
    s.h.send_tcp(walk(to));
    s.h.update();
    assert_eq!(s.h.viewer_at(), to, "vacuum guard: the move is accepted");
    let [own, friend, enemy] = s.records().await;
    let off = s.delta(0);
    assert_eq!(
        own,
        [
            off.clone(),
            notice(SteahSkillInitTye::SteahRemove, rows::VANISH)
        ]
    );
    assert_eq!(friend, std::slice::from_ref(&off));
    assert_eq!(enemy, [off]);
    assert_eq!(s.replicated(s.h.pawn_channel()), [1, 0]);
}

/// A state at `to` with the owner timestamp `at` and the speed `speed` along X.
fn moving(to: Vec3, at: f64, speed: f32) -> TcpMessage {
    let TcpMessage::PositionSmoothsyncState(mut msg) = walk(to) else {
        unreachable!()
    };
    let [x, y, z] = ro_game::movement::broadcast::velocity_bytes(Vec3::X * speed);
    let s = &mut msg.smooth_sync_state;
    s.sync_flags |= 0x08;
    (s.owner_timestamp, s.world_time_seconds) = (at, at);
    (s.velocity_x_byte, s.velocity_y_byte, s.velocity_z_byte) = (Some(x), Some(y), Some(z));
    TcpMessage::PositionSmoothsyncState(msg)
}

fn walk(to: Vec3) -> TcpMessage {
    use ro_protocol::tcp::{PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState};
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: 1.0,
            world_time_seconds: 1.0,
            movement_mode: None,
            position_x: Some(to.x),
            position_y: Some(to.y),
            position_z: Some(to.z),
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

/// Every HP loss ends a stealth, whoever causes it (`0x1457786E0` calls `RemoveStealth` for every loss,
/// `HpChange` `0x1457A61B0` for the source too): a loss without a source (a GM's), the unit's own (a
/// sacrifice of HP, its own damage over time) and the hit that a stealthed player lands on another. A
/// healing ends none, nor does its damage over time on another.
#[test]
fn every_hp_loss_ends_a_stealth() {
    use crate::harness::Types;
    type Change = fn(UnitRef, UnitRef) -> (UnitRef, UnitRef, DamageKind);
    let cases: [(&str, Change, bool); 3] = [
        ("its own", |me, _| (me, me, DamageKind::Skill), false),
        ("its hit", |me, npc| (me, npc, DamageKind::Skill), false),
        (
            "its poison",
            |me, npc| (me, npc, DamageKind::OverTime),
            true,
        ),
    ];
    for (case, change, stays) in cases {
        let mut t = Types::new(vec![rows::vanish()], None);
        let me = UnitRef::Player(t.p);
        let stealth = Stealth {
            magic: MagicId(rows::VANISH),
            state: StealthState::UntilAttacking,
            until: t.now() + Duration::from_secs(60),
        };
        let (from, to, kind) = change(me, UnitRef::Npc(t.w.npc));
        let hp = |t: &Types| t.w.instance.unit(to).unwrap().health;
        let before = hp(&t);
        t.w.instance.apply(&mut vec![
            Effect::Stealth { unit: me, stealth },
            Effect::Damage {
                from,
                to,
                amount: 5,
                kind,
                magic: None,
            },
        ]);
        assert!(hp(&t) < before, "vacuum guard: {case}");
        assert_eq!(t.me().combat.stealth.is_some(), stays, "{case}");
    }
}

/// Every end the server decides is told: damage, the deadline, a death; a teleport ends no stealth
/// (the official teleport body 0x14576E7C0 resets the stance only).
#[tokio::test]
async fn every_end_of_a_stealth_is_told_once_and_a_teleport_ends_none() {
    let mut s = Seen::new().await;
    for end in ["damage", "deadline", "death"] {
        s.hide(StealthState::UntilAttacking, 5);
        s.h.update();
        let _ = s.records().await;
        let unit = s.me();
        s.h.instance.apply(&mut vec![Effect::Teleported {
            unit,
            kind: ro_game::teleport::TeleportKind::Town,
        }]);
        assert!(
            s.h.instance.unit(unit).unwrap().combat.stealth.is_some(),
            "a teleport keeps it"
        );
        let enemy =
            s.h.instance
                .player_id(s.enemy.character)
                .map(UnitRef::Player)
                .unwrap();
        match end {
            "damage" => s.h.instance.apply(&mut vec![Effect::Damage {
                from: enemy,
                to: unit,
                amount: 1,
                kind: DamageKind::Basic,
                magic: None,
            }]),
            "deadline" => s.h.clock.advance(Duration::from_secs(6)),
            _ => {
                s.h.instance
                    .apply(&mut vec![Effect::Kill { unit, killer: None }])
            }
        }
        s.h.update();
        assert_eq!(
            s.h.instance.unit(unit).unwrap().combat.stealth,
            None,
            "vacuum guard: {end}"
        );
        let off = s.delta(0);
        let [own, friend, enemy] = s.records().await;
        assert_eq!(
            own,
            [
                off.clone(),
                notice(SteahSkillInitTye::SteahRemove, rows::VANISH)
            ],
            "{end}"
        );
        assert_eq!(friend, std::slice::from_ref(&off), "{end}");
        assert_eq!(enemy, [off], "{end}");
        assert_eq!(
            s.replicated(s.h.pawn_channel()).last(),
            Some(&0),
            "{end}: the own pawn"
        );
    }
}

/// An observer that comes later: the pawn's open and the s2c 0x03/0x05 entry carry the state, no
/// s2c 0x09 is pushed (none was captured at an appear: the captured opens carry the value).
#[tokio::test]
async fn a_later_observer_reads_the_stealth_from_the_open_and_the_entry() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let far = h.viewer_at() + Vec3::X * 9000.0;
    let (b, ids): (PlayerId, _) = h.subject(far);
    let unit = UnitRef::Player(b);
    let stealth = Stealth {
        magic: MagicId(rows::VANISH),
        state: StealthState::UntilAttacking,
        until: h.clock.now() + Duration::from_secs(80),
    };
    h.instance
        .apply(&mut vec![Effect::Stealth { unit, stealth }]);
    h.update();
    let _ = h.tcp.drain().await;
    h.move_to(b, near);
    h.update();
    let opened = crate::remote::pawn_open(&h.client.delivered[h.opens_of(ids.pawn)[0]]).1;
    assert_eq!(opened.values.m_b_invisibility_type.value(), Some(&2));
    let entry = h
        .instance
        .player(b)
        .unwrap()
        .player
        .remote_full_entry()
        .unwrap();
    assert_eq!(entry.character.full_body.unwrap().invisibility_type, 2);
    let pushed = h.tcp.drain().await;
    assert!(
        !pushed
            .iter()
            .any(|m| matches!(m, TcpMessage::ActorStateDelta(d) if d.state_tag == 7)),
        "{pushed:?}"
    );
    // A visible player's pawn carries none, and an end reaches the observer.
    let channel = h.channel_of(ids.pawn);
    h.instance.apply(&mut vec![Effect::EndStealth {
        unit,
        reason: ro_game::magic::type9::StealthEnd::Cast,
    }]);
    h.update();
    assert_eq!(invisibility(&h, channel), [2, 0]);
    let (c, visible) = h.subject(near + Vec3::Y * 100.0);
    h.update();
    assert!(h.instance.player(c).is_some());
    assert_eq!(invisibility(&h, h.channel_of(visible.pawn)), [0_u8; 0]);
}

/// The captured updates of another player's stealth, bit for bit (full-proxy-20261206-190608: state
/// 2 at frames 18293, 18812 and 20481, its end at 15888, 19889 and 22076). They hold no id.
#[tokio::test]
async fn the_stealth_updates_of_another_player_are_the_captured_ones() {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let (b, ids): (PlayerId, _) = h.subject(h.viewer_at() + Vec3::X * 1000.0);
    h.update();
    let channel = h.channel_of(ids.pawn);
    let unit = UnitRef::Player(b);
    let stealth = Stealth {
        magic: MagicId(rows::VANISH),
        state: StealthState::UntilAttacking,
        until: h.clock.now() + Duration::from_secs(80),
    };
    h.instance
        .apply(&mut vec![Effect::Stealth { unit, stealth }]);
    h.update();
    h.instance.apply(&mut vec![Effect::EndStealth {
        unit,
        reason: ro_game::magic::type9::StealthEnd::Cast,
    }]);
    h.update();
    let ours: Vec<_> = h
        .client
        .delivered
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .filter_map(actor_tape)
        .collect();
    assert_eq!(
        ours,
        [
            (vec![0xd0, 0x04, 0x00, 0x00], 25),
            (vec![0xd0, 0x00, 0x00, 0x00], 25)
        ]
    );
    // The s2c 0x09 beside it (frame 18295 with the actor id of this player).
    let placed = h.instance.player(b).unwrap();
    let mut bytes = Vec::new();
    TcpMessage::ActorStateDelta(placed.player.stealth_delta())
        .encode(&mut bytes)
        .unwrap();
    let mut expected = vec![0x09];
    expected.extend(placed.player.actor_id.get().to_le_bytes());
    expected.extend([0, 7, 0, 0, 0, 0]);
    assert_eq!(bytes, expected);
}

/// The caster's records of an instant self skill in the order the official server sent them (the
/// speed buffs of the official session 2026-12-12, e.g. frames 9523 to 9526): its own s2c 0x19 with
/// the casting phase first, the s2c 0x20 success last, nothing else about the cast. The client's
/// skill lock needs no record: its montage's own events end it (RE-Q-SIT, addendum 2).
#[tokio::test]
async fn an_instant_stealth_is_answered_like_the_official_instant_skills() {
    use ro_protocol::enums::MagicOpcodeBluePrint;
    let mut s = Seen::new().await;
    let player = s.h.instance.player_mut(s.h.viewer).unwrap();
    player
        .inventory
        .place(
            SlotRef::new(Container::Inventory, 0).unwrap(),
            ItemInstance::plain(
                ItemSerial(9_000_001),
                ItemId(rows::STEALTH_POTION_USE),
                2,
                0,
            ),
            true,
        )
        .unwrap();
    let actor = player.actor_id.get();
    player.skill_bar = vec![SkillShortcut {
        column: 0,
        slot: 0,
        fill: [0, 0],
        skill: rows::STEALTH_POTION,
    }];
    s.h.send_tcp(TcpMessage::SkillCast(crate::harness::on_self(
        crate::harness::CASTING,
        rows::STEALTH_POTION,
    )));
    let skill = u32::try_from(rows::STEALTH_POTION).unwrap();
    let cast: Vec<TcpMessage> =
        s.h.tcp
            .drain()
            .await
            .into_iter()
            .filter(|m| {
                matches!(
                    m,
                    TcpMessage::SkillCastPhaseBroadcast(_)
                        | TcpMessage::ActorStateDelta(_)
                        | TcpMessage::StealthSkillNotice(_)
                        | TcpMessage::MagicAttackResult(_)
                        | TcpMessage::SendRemoveSkillLock(_)
                )
            })
            .collect();
    let [phase, told, panel, result] = cast.as_slice() else {
        panic!("{cast:?}");
    };
    let TcpMessage::SkillCastPhaseBroadcast(p) = phase else {
        panic!("{phase:?}");
    };
    assert_eq!(
        (p.phase, p.caster_actor_id, p.skill_id),
        (MagicOpcodeBluePrint::MagicCasting, actor, skill)
    );
    assert_eq!(*told, s.delta(2));
    assert_eq!(
        *panel,
        notice(SteahSkillInitTye::SteahInit, rows::STEALTH_POTION)
    );
    let TcpMessage::MagicAttackResult(r) = result else {
        panic!("{result:?}");
    };
    assert!(r.is_success, "{r:?}");
}

/// A detection is the detector's alone (`DisableHiding`): its panel and what it sees; nobody else
/// is told, and no stealth state changes.
#[tokio::test]
async fn a_detection_is_told_to_the_detector_only() {
    let mut s = Seen::new().await;
    let unit = s.me();
    let detection = Detection {
        magic: MagicId(rows::SHARP_EYE),
        radius_cm: 2500,
        until: s.h.clock.now() + Duration::from_secs(5),
    };
    s.h.instance
        .apply(&mut vec![Effect::Detect { unit, detection }]);
    s.h.update();
    let nobody: [TcpMessage; 0] = [];
    let [own, friend, enemy] = s.records().await;
    assert_eq!(
        own,
        [notice(SteahSkillInitTye::SteahDisableInit, rows::SHARP_EYE)]
    );
    assert_eq!((friend, enemy), (nobody.to_vec(), nobody.to_vec()));
    s.h.clock.advance(Duration::from_secs(6));
    s.h.update();
    let [own, friend, enemy] = s.records().await;
    assert_eq!(
        own,
        [notice(
            SteahSkillInitTye::SteahDisableRemove,
            rows::SHARP_EYE
        )]
    );
    assert_eq!((friend, enemy), (nobody.to_vec(), nobody.to_vec()));
    // A death ends it too.
    s.h.instance
        .apply(&mut vec![Effect::Detect { unit, detection }]);
    s.h.instance
        .apply(&mut vec![Effect::Kill { unit, killer: None }]);
    s.h.update();
    let [own, ..] = s.records().await;
    assert_eq!(
        own,
        [
            notice(SteahSkillInitTye::SteahDisableInit, rows::SHARP_EYE),
            notice(SteahSkillInitTye::SteahDisableRemove, rows::SHARP_EYE),
        ]
    );
}

/// R-PROTO-8: the panel record round trips; a short, a long and an unknown form are refused.
// covers: tcp:0x10:stealth_skill_notice
#[test]
fn the_panel_record_round_trips_and_refuses_malformed_frames() {
    let msg = notice(SteahSkillInitTye::SteahRemove, rows::VANISH);
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    let mut expected = vec![0x10, 0x01];
    expected.extend(rows::VANISH.to_le_bytes());
    assert_eq!(bytes, expected);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
    assert!(decode_tcp(Dir::S2C, &bytes[..5]).is_err(), "short");
    let mut long = bytes.clone();
    long.push(0);
    assert!(decode_tcp(Dir::S2C, &long).is_err(), "long");
    bytes[1] = 4;
    assert!(decode_tcp(Dir::S2C, &bytes).is_err(), "unknown type");
}

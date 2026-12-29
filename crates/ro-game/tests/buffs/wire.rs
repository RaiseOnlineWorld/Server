//! The records of the buffs on the wire (R-PROTO-8; the golden comparison with the captured frames is
//! `tests/buffs_golden.rs`): the round trips and the malformed frames, and the records of a landing,
//! an end, a 0x24 and an observer, in the captured orders, for the viewer of a zone TCP login joined
//! over UDP (harness `common/remote.rs`).

use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::movement::{MountSpeed, SpeedModifiers, SpeedSlot};
use ro_game::npc::NpcConfig;
use ro_game::persist::PersistHandle;
use ro_game::player::{AbnormalType, SkillShortcut};
use ro_game::unit::UnitRef;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::{UserStatus, UserStatusBehaviour};
use ro_protocol::tcp::{BpU8U32U8Update, MagicType4Damage, PartyMemberStatusUpdate};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{ItemId, ItemSerial, ZoneId};

use crate::harness::{CASTING, on_self};
use crate::remote::{Harness, VIEWER, tuning};
use crate::skills::{self, every_buff};

fn encode(msg: &TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

/// R-PROTO-8: each record round trips, and a frame one byte short or long, or with a value outside
/// its enum, is refused.
#[test]
fn buff_records_round_trip_and_refuse_malformed_frames() {
    let msgs = [
        TcpMessage::MagicType4Damage(MagicType4Damage {
            actor_id: 4242,
            actor_realm: 1,
            skill_id: skills::TORTURE,
            magic_type4_kind: 2,
            stun: true,
            speed: 100.0,
            duration: 90_000.0,
        }),
        TcpMessage::BpU8U32U8Update(BpU8U32U8Update {
            slot_flag: 4,
            item_instance_id: 30_156_120,
            kind: 6,
        }),
        TcpMessage::PartyMemberStatusUpdate(PartyMemberStatusUpdate {
            character_id: 77,
            user_status_type: UserStatus::UserStatusSpeed,
            user_status_behaviour: UserStatusBehaviour::UserStatusCure,
        }),
    ];
    for msg in &msgs {
        let bytes = encode(msg);
        assert_eq!(&decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
        assert!(
            decode_tcp(Dir::S2C, &bytes[..bytes.len() - 1]).is_err(),
            "{msg:?} short"
        );
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode_tcp(Dir::S2C, &long).is_err(), "{msg:?} long");
        assert!(
            ro_game::player::tcp_out::framing(msg).is_some(),
            "a catalog frame kind"
        );
    }
    // An enum value outside UserStatus.
    let mut bad = encode(&msgs[2]);
    let at = bad.len() - 2;
    bad[at] = 200;
    assert!(decode_tcp(Dir::S2C, &bad).is_err(), "UserStatus 200");
}

/// The viewer with every test buff on its bar (instant self buffs) and a monster 3 m east.
pub(crate) async fn viewer() -> Harness {
    viewer_with(|builder| builder).await
}

/// [`viewer`] whose content `edit` adds to.
pub(crate) async fn viewer_with(
    edit: impl FnOnce(
        ro_content::test_support::ContentBuilder,
    ) -> ro_content::test_support::ContentBuilder,
) -> Harness {
    let mut builder = edit(crate::world::content_at(20_000, VIEWER + Vec3::X * 300.0));
    let skills = every_buff();
    let ids: Vec<i32> = skills.iter().map(|s| s.0.magic_id.0).collect();
    for (base, rows) in skills {
        builder = builder.magic_def(base, rows);
    }
    let content = builder.build().unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(crate::common::DORION),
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
    let (persist, _jobs) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
    let content = Arc::new(content);
    let mut h = Harness::new_using(setup, &tuning(128, 0), None, move |deps| {
        deps.session.content = content;
        deps.persist = persist;
    })
    .await;
    h.instance.populate_zone_npcs(NpcConfig {
        max_per_instance: NonZeroU32::new(100).unwrap(),
    });
    h.clock.advance(crate::world::FIRST_DELAY);
    h.update();
    {
        let p = h.instance.player_mut(h.viewer).unwrap();
        p.abnormal_type = AbnormalType::Normal;
        p.skill_bar = ids
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: slot / 10,
                slot: slot % 10,
                fill: [0, 0],
                skill,
            })
            .collect();
    }
    let _ = h.tcp.drain().await;
    h
}

/// Advances the clock by one 50 ms tick and runs it.
fn step(h: &mut Harness) {
    h.clock.advance(Duration::from_millis(50));
    h.tick();
}

/// The buff records among `msgs`, by kind, in order.
fn kinds(msgs: &[TcpMessage]) -> Vec<&'static str> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::SkillCastPhaseBroadcast(_) => Some("0x19"),
            TcpMessage::MagicAttackResult(_) => Some("0x20"),
            TcpMessage::PartyMemberMpUpdate(_) => Some("0x08/0x01"),
            TcpMessage::PartyMemberHpUpdate(_) => Some("0x08/0x00"),
            TcpMessage::CharStateAttrDelta(_) => Some("0x13/0x02"),
            TcpMessage::MagicType4Damage(_) => Some("0x23"),
            TcpMessage::BpU8U32U8Update(_) => Some("0x11"),
            TcpMessage::PartyMemberStatusUpdate(_) => Some("0x08/0x03"),
            TcpMessage::ActorMaxWalkSpeedSet(_) => Some("0x24"),
            TcpMessage::MagicType3StunActor(_) => Some("0x25/0x02"),
            _ => None,
        })
        .collect()
}

/// `Sprint` (10 of 10 captured landings: s2c 0x19, 0x08/0x01, 0x13/0x02, 0x23, 0x20): the 0x23 names
/// the viewer, the skill, `BuffType` 6, `Speed` 150 and the full 10 000 ms.
#[tokio::test]
async fn a_buff_landing_follows_the_captured_order() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(
        CASTING,
        crate::rows::SPRINT_112,
    )));
    let msgs = h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x19", "0x08/0x01", "0x13/0x02", "0x23", "0x20"],
        "{msgs:?}"
    );
    let Some(TcpMessage::MagicType4Damage(d)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicType4Damage(_)))
    else {
        panic!()
    };
    let me = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    assert_eq!(
        (
            d.actor_id,
            d.actor_realm,
            d.skill_id,
            d.magic_type4_kind,
            d.stun,
            d.speed,
            d.duration
        ),
        (me, 0, crate::rows::SPRINT_112, 6, true, 150.0, 10_000.0)
    );
}

/// Offline §5: a buff end is s2c 0x11 with `slot_flag` 4, the skill and its `BuffType`; a buff that
/// changed a value sends its s2c 0x13/0x02 first (a defence buff: the defence back).
#[tokio::test]
async fn buff_end_sends_0x11_with_the_skill_and_kind() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skills::GUARD)));
    let _ = h.tcp.drain().await;
    for _ in 0..(10 * 20 + 2) {
        step(&mut h);
    }
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x13/0x02", "0x11"], "{msgs:?}");
    let Some(TcpMessage::BpU8U32U8Update(e)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::BpU8U32U8Update(_)))
    else {
        panic!()
    };
    assert_eq!(
        (e.slot_flag, e.item_instance_id, e.kind),
        (4, skills::GUARD as u32, 2)
    );
}

/// F18 (the triage's ruling (8)): the end of a speed buff sends s2c 0x08/0x03 (the player's own id,
/// `UserStatusSpeed`, `UserStatusCure`) in the same frame, after the 0x11 (85 of 85 `Sprint` ends of
/// the official session; the reference capture's frame 5371); a `Sprint` end changes no value, so no
/// 0x13/0x02 comes. Another buff's end carries no 0x08/0x03 (the official `Undying` and `Aarvad's
/// Myth` ends).
#[tokio::test]
async fn buff_end_sends_the_party_status_record_in_the_same_frame() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(
        CASTING,
        crate::rows::SPRINT_112,
    )));
    let _ = h.tcp.drain().await;
    let mut frames = Vec::new();
    for _ in 0..(10 * 20 + 2) {
        step(&mut h);
        let msgs = h.tcp.drain().await;
        if !msgs.is_empty() {
            frames.push(msgs);
        }
    }
    let ends: Vec<&Vec<TcpMessage>> = frames
        .iter()
        .filter(|f| {
            f.iter()
                .any(|m| matches!(m, TcpMessage::BpU8U32U8Update(_)))
        })
        .collect();
    assert_eq!(ends.len(), 1);
    assert_eq!(
        kinds(ends[0]),
        ["0x11", "0x08/0x03"],
        "one tick, in this order"
    );
    let Some(TcpMessage::PartyMemberStatusUpdate(s)) = ends[0]
        .iter()
        .find(|m| matches!(m, TcpMessage::PartyMemberStatusUpdate(_)))
    else {
        panic!()
    };
    let character = h.instance.player(h.viewer).unwrap().player.character.0;
    assert_eq!(i64::from(s.character_id), character);
    assert_eq!(
        (s.user_status_type, s.user_status_behaviour),
        (
            UserStatus::UserStatusSpeed,
            UserStatusBehaviour::UserStatusCure
        )
    );
}

/// Phase 2 Task 23: an s2c 0x24 resets the client's `SpeedPercend`; the buff layer re-applies its
/// speed after it: the slot is the buff's again and its s2c 0x23, with the time it has left, follows
/// the 0x24.
#[tokio::test]
async fn percent_modifier_is_reapplied_after_0x24() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(
        CASTING,
        crate::rows::SPRINT_112,
    )));
    let _ = h.tcp.drain().await;
    for _ in 0..40 {
        step(&mut h);
    }
    let me = UnitRef::Player(h.viewer);
    let mounted = SpeedModifiers {
        mount: Some(MountSpeed::Known(600.0)),
        ..h.instance.unit(me).unwrap().speed
    };
    h.instance.apply(&mut vec![Effect::SetSpeedModifiers {
        unit: me,
        modifiers: mounted,
    }]);
    h.tick();
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x24", "0x23"], "{msgs:?}");
    let Some(TcpMessage::MagicType4Damage(d)) = msgs
        .iter()
        .find(|m| matches!(m, TcpMessage::MagicType4Damage(_)))
    else {
        panic!()
    };
    assert_eq!(d.duration, 8_000.0, "the time it has left after 2 s");
    assert_eq!(
        h.instance.unit(me).unwrap().speed.slot,
        SpeedSlot::Percent(150)
    );
}

/// `off3` §5: an actor that enters a player's view brings its buffs' s2c 0x23 with the time they have
/// left, so the observer shows the rest.
#[tokio::test]
async fn actor_entering_view_gets_the_remaining_duration() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skills::SHELTER)));
    let _ = h.tcp.drain().await;
    // 30 s later another player logs in next to the viewer and starts to see it.
    for _ in 0..(30 * 20) {
        step(&mut h);
    }
    let mut other = h.zone_login("observer", VIEWER + Vec3::Y * 200.0).await;
    let id = h.instance.player_id(other.character).unwrap();
    h.instance.set_view_ready(id);
    h.update();
    let msgs = other.tcp.drain().await;
    let viewer_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    let seen: Vec<&MagicType4Damage> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::MagicType4Damage(d) if d.actor_id == viewer_actor => Some(d),
            _ => None,
        })
        .collect();
    assert_eq!(seen.len(), 1, "{msgs:?}");
    assert_eq!(seen[0].skill_id, skills::SHELTER);
    let left = seen[0].duration;
    assert!(
        left < 900_000.0 - 29_000.0 && left > 900_000.0 - 31_000.0,
        "{left}"
    );
}

/// `official-session-mining.md` §5 (4 cancels): c2s 0x22 ends the player's own buff, answered by
/// s2c 0x13/0x02 and its 0x11 in the captured order; the client's second copy finds no buff and is
/// answered by nothing.
// covers: tcp:0x22:buff_cancel_request
#[tokio::test]
async fn a_cancel_ends_the_own_buff_with_0x13_and_0x11() {
    let mut h = viewer().await;
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skills::SHELTER)));
    let _ = h.tcp.drain().await;
    let cancel = TcpMessage::BuffCancelRequest(ro_protocol::tcp::BuffCancelRequest {
        skill_id: skills::SHELTER as u32,
    });
    h.send_tcp(cancel.clone());
    let msgs = h.tcp.drain().await;
    assert_eq!(kinds(&msgs), ["0x13/0x02", "0x11"], "{msgs:?}");
    let me = UnitRef::Player(h.viewer);
    assert!(h.instance.unit(me).unwrap().buffs.is_empty());
    h.send_tcp(cancel);
    assert!(
        kinds(&h.tcp.drain().await).is_empty(),
        "the second copy: nothing"
    );
}

/// K323 (guessed: the official note of 17 Dec 2020 and the deaths of 2026-12-12 and 2026-12-22): a
/// death ends the skill buff with its s2c 0x11, while the scroll buff gets no 0x11 and runs on with the
/// end it had.
#[tokio::test]
async fn a_death_ends_the_skill_buff_with_0x11_and_the_scroll_buff_runs_on() {
    use ro_game::buff::BuffType;
    use ro_util::Clock;
    let mut h = viewer().await;
    let me = UnitRef::Player(h.viewer);
    h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skills::SHELTER)));
    let scroll = ro_game::buff::Buff {
        magic: ro_content::MagicId(skills::SCROLL),
        kind: BuffType::EXPERIENCE,
        ends_at: h.clock.now() + Duration::from_secs(3600),
        caster: me,
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: false,
        speed_percent: 100,
    };
    h.instance.apply(&mut vec![Effect::ApplyBuff {
        to: me,
        buff: scroll,
    }]);
    step(&mut h);
    let _ = h.tcp.drain().await;
    let buffs = |h: &Harness| h.instance.unit(me).unwrap().buffs.clone();
    let before = buffs(&h);
    assert_eq!(
        before.get(BuffType::DEFENCE).map(|b| b.magic.0),
        Some(skills::SHELTER),
        "vacuum guard: the skill buff runs"
    );
    assert_eq!(
        before.get(BuffType::EXPERIENCE),
        Some(&scroll),
        "vacuum guard: the scroll buff runs"
    );
    h.instance.apply(&mut vec![Effect::Kill {
        unit: me,
        killer: None,
    }]);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    let ends: Vec<(u8, u32, u8)> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::BpU8U32U8Update(e) => Some((e.slot_flag, e.item_instance_id, e.kind)),
            _ => None,
        })
        .collect();
    assert_eq!(ends, [(4, skills::SHELTER as u32, 2)], "{msgs:?}");
    let after = buffs(&h);
    assert_eq!(after.get(BuffType::DEFENCE), None, "the skill buff ended");
    assert_eq!(
        after.get(BuffType::EXPERIENCE),
        Some(&scroll),
        "the scroll buff runs on with its end"
    );
    assert_eq!(after.len(), 1);
}

/// K352 (2) (user, from official play, 2026-12-26): a death ends every buff and debuff that came from a
/// skill. A monster's skill debuff on the player ends with its s2c 0x11 like a skill buff; the scroll
/// buff runs on.
#[tokio::test]
async fn a_death_ends_a_skill_debuff_too_and_the_scroll_buff_runs_on() {
    use ro_game::buff::BuffType;
    use ro_util::Clock;
    let mut h = viewer().await;
    let me = UnitRef::Player(h.viewer);
    let monster = h
        .instance
        .npcs()
        .iter()
        .map(|(key, _)| key)
        .next()
        .expect("the monster");
    let wither = ro_game::buff::Buff {
        magic: ro_content::MagicId(skills::WITHER),
        kind: BuffType::MAX_HEALTH,
        ends_at: h.clock.now() + Duration::from_secs(60),
        caster: UnitRef::Npc(monster),
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    let scroll = ro_game::buff::Buff {
        magic: ro_content::MagicId(skills::SCROLL),
        kind: BuffType::EXPERIENCE,
        ends_at: h.clock.now() + Duration::from_secs(3600),
        caster: me,
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: false,
        speed_percent: 100,
    };
    h.instance.apply(&mut vec![
        Effect::ApplyBuff {
            to: me,
            buff: wither,
        },
        Effect::ApplyBuff {
            to: me,
            buff: scroll,
        },
    ]);
    step(&mut h);
    let _ = h.tcp.drain().await;
    let buffs = |h: &Harness| h.instance.unit(me).unwrap().buffs.clone();
    let before = buffs(&h);
    assert_eq!(
        before
            .get(BuffType::MAX_HEALTH)
            .map(|b| (b.magic.0, b.debuff)),
        Some((skills::WITHER, true)),
        "vacuum guard: the skill debuff runs"
    );
    assert_eq!(
        before.get(BuffType::EXPERIENCE),
        Some(&scroll),
        "vacuum guard: the scroll buff runs"
    );
    h.instance.apply(&mut vec![Effect::Kill {
        unit: me,
        killer: None,
    }]);
    step(&mut h);
    let msgs = h.tcp.drain().await;
    let ends: Vec<(u8, u32, u8)> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::BpU8U32U8Update(e) => Some((e.slot_flag, e.item_instance_id, e.kind)),
            _ => None,
        })
        .collect();
    assert_eq!(ends, [(4, skills::WITHER as u32, 1)], "{msgs:?}");
    let after = buffs(&h);
    assert_eq!(
        after.get(BuffType::MAX_HEALTH),
        None,
        "the skill debuff ended"
    );
    assert_eq!(
        after.get(BuffType::EXPERIENCE),
        Some(&scroll),
        "the scroll buff runs on with its end"
    );
    assert_eq!(after.len(), 1);
}

/// A stun of `unit` for 3 s, applied between ticks.
fn stun(h: &mut Harness, unit: UnitRef) {
    use ro_util::Clock;
    let buff = ro_game::buff::Buff {
        magic: ro_content::MagicId(skills::STUN_47),
        kind: ro_game::buff::BuffType::STUN,
        ends_at: h.clock.now() + Duration::from_secs(3),
        caster: unit,
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    };
    h.instance
        .apply(&mut vec![Effect::ApplyBuff { to: unit, buff }]);
}

/// The client shows and holds a stun by the event s2c 0x25/0x02 raises (`docs/phase-4/re-combat.md`, the
/// client's stun): it goes to the stunned player and to its observers, after the 0x23. A stunned monster has
/// none.
#[tokio::test]
async fn a_stun_is_told_to_the_player_and_its_observers() {
    let mut h = viewer().await;
    let (other, _) = h.subject(VIEWER + Vec3::X * 200.0);
    h.update();
    let _ = h.tcp.drain().await;
    let monster = h
        .instance
        .npcs()
        .iter()
        .map(|(key, _)| key)
        .next()
        .expect("the monster");
    for (unit, told) in [
        (UnitRef::Player(h.viewer), true),
        (UnitRef::Player(other), true),
        (UnitRef::Npc(monster), false),
    ] {
        stun(&mut h, unit);
        step(&mut h);
        let msgs = h.tcp.drain().await;
        let records: Vec<&str> = kinds(&msgs)
            .into_iter()
            .filter(|kind| ["0x23", "0x25/0x02"].contains(kind))
            .collect();
        let want: &[&str] = if told {
            &["0x23", "0x25/0x02"]
        } else {
            &["0x23"]
        };
        assert_eq!(records, want, "{unit:?}: {msgs:?}");
        let UnitRef::Player(id) = unit else {
            continue;
        };
        let actor = h.instance.player(id).unwrap().player.actor_id.get();
        let stunned: Vec<(u64, i32)> = msgs
            .iter()
            .filter_map(|m| match m {
                TcpMessage::MagicType3StunActor(s) => Some((s.actor_id, s.skill_id)),
                _ => None,
            })
            .collect();
        assert_eq!(stunned, [(actor, skills::STUN_47)], "{unit:?}");
    }
}

/// The refusals among `msgs`: the status line (its official arguments checked) and the failed 0x20, in
/// order.
fn refusals(msgs: &[TcpMessage]) -> Vec<String> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::WriteLogFromServer(line) => {
                assert_eq!(
                    (
                        u8::from(line.message_type),
                        line.system_message_type,
                        line.reset_pvp,
                        line.log_window_type_group
                    ),
                    (16, 2, false, 1),
                    "ErrorMsg, Error, no PvP reset, the Status group (recorded)"
                );
                Some(line.log_text.to_str().unwrap().to_owned())
            }
            TcpMessage::MagicAttackResult(result) if !result.is_success => Some("0x20".to_owned()),
            _ => None,
        })
        .collect()
}

const ALREADY_ACTIVE: &str = "The skill is already in the active.";

/// A buff of a kind that runs is refused with the official text before the failed 0x20 (recorded:
/// 11 tries of the speed scroll and 55 of a class skill on 2026-12-22, 199 of class skills on 2026-12-12), and nothing else.
#[tokio::test]
async fn a_running_buff_is_refused_with_the_official_text() {
    let mut h = viewer().await;
    for (skill, told) in [
        (skills::SHELTER, vec![]),
        (skills::SHELTER, vec![ALREADY_ACTIVE, "0x20"]),
        // Another skill of the same kind.
        (skills::DEF_300, vec![ALREADY_ACTIVE, "0x20"]),
        // Vacuum guard: another kind lands.
        (skills::AARVAD, vec![]),
    ] {
        h.clock.advance(Duration::from_secs(2));
        h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skill)));
        let msgs = h.tcp.drain().await;
        assert_eq!(refusals(&msgs), told, "skill {skill}: {msgs:?}");
        assert_eq!(
            kinds(&msgs).contains(&"0x23"),
            told.is_empty(),
            "skill {skill}: {msgs:?}"
        );
    }
}

/// An item buff outside its item's levels (live play 2026-12-28: a level 80 character pressed `Exp Scroll
/// %20`, whose item has `ReqLevelMax` 75, and was refused without a line) is refused with the client's
/// level line before the failed 0x20, the piece kept; inside them it lands (vacuum guard).
// covers-skill: buff-11
#[tokio::test]
async fn an_item_outside_its_levels_is_refused_with_the_level_line() {
    let scroll = crate::item_rows::def(skills::SCROLL_ITEM, |d| {
        d.item.kind = 255;
        d.item.duration = 1;
        d.item.required_level = 0;
        d.required_maximum_level = 75;
    });
    let mut h = viewer_with(|builder| builder.item_def(scroll)).await;
    let slot = SlotRef::new(Container::Inventory, 0).unwrap();
    let piece = ItemInstance::plain(ItemSerial(1), ItemId(skills::SCROLL_ITEM), 1, 1);
    h.instance
        .player_mut(h.viewer)
        .unwrap()
        .inventory
        .place(slot, piece, false)
        .unwrap();
    for (level, told) in [
        (
            80,
            vec!["Your level= 80 must be Minimum =0  Maximum= 75 !!", "0x20"],
        ),
        (
            76,
            vec!["Your level= 76 must be Minimum =0  Maximum= 75 !!", "0x20"],
        ),
        (75, vec![]),
    ] {
        h.instance.player_mut(h.viewer).unwrap().level = level;
        h.clock.advance(Duration::from_secs(2));
        h.send_tcp(TcpMessage::SkillCast(on_self(CASTING, skills::SCROLL)));
        let msgs = h.tcp.drain().await;
        assert_eq!(refusals(&msgs), told, "level {level}: {msgs:?}");
        assert_eq!(
            kinds(&msgs).contains(&"0x23"),
            told.is_empty(),
            "level {level}: {msgs:?}"
        );
        let left = h
            .instance
            .player(h.viewer)
            .unwrap()
            .player
            .inventory
            .get(slot)
            .map_or(0, |item| item.duration);
        let kept = i32::from(!told.is_empty());
        assert_eq!(
            left, kept,
            "level {level}: the use is kept only when refused"
        );
    }
}

/// Two casts of one kind judged in the same tick: the first lands, the second is refused at its landing
/// with the same text.
#[tokio::test]
async fn a_buff_that_landed_in_the_same_tick_refuses_the_second_with_the_text() {
    use ro_util::Clock;
    let mut h = viewer().await;
    let mut effects = Vec::new();
    for skill in [skills::SHELTER, skills::DEF_300] {
        let view = h.instance.view();
        let placed = h.instance.player(h.viewer).unwrap();
        effects.extend(ro_game::magic::on_cast(
            &view,
            h.viewer,
            placed,
            &on_self(CASTING, skill),
            h.clock.now(),
        ));
    }
    let landings = effects
        .iter()
        .filter(|e| matches!(e, Effect::CastLanding(_)))
        .count();
    assert_eq!(landings, 2, "vacuum guard: both were judged free");
    h.instance.apply(&mut effects);
    h.tick();
    let msgs = h.tcp.drain().await;
    assert_eq!(refusals(&msgs), [ALREADY_ACTIVE, "0x20"], "{msgs:?}");
}

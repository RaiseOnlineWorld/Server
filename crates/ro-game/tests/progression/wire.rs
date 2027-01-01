//! The records through the simulated engine client (`common/remote.rs`): the viewer is a zone TCP
//! login joined over UDP; the client's requests are pawn RPCs (and one call on the controller's
//! `SocialSystemComponent`); the records are read on its pawn channel, an observer's on the
//! subject's channel.

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::persist::PersistJob;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::Exp;

use crate::harness::wire;
use crate::max_exp;
use crate::remote::VIEWER;

/// The opcode names of zone TCP records, for the order checks.
pub(crate) fn tcp_names(msgs: &[TcpMessage]) -> Vec<&'static str> {
    msgs.iter()
        .map(|m| match m {
            TcpMessage::PartyMemberHpUpdate(_) => "0x08/0x00",
            TcpMessage::PartyMemberMpUpdate(_) => "0x08/0x01",
            TcpMessage::CharStateAttrDelta(_) => "0x13/0x02",
            TcpMessage::ItemWeightUpdate(_) => "0x12",
            _ => "other",
        })
        .collect()
}

// covers: rpc:ModularPlayerCharacter_C.UpdateExpClinet rpc:ModularPlayerCharacter_C.ChangeExpClinet
#[tokio::test]
async fn update_exp_is_absolute_and_change_exp_is_a_delta() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    // Official session 2026-12-12, frame 39706: UpdateExpClinet 4,133,230,365, ChangeExpClinet 4692.
    w.set(82, 4_133_225_673);
    let mark = w.mark();
    w.gain(viewer, 4692);
    assert_eq!(w.names(mark), ["UpdateExpClinet", "ChangeExpClinet"]);
    let update = w.calls::<pawn::UpdateExpClinetParams>(mark);
    let change = w.calls::<pawn::ChangeExpClinetParams>(mark);
    assert_eq!(update[0].i_exp, Some(4_133_230_365));
    assert_eq!(change[0].i_exp, Some(4692));
    // The death of frame 185019: UpdateExpClinet 3,912,006,117, ChangeExpClinet −221,315,968.
    w.set(82, 4_133_322_085);
    let mark = w.mark();
    w.apply(vec![Effect::LoseExp {
        player: viewer,
        amount: Exp(221_315_968),
        reason: EExpChangeProcessTye::Monster,
    }]);
    assert_eq!(w.names(mark), ["UpdateExpClinet", "ChangeExpClinet"]);
    assert_eq!(
        w.calls::<pawn::UpdateExpClinetParams>(mark)[0].i_exp,
        Some(3_912_006_117)
    );
    assert_eq!(
        w.calls::<pawn::ChangeExpClinetParams>(mark)[0].i_exp,
        Some(-221_315_968)
    );
}

// covers: rpc:ModularPlayerCharacter_C.ChangePlayerLvlClinet rpc:ModularPlayerCharacter_C.ChangePlayerLvlMultiCast rpc:ModularPlayerCharacter_C.ChangePlayerLevelMulticast
#[tokio::test]
async fn level_up_fills_the_old_maxima_then_raises_them_and_pushes_0x13() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    // The recalc of a level 10 first, then hurt as the recording's 104 of 161.
    w.set(9, 0);
    w.gain(viewer, max_exp(9));
    assert_eq!((w.player().level, w.player().exp.0), (10, 0));
    let hurt = w.player_mut();
    hurt.unit.health = 1;
    hurt.unit.mana = 1;
    let before = w.player().clone();
    assert!(before.unit.max_health > 1 && before.unit.max_mana > 1);
    w.h.tcp.drain().await;
    let mark = w.mark();
    w.gain(viewer, max_exp(10));
    let after = w.player().clone();
    assert_eq!((after.level, after.exp.0), (11, 0));
    // Filled to the maxima of level 10, then Task 22's recalc for level 11 raised the maxima.
    let (old, new) = (&before.unit, &after.unit);
    assert!(new.max_health > old.max_health);
    assert_eq!((new.health, new.mana), (old.max_health, old.max_mana));
    assert_eq!(
        w.names(mark),
        [
            "ChangePlayerLvlMultiCast",
            "ChangePlayerLvlClinet",
            "ChangeExpClinet",
            "ChangePlayerLevelMulticast"
        ]
    );
    let level = &w.calls::<pawn::ChangePlayerLvlClinetParams>(mark)[0];
    // A zero parameter is not sent (the engine's send rule): it decodes as absent.
    assert_eq!(level.level, Some(11));
    assert_eq!(level.awake_level.unwrap_or(0), 0);
    assert_eq!(level.new_points, Some(before.stat_points + 3));
    let free = u8::try_from(before.free_skill_points() + 2).unwrap();
    assert_eq!(level.new_skill_point_free, Some(free));
    assert_eq!(level.exp.unwrap_or(0), 0);
    assert_eq!(level.new_exp, Some(max_exp(11)), "what the new level needs");
    assert_eq!(
        w.calls::<pawn::ChangeExpClinetParams>(mark)[0].i_exp,
        Some(max_exp(10))
    );
    let cast = &w.calls::<pawn::ChangePlayerLevelMulticastParams>(mark)[0];
    assert_eq!(
        (cast.new_value, cast.new_awake_value.unwrap_or(0)),
        (Some(11), 0)
    );
    let tcp = w.h.tcp.drain().await;
    let names = tcp_names(&tcp);
    assert_eq!(names[..2], ["0x08/0x00", "0x08/0x01"], "{names:?}");
    assert!(names.contains(&"0x13/0x02"), "{names:?}");
    let health: Vec<(i64, i64)> = tcp
        .iter()
        .filter_map(|msg| match msg {
            TcpMessage::PartyMemberHpUpdate(hp) => Some((hp.hp.into(), hp.max_hp.into())),
            _ => None,
        })
        .collect();
    let (old, new) = (i64::from(old.max_health), i64::from(new.max_health));
    assert_eq!(health, [(old, old), (old, new)]);
    // The snapshot of the new level is queued for saving.
    let saved = std::iter::from_fn(|| w.jobs.try_recv().ok()).any(|job| match job {
        PersistJob::Snapshot(s) => s.level == 11,
        _ => false,
    });
    assert!(saved, "a snapshot of level 11 is queued");
}

/// Rebase review m-1 (re-review n-2): a held counter can fill the last level below the cap while the
/// gain itself is all discarded at the cap; the level change is applied with its records, and the
/// experience change is 0.
#[tokio::test]
async fn a_level_change_with_nothing_credited_is_applied() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    // Level 84 holding LEVEL_UP[84] + LEVEL_UP[85] + 10 (a row that already exceeds its level).
    let held = max_exp(84) + max_exp(85) + 10;
    w.set(84, held);
    let mark = w.mark();
    w.gain(viewer, 1);
    let player = w.player();
    assert_eq!((player.level, player.exp.0), (85, max_exp(85)));
    assert_eq!(
        w.names(mark),
        [
            "ChangePlayerLvlMultiCast",
            "ChangePlayerLvlClinet",
            "ChangeExpClinet",
            "ChangePlayerLevelMulticast"
        ]
    );
    // A zero parameter is not sent: `ChangeExpClinet(0)` decodes as absent.
    let change = &w.calls::<pawn::ChangeExpClinetParams>(mark)[0];
    assert_eq!(change.i_exp.unwrap_or(0), 0);
    let level = &w.calls::<pawn::ChangePlayerLvlClinetParams>(mark)[0];
    assert_eq!(level.level, Some(85));
}

#[tokio::test]
async fn observers_see_the_level_up() {
    let mut w = wire().await;
    let (subject, ids) = w.h.subject(VIEWER + Vec3::X * 300.0);
    w.h.update();
    let channel = w.h.channel_of(ids.pawn);
    w.h.instance.player_mut(subject).unwrap().level = 20;
    let mark = w.mark();
    w.gain(subject, max_exp(20));
    assert_eq!(
        w.names_on(channel, mark),
        ["ChangePlayerLvlMultiCast", "ChangePlayerLevelMulticast"]
    );
    let cast =
        w.h.calls_since::<pawn::ChangePlayerLevelMulticastParams>(mark, channel);
    assert_eq!(cast[0].new_value, Some(21));
    // The viewer's own pawn hears nothing of another's level.
    assert!(w.names(mark).is_empty());
}

// covers: rpc:ModularPlayerCharacter_C.PointChangeServer rpc:ModularPlayerCharacter_C.PointChangeClinet
#[tokio::test]
async fn stat_point_spend_is_validated_and_answered() {
    let mut w = wire().await;
    w.player_mut().stat_points = 1;
    let strength = w.player().stats.strength;
    w.h.tcp.drain().await;
    let mark = w.mark();
    w.pawn_rpc(&pawn::PointChangeServerParams {
        type_value: Some(0),
    });
    let answer = w.calls::<pawn::PointChangeClinetParams>(mark);
    assert_eq!(answer.len(), 1);
    assert_eq!(answer[0].new_point.unwrap_or(0), 0);
    assert_eq!(answer[0].type_value.unwrap_or(0), 0);
    assert_eq!(
        answer[0].new_type_value,
        Some(u8::try_from(strength + 1).unwrap())
    );
    let names = tcp_names(&w.h.tcp.drain().await);
    assert!(names.contains(&"0x13/0x02"), "{names:?}");
    // No free point: no answer and no stat record (official recording 2026-12-22, 17 of 17 requests
    // beyond the free points), unlike a skill point, whose refusal is answered.
    let (mark, stamina) = (w.mark(), w.player().stats.stamina);
    w.pawn_rpc(&pawn::PointChangeServerParams {
        type_value: Some(1),
    });
    assert!(w.calls::<pawn::PointChangeClinetParams>(mark).is_empty());
    let names = tcp_names(&w.h.tcp.drain().await);
    assert!(!names.contains(&"0x13/0x02"), "{names:?}");
    assert_eq!(w.player().stats.stamina, stamina);
    assert_eq!(w.player().stats.strength, strength + 1);
    assert_eq!(w.violations("malformed_packet"), 0.0);
    // A stat outside PlayerStatType: a violation, no answer.
    let mark = w.mark();
    w.player_mut().stat_points = 5;
    w.pawn_rpc(&pawn::PointChangeServerParams {
        type_value: Some(9),
    });
    assert!(w.calls::<pawn::PointChangeClinetParams>(mark).is_empty());
    assert_eq!(w.violations("malformed_packet"), 1.0);
    assert_eq!(w.player().stat_points, 5);
}

// covers: rpc:ModularPlayerCharacter_C.SkillPointChangeServer rpc:ModularPlayerCharacter_C.SkillPointChangeClinet rpc:ModularPlayerCharacter_C.AllSkillPointPreset rpc:ModularPlayerCharacter_C.Client_SkillPointPresetResult rpc:ModularPlayerCharacter_C.AllStatPointPreset rpc:ModularPlayerCharacter_C.AllPointChangeClinet
#[tokio::test]
async fn skill_points_and_presets_are_answered() {
    let mut w = wire().await;
    w.set(30, 0);
    w.player_mut().skill_points[0] = 6;
    let mark = w.mark();
    w.pawn_rpc(&pawn::SkillPointChangeServerParams {
        type_value: Some(5),
    });
    let answer = w.calls::<pawn::SkillPointChangeClinetParams>(mark);
    assert_eq!(answer.len(), 1);
    assert!(answer[0].succes);
    assert_eq!(answer[0].type_value, Some(5));
    assert_eq!(answer[0].free_skill_point, Some(5));
    assert_eq!(answer[0].new_type_value, Some(1));
    let mark = w.mark();
    w.pawn_rpc(&pawn::AllSkillPointPresetParams {
        point_page1: Some(3),
        point_page2: Some(2),
        point_page3: Some(1),
        point_page4: None,
    });
    let preset = w.calls::<pawn::ClientSkillPointPresetResultParams>(mark);
    assert_eq!(preset.len(), 1);
    assert!(preset[0].b_success);
    assert_eq!(
        (
            preset[0].useable_points,
            preset[0].cat1_points,
            preset[0].cat2_points,
            preset[0].cat3_points
        ),
        (None, Some(3), Some(2), Some(1))
    );
    w.player_mut().stat_points = 4;
    let s = w.player().stats;
    let mark = w.mark();
    w.pawn_rpc(&pawn::AllStatPointPresetParams {
        by_str: Some(s.strength + 4),
        by_sta: Some(s.stamina),
        by_dex: Some(s.dexterity),
        by_int: Some(s.intelligence),
        by_cha: Some(s.charisma),
    });
    let all = w.calls::<pawn::AllPointChangeClinetParams>(mark);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].new_total_point.unwrap_or(0), 0);
    assert_eq!(all[0].by_str, Some(u16::try_from(s.strength + 4).unwrap()));
}

/// K403 (2) (matrix-86 #54, #55) as measured (P11-042, P11-059): a single spent point is answered by its own
/// record only. The official recording of 2026-12-22 holds 97 answered stat points (`PointChangeClinet`) and
/// 91 skill point requests (20 spent, `SkillPointChangeClinet`), 41 level-ups and no `SendMyInfo` or
/// `SendSkillPoint` at all (nor do the recordings of 2026-12-12, -25 and -26). A preset still sends them
/// (the moment `guessed`): `SendMyInfo` with the five stats, the counter and the level's maximum as decimal
/// texts and the free stat points; `SendSkillPoint` with every skill point column as a byte and the class.
// covers: rpc:ModularPlayerCharacter_C.SendMyInfo rpc:ModularPlayerCharacter_C.SendSkillPoint
#[tokio::test]
async fn a_spent_point_sends_no_own_values_and_a_preset_does() {
    let mut w = wire().await;
    w.set(30, 1234);
    w.player_mut().stat_points = 1;
    w.player_mut().skill_points[0] = 6;
    // A spent stat point: its answer, no SendMyInfo.
    let (mark, strength) = (w.mark(), w.player().stats.strength);
    w.pawn_rpc(&pawn::PointChangeServerParams {
        type_value: Some(0),
    });
    assert_eq!(w.calls::<pawn::PointChangeClinetParams>(mark).len(), 1);
    assert_eq!(
        w.player().stats.strength,
        strength + 1,
        "vacuum guard: the stat point was spent"
    );
    assert!(w.calls::<pawn::SendMyInfoParams>(mark).is_empty());
    // A spent skill point: its answer, no SendSkillPoint.
    let mark = w.mark();
    w.pawn_rpc(&pawn::SkillPointChangeServerParams {
        type_value: Some(5),
    });
    assert_eq!(w.calls::<pawn::SkillPointChangeClinetParams>(mark).len(), 1);
    assert_eq!(
        (w.player().skill_points[0], w.player().skill_points[5]),
        (5, 1),
        "vacuum guard: the skill point was spent"
    );
    assert!(w.calls::<pawn::SendSkillPointParams>(mark).is_empty());
    // A stat preset: SendMyInfo with the values after it.
    w.player_mut().stat_points = 2;
    let s = w.player().stats;
    let mark = w.mark();
    w.pawn_rpc(&pawn::AllStatPointPresetParams {
        by_str: Some(s.strength + 2),
        by_sta: Some(s.stamina),
        by_dex: Some(s.dexterity),
        by_int: Some(s.intelligence),
        by_cha: Some(s.charisma),
    });
    let info = w.calls::<pawn::SendMyInfoParams>(mark);
    assert_eq!(info.len(), 1, "one after the preset");
    let stats = w.player().stats;
    assert_eq!(
        stats.strength,
        s.strength + 2,
        "vacuum guard: the preset applied"
    );
    let byte = |value: i32| Some(u8::try_from(value).unwrap());
    assert_eq!(
        (
            info[0].stat_str,
            info[0].stat_sta,
            info[0].stat_dex,
            info[0].stat_int,
            info[0].stat_cha
        ),
        (
            byte(stats.strength),
            byte(stats.stamina),
            byte(stats.dexterity),
            byte(stats.intelligence),
            byte(stats.charisma)
        )
    );
    // A zero travels as an absent parameter.
    assert_eq!(info[0].stat_point.unwrap_or(0), 0);
    assert_eq!(info[0].exp.as_ref().unwrap().to_text().unwrap(), "1234");
    assert_eq!(
        info[0].max_exp.as_ref().unwrap().to_text().unwrap(),
        max_exp(30).to_string()
    );
    // A skill preset: SendSkillPoint with every column and the class.
    let mark = w.mark();
    w.pawn_rpc(&pawn::AllSkillPointPresetParams {
        point_page1: Some(2),
        point_page2: None,
        point_page3: None,
        point_page4: None,
    });
    let skills = w.calls::<pawn::SendSkillPointParams>(mark);
    assert_eq!(skills.len(), 1);
    let columns: Vec<u8> = w
        .player()
        .skill_points
        .iter()
        .map(|v| u8::try_from(*v).unwrap())
        .collect();
    assert_eq!(skills[0].skill_point.as_deref(), Some(columns.as_slice()));
    assert_eq!(skills[0].class, Some(u8::from(w.player().class)));
    assert_eq!(
        (columns[0], columns[5]),
        (4, 2),
        "vacuum guard: the preset added the point"
    );
}

// covers: rpc:ModularPlayerCharacter_C.Server_SetDisableXPGain
#[tokio::test]
async fn disabled_xp_gain_option_comes_from_the_client() {
    let mut w = wire().await;
    let viewer = w.h.viewer;
    w.set(82, 0);
    w.pawn_rpc(&pawn::ServerSetDisableXpGainParams { n_value: true });
    assert!(w.h.instance.player(viewer).unwrap().xp_gain_disabled());
    let mark = w.mark();
    w.gain(viewer, 50);
    assert!(w.names(mark).is_empty());
    assert_eq!(w.player().exp.0, 0);
    // The official client sends `false` at its entry.
    w.pawn_rpc(&pawn::ServerSetDisableXpGainParams { n_value: false });
    w.gain(viewer, 50);
    assert_eq!(w.player().exp.0, 50);
}

/// `Server_SetDisabledSkillUsage(skillType, bValue)` (captured twice, D6A): the client's option is
/// stored on the player per kind, and taken back with `false`; nothing else changes.
// covers: rpc:ModularPlayerCharacter_C.Server_SetDisabledSkillUsage
#[tokio::test]
async fn disabled_skill_usage_option_comes_from_the_client() {
    use ro_protocol::enums::EDisabledSkillTypes;
    let mut w = wire().await;
    let viewer = w.h.viewer;
    let placed = |w: &crate::harness::Wire| {
        let p = w.h.instance.player(viewer).unwrap();
        (
            p.skill_usage_disabled(EDisabledSkillTypes::MageTeleport),
            p.skill_usage_disabled(EDisabledSkillTypes::AnyTeleport),
        )
    };
    assert_eq!(
        placed(&w),
        (false, false),
        "vacuum guard: none at the entry"
    );
    let mark = w.mark();
    w.pawn_rpc(&pawn::ServerSetDisabledSkillUsageParams {
        skill_type: Some(EDisabledSkillTypes::MageTeleport),
        b_value: true,
    });
    assert_eq!(placed(&w), (true, false));
    w.pawn_rpc(&pawn::ServerSetDisabledSkillUsageParams {
        skill_type: Some(EDisabledSkillTypes::AnyTeleport),
        b_value: true,
    });
    assert_eq!(placed(&w), (true, true));
    w.pawn_rpc(&pawn::ServerSetDisabledSkillUsageParams {
        skill_type: Some(EDisabledSkillTypes::MageTeleport),
        b_value: false,
    });
    assert_eq!(placed(&w), (false, true));
    assert!(
        w.names(mark).is_empty(),
        "the option is answered with nothing"
    );
}

// covers: rpc:SocialSystemComponent_C.Server_SocialCommand_ResetPoints rpc:ModularPlayerCharacter_C.AllSkillPointChangeClinet
#[tokio::test]
async fn the_reset_command_answers_with_the_client_code() {
    let mut w = wire().await;
    w.set(30, 0);
    w.player_mut().stats.strength = 160;
    w.player_mut().stat_points = 0;
    let mark = w.mark();
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: true,
        b_is_free: false,
    });
    let all = w.calls::<pawn::AllPointChangeClinetParams>(mark);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].succes.unwrap_or(0), 0);
    assert_eq!(all[0].new_total_point, Some(97));
    assert_eq!(
        (
            all[0].by_str,
            all[0].by_sta,
            all[0].by_dex,
            all[0].by_int,
            all[0].by_cha
        ),
        (Some(70), Some(70), Some(60), Some(50), Some(40))
    );
    // A level-60 reset costs 14,709,981 gold the player does not have: code 4.
    w.set(60, 0);
    let mark = w.mark();
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: true,
        b_is_free: true,
    });
    let all = w.calls::<pawn::AllPointChangeClinetParams>(mark);
    assert_eq!(all[0].succes, Some(4));
    // A skill reset at level 30: 42 free points.
    w.set(30, 0);
    w.player_mut().skill_points[6] = 3;
    let mark = w.mark();
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: false,
        b_is_free: false,
    });
    let skills = w.calls::<pawn::AllSkillPointChangeClinetParams>(mark);
    assert_eq!(skills.len(), 1);
    assert_eq!(
        (skills[0].succes.unwrap_or(0), skills[0].new_skill_point),
        (0, Some(42))
    );
}

/// P9-509 group G12 (`docs/phase-9/re-clientreceivelocalizedmessage-switch.md`): an experience change is followed by
/// one `ClientReceiveLocalizedMessage` on the controller, with `Switch` 4 and the message class
/// `ModularPlayerCharacter_C`, as the official server's calls; a tick without such an event sends none.
// covers: rpc:MMOPlayerController_C.ClientReceiveLocalizedMessage
#[tokio::test]
async fn an_experience_change_is_followed_by_a_localized_message() {
    use ro_net_ue::NetGuid;
    use ro_protocol::rpcs::mmo_player_controller_c as pc;
    let mut w = wire().await;
    let viewer = w.h.viewer;
    w.set(82, 4_133_225_673);
    let mark = w.mark();
    w.h.ack();
    let none =
        w.h.controller_calls_since::<pc::ClientReceiveLocalizedMessageParams>(mark);
    assert!(none.is_empty(), "vacuum guard: nothing happened");
    let mark = w.mark();
    w.gain(viewer, 4692);
    let told =
        w.h.controller_calls_since::<pc::ClientReceiveLocalizedMessageParams>(mark);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].switch, Some(4));
    assert!(told[0].related_player_state_1.is_none());
    assert!(told[0].optional_object.is_none());
    let class = told[0].message.as_ref().unwrap().net_guid;
    let name =
        w.h.instance
            .zone()
            .unwrap()
            .netguids()
            .lookup(NetGuid(class))
            .and_then(|object| object.path.as_ref())
            .and_then(|path| path.name.to_text().ok());
    assert_eq!(name.as_deref(), Some("ModularPlayerCharacter_C"));
}

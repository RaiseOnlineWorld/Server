//! What follows from a violation in a running instance (Phase 8 Task 19): the GM client's report about
//! itself, and a kick by a rule.

use super::*;
use ro_game::effect::Effect;
use ro_game::instance::PolicyDeps;
use ro_game::movement::{MountSpeed, SpeedModifiers};
use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::violation_policy::{CrowdSettings, PolicySettings, Signature, Step};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_util::Clock;
use ue_client::Item;

pub(super) fn policy(highest_step: Step, gm_claim_disconnect: bool) -> PolicyDeps {
    let settings = PolicySettings {
        highest_step,
        ..PolicySettings::default()
    };
    PolicyDeps {
        rules: Arc::new(settings.rules().unwrap()),
        crowd: CrowdSettings::INSTANCE,
        gm_claim_disconnect,
        kicks: None,
        world: None,
    }
}

/// The report `PC.E106F975E`, as the client of a GM sends it every 15 s.
fn claim(h: &mut Harness, client_is_gm: bool) {
    let channel = h.pc_channel();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[call(
            &pc::E106F975EParams { client_is_gm },
            &udp::MMO_PLAYER_CONTROLLER_C,
        )],
    );
    h.send(&[bunch]);
}

/// How many times the server told the client to close itself.
fn quits(h: &Harness) -> usize {
    let channel = h.pc_channel();
    h.client
        .delivered
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .flat_map(|d| ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
        .filter(|item| matches!(item, Item::Rpc("B9C2B9E", _)))
        .count()
}

pub(super) fn is_in(h: &Harness) -> bool {
    h.instance.player(h.viewer).is_some()
}

pub(super) fn pass(h: &mut Harness, time: Duration) {
    h.clock.advance(time);
    h.tick();
}

// covers: rpc:MMOPlayerController_C.E106F975E
#[tokio::test]
async fn a_false_gm_claim_is_a_violation_and_by_default_nothing_more() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
    h.instance.set_policy(policy(Step::Correct, false));
    claim(&mut h, false);
    assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0, "no claim");
    for _ in 0..5 {
        claim(&mut h, true);
        pass(&mut h, Duration::from_secs(15));
    }
    assert_eq!(violations(&metrics, "unauthorized_gm"), 5.0);
    assert_eq!(quits(&h), 0);
    assert!(is_in(&h));
}

#[tokio::test]
async fn the_claim_of_a_real_gm_is_no_violation() {
    for authority in [
        Authority::AuthorityGameMaster,
        Authority::AuthorityLimitedGameMaster,
    ] {
        let (mut h, metrics) = gm_harness(authority).await;
        h.instance.set_policy(policy(Step::Kick, true));
        for _ in 0..5 {
            claim(&mut h, true);
            pass(&mut h, Duration::from_secs(15));
        }
        assert_eq!(violations(&metrics, "unauthorized_gm"), 0.0);
        assert_eq!(quits(&h), 0, "{authority:?}");
        assert!(is_in(&h), "{authority:?}");
    }
}

/// With the setting on, the server does what the official one does: the client is told to close itself,
/// and the player leaves whether or not it does. The link is closed for a violation, so the client also gets
/// the engine's `NMT_SecurityViolation` with a short reason first (K403 (3)).
// covers: rpc:MMOPlayerController_C.B9C2B9E nmt:SecurityViolation
#[tokio::test]
async fn a_false_gm_claim_ends_the_session_when_that_is_switched_on() {
    use ro_protocol::nmt::NmtMessage;
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    h.instance.set_policy(policy(Step::Correct, true));
    let before = h.client.control_messages().len();
    claim(&mut h, true);
    assert_eq!(quits(&h), 1);
    let told: Vec<String> = h.client.control_messages()[before..]
        .iter()
        .filter_map(|msg| match msg {
            NmtMessage::SecurityViolation(v) => Some(v.reason.to_text().unwrap()),
            _ => None,
        })
        .collect();
    assert_eq!(told, [ro_game::zone::udp_join::SECURITY_VIOLATION_TEXT]);
    assert!(is_in(&h), "the message needs a moment to arrive");
    pass(&mut h, Duration::from_millis(999));
    assert!(is_in(&h));
    pass(&mut h, Duration::from_millis(1));
    assert!(!is_in(&h));
}

/// The third false claim within a minute fills the built-in rule. What the server may do by itself decides
/// whether the player goes.
#[tokio::test]
async fn a_rule_kicks_only_as_far_as_the_server_may_go() {
    for (highest, stays) in [(Step::Correct, true), (Step::Kick, false)] {
        let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
        h.instance.set_policy(policy(highest, false));
        for _ in 0..3 {
            assert!(is_in(&h));
            claim(&mut h, true);
            pass(&mut h, Duration::from_secs(15));
        }
        assert_eq!(
            quits(&h),
            0,
            "only the switch for the claim closes the client"
        );
        // The pass after the third claim judged it; the player goes a second later.
        pass(&mut h, Duration::from_secs(1));
        assert_eq!(is_in(&h), stays, "{highest:?}");
    }
}

/// A report of an endpoint counts for the admission it names and for no other: not for the player that is
/// in the game now, if the connection was an older one.
#[tokio::test]
async fn a_report_of_an_older_connection_counts_for_nobody() {
    use ro_game::world::AdmissionId;
    for (is_older, stays) in [(true, true), (false, false)] {
        let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
        h.instance.set_policy(policy(Step::Kick, false));
        let current = h.admission;
        let admission = if is_older {
            AdmissionId::new(current.get() + 1_000)
        } else {
            current
        };
        for _ in 0..3 {
            let report = InstanceInput::Violation {
                character: h.character,
                admission,
                violation: Violation {
                    kind: ViolationKind::RefusedCall,
                    severity: Severity::High,
                    context: ViolationContext {
                        character: Some(h.character),
                        opcode: None,
                        detail: "a request no client sends",
                    },
                },
                at: h.clock.now(),
            };
            h.input(report);
            pass(&mut h, Duration::from_secs(2));
        }
        assert_eq!(is_in(&h), stays, "older: {is_older}");
    }
}

/// P9-449: the violation of a datagram that closes the UDP session goes to the rules like every other one (since
/// P9-593 only a datagram that passed the window and then broke the protocol closes it; one that does not parse is
/// dropped and counted, without a violation). It is
/// `malformed_packet` of level `medium`, so a rule may warn at most (a datagram carries no proof of its sender,
/// `docs/phase-8/violation-policy.md`): a rule that warns at the first malformed packet warns the player over TCP
/// when the server may warn, and holds the warning back when it may only correct. The player stays in both.
#[tokio::test]
async fn a_datagram_that_closes_the_session_is_judged_by_the_rules() {
    use ro_game::violation_policy::RuleSetting;
    let mut warned_cases = 0;
    for (highest, is_warned) in [(Step::Correct, false), (Step::Warn, true)] {
        let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
        let settings = PolicySettings {
            highest_step: highest,
            rules: vec![RuleSetting {
                kind: ViolationKind::MalformedPacket.as_str().to_owned(),
                severity: Severity::Medium.as_str().to_owned(),
                count: 1,
                window_s: 60,
                action: Step::Warn,
            }],
            ..PolicySettings::default()
        };
        h.instance.set_policy(PolicyDeps {
            rules: Arc::new(settings.rules().unwrap()),
            crowd: CrowdSettings::INSTANCE,
            gm_claim_disconnect: false,
            kicks: None,
            world: None,
        });
        drain(&mut h.tcp).await;
        // P9-593: an empty datagram does not parse, so the connection drops and counts it as a bad packet; its
        // sender is not proven, so it is no violation and the link stays open.
        h.input(InstanceInput::Udp {
            character: h.character,
            link: remote::LINK,
            client_id: remote::CLIENT_ID,
            datagram: bytes::Bytes::new(),
        });
        assert_eq!(
            violations(&metrics, "malformed_packet"),
            0.0,
            "{highest:?}: a dropped bad packet is no violation"
        );
        // A bunch on a channel index out of range inside a packet that passed the window still closes the link
        // (`ConnError::BadChannelIndex`, P9-593's "still closing" case): a client fault.
        let far = ro_net_ue::WireBunch::new(ue_client::header(40_000), Bits::new()).unwrap();
        h.send(&[far]);
        assert_eq!(
            violations(&metrics, "malformed_packet"),
            1.0,
            "{highest:?}: the datagram is a violation"
        );
        // A noted violation is judged at the start of the next tick's apply phase.
        pass(&mut h, Duration::from_secs(1));
        pass(&mut h, Duration::from_secs(1));
        let lines = drain(&mut h.tcp)
            .await
            .iter()
            .filter(|message| matches!(message, TcpMessage::WriteLogFromServer(_)))
            .count();
        assert_eq!(lines, usize::from(is_warned), "{highest:?}");
        if is_warned {
            warned_cases += 1;
        }
        assert!(
            is_in(&h),
            "{highest:?}: a datagram never takes the player out"
        );
    }
    assert_eq!(warned_cases, 1, "vacuum guard");
}

fn refused_move(h: &Harness) -> Violation {
    Violation {
        kind: ViolationKind::SpeedExceeded,
        severity: Severity::Medium,
        context: ViolationContext {
            character: Some(h.character),
            opcode: None,
            detail: "move farther than the effective speed allows",
        },
    }
}

/// `count` refused moves, one a second.
fn refuse_moves(h: &mut Harness, count: usize) {
    for _ in 0..count {
        let report = InstanceInput::Violation {
            character: h.character,
            admission: h.admission,
            violation: refused_move(h),
            at: h.clock.now(),
        };
        h.input(report);
        run(h, 1);
    }
}

/// `seconds` of ordinary ticks: a gap between two would excuse refused moves by itself.
fn run(h: &mut Harness, seconds: u32) {
    for _ in 0..seconds * 10 {
        pass(h, Duration::from_millis(100));
    }
}

fn set_speed(h: &mut Harness, change: impl FnOnce(&mut SpeedModifiers)) {
    let mut modifiers = h.instance.player(h.viewer).unwrap().player.unit.speed;
    change(&mut modifiers);
    h.instance.apply(&mut vec![Effect::SetSpeedModifiers {
        unit: UnitRef::Player(h.viewer),
        modifiers,
    }]);
    h.tick();
}

/// The built-in rule: 20 refused moves in 60 s are a kick. It is handed over to be written down.
#[tokio::test]
async fn a_kick_is_handed_over_to_be_remembered() {
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let (kicks, mut written) = mpsc::channel(4);
    h.instance.set_policy(PolicyDeps {
        kicks: Some(kicks),
        ..policy(Step::Kick, false)
    });
    // The entry is excused.
    run(&mut h, 6);
    refuse_moves(&mut h, 19);
    assert!(written.try_recv().is_err());
    refuse_moves(&mut h, 1);
    let kick = written.try_recv().unwrap();
    assert_eq!(kick.character, h.character);
    assert_eq!(kick.finding.violation.kind, ViolationKind::SpeedExceeded);
    assert_eq!(kick.finding.count, 20);
    run(&mut h, 1);
    assert!(!is_in(&h));
}

/// The client learns a moment later that it became slower. Whoever dismounts is no cheater, and whoever
/// goes on for long is one.
#[tokio::test]
async fn refused_moves_after_a_dismount_do_not_count() {
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let (kicks, mut written) = mpsc::channel(4);
    h.instance.set_policy(PolicyDeps {
        kicks: Some(kicks),
        ..policy(Step::Kick, false)
    });
    run(&mut h, 6);
    set_speed(&mut h, |s| s.mount = Some(MountSpeed::Known(900.0)));
    refuse_moves(&mut h, 15);
    set_speed(&mut h, |s| s.mount = None);
    // Five seconds are excused: 15 + 4 are not yet 20.
    refuse_moves(&mut h, 5);
    refuse_moves(&mut h, 4);
    assert!(written.try_recv().is_err());
    refuse_moves(&mut h, 2);
    assert!(written.try_recv().is_ok());
}

/// World says that many players of the server share the violation: nobody is kicked for it, and what was
/// counted is gone.
#[tokio::test]
async fn a_fault_of_ours_stops_the_rules_until_it_is_over() {
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    h.instance.set_policy(policy(Step::Kick, false));
    run(&mut h, 6);
    refuse_moves(&mut h, 15);
    let cause = Signature::of(&refused_move(&h));
    h.input(InstanceInput::SharedFault {
        cause,
        is_paused: true,
    });
    refuse_moves(&mut h, 40);
    assert!(is_in(&h));
    h.input(InstanceInput::SharedFault {
        cause,
        is_paused: false,
    });
    refuse_moves(&mut h, 19);
    assert!(is_in(&h), "it began again from nothing");
    refuse_moves(&mut h, 1);
    run(&mut h, 1);
    assert!(!is_in(&h));
}

/// G-P8-33: whoever logs in over TCP and never opens a UDP link leaves after three minutes; one with a link
/// stays.
#[tokio::test]
async fn a_player_who_never_opened_a_udp_link_leaves() {
    let (mut h, _) = gm_harness(Authority::AuthorityPlayer).await;
    let deaf = h.zone_login("Sagir", VIEWER + Vec3::X * 500.0).await;
    h.instance.set_policy(policy(Step::Correct, false));
    h.tick();
    pass(&mut h, Duration::from_secs(179));
    assert!(h.instance.player_id(deaf.character).is_some());
    pass(&mut h, Duration::from_secs(1));
    assert!(h.instance.player_id(deaf.character).is_none());
    assert!(is_in(&h));
}

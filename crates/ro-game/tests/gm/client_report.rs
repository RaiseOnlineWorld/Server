//! What a client says about its own machine (Phase 8 Task 20): counted and logged by its length, never acted
//! on, whatever the server may do by itself.

use super::claim::{is_in, pass, policy};
use super::*;
use ro_game::hardware_id::{HardwareDesk, HardwareKey};
use ro_game::play_event::{PlayEvent, PlayEventKind};
use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::violation_policy::Step;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::tcp::ClientCleanStatusReport;
use ro_util::Clock as _;

const FOUND: &str = "Found-secret-tool.exe->";

fn report(text: &str) -> TcpMessage {
    TcpMessage::ClientCleanStatusReport(ClientCleanStatusReport {
        protected_wrapper_value: 0,
        captured_state_byte: 1,
        builder_const_zero_a: 0,
        builder_const_one_b: 1,
        builder_const_zero_b: 0,
        secondary_text: "".into(),
        clean_status_text: text.into(),
        builder_const_one_a: 1,
        builder_zero_byte40: 0,
        builder_zero_byte41: 0,
        tertiary_text: "".into(),
        builder_zero_byte42: 0,
        builder_zero_byte43: 0,
        builder_zero_byte44: 0,
        builder_const_word48: 0,
        builder_const_word4c: 0,
        builder_const_word50: 0,
    })
}

fn message(h: &mut Harness, bytes: Vec<u8>) {
    let channel = h.pc_channel();
    let bunch = h.client.actor_calls(
        channel,
        true,
        &[call(
            &pc::AntiCheatMessageToServerParams {
                message: Some(bytes),
            },
            &udp::MMO_PLAYER_CONTROLLER_C,
        )],
    );
    h.send(&[bunch]);
}

// covers: tcp:0x82:client_clean_status_report rpc:MMOPlayerController_C.AntiCheatMessageToServer
#[tokio::test]
async fn another_verdict_is_counted_and_kicks_nobody() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
    h.instance.set_policy(policy(Step::Kick, true));
    let counted = |metrics: &PrometheusHandle| violations(metrics, "client_report");
    h.send_tcp(report("CLEAN"));
    assert_eq!(counted(&metrics), 0.0);
    for _ in 0..50 {
        h.send_tcp(report(FOUND));
    }
    assert_eq!(counted(&metrics), 50.0);
    message(&mut h, vec![1, 2, 3]);
    assert_eq!(counted(&metrics), 51.0);
    // A clean one clears nothing.
    h.send_tcp(report("CLEAN"));
    assert_eq!(counted(&metrics), 51.0);
    pass(&mut h, Duration::from_secs(5));
    pass(&mut h, Duration::from_secs(5));
    assert!(is_in(&h));
    assert_eq!(violations(&metrics, "malformed_packet"), 0.0);
}

#[tokio::test]
async fn a_verdict_is_logged_by_length_and_hash_only() {
    let (mut h, _metrics) = gm_harness(Authority::AuthorityPlayer).await;
    let log = Captured::default();
    {
        let _guard = log.install();
        h.send_tcp(report(FOUND));
        h.send_tcp(report(FOUND));
    }
    let text = log.text();
    assert!(!text.contains("secret-tool"), "{text}");
    let line = "report of a client about itself";
    assert_eq!(text.matches(line).count(), 1, "one line a minute: {text}");
    assert!(text.contains(&format!("len={}", FOUND.len())), "{text}");
}

/// The machine leaves the instance as a keyed hash, once for each stay, and never reaches a log.
// covers: rpc:MMOPlayerController_C.Server_SetMyMacAddressAndHardwareID
#[tokio::test]
async fn the_raw_hardware_id_is_never_stored_or_logged() {
    const MAC: &str = "0123456789ABCDEF0123456789ABCDEF";
    const ID: &str = "DEADBEEF-1234-5678-9ABC-DEF012345678";
    let (mut h, _metrics) = gm_harness(Authority::AuthorityPlayer).await;
    let (tx, mut noted) = mpsc::channel(8);
    let key = HardwareKey::new(&"test-key".repeat(4)).unwrap();
    h.instance.set_hardware(HardwareDesk { key, tx });
    let tell = |h: &mut Harness, id: &str| {
        let channel = h.pc_channel();
        let claim = pc::ServerSetMyMacAddressAndHardwareIdParams {
            mac_addr_str: Some(FString::new(MAC)),
            hardware_id_str: Some(FString::new(id)),
        };
        let fields = [call(&claim, &udp::MMO_PLAYER_CONTROLLER_C)];
        let bunch = h.client.actor_calls(channel, true, &fields);
        h.send(&[bunch]);
    };
    let log = Captured::default();
    {
        let _guard = log.install();
        tell(&mut h, ID);
        tell(&mut h, "11111111-2222-3333-4444-555555555555");
    }
    let seen = noted.try_recv().unwrap();
    let account = h.instance.player(h.viewer).unwrap().player.account;
    assert_eq!(seen.account, account);
    assert!(seen.mac_hash.is_some_and(|mac| mac != seen.hardware_hash));
    assert!(noted.try_recv().is_err(), "one for each stay");
    let text = log.text();
    assert!(text.contains("client hardware report"), "vacuum guard");
    assert!(!text.contains(MAC) && !text.contains(ID), "{text}");
}

/// A report is one row in the history of the reported account, once in ten minutes; the reporter hears
/// nothing back, and nobody reports in the name of somebody else. (The reported player's client gets the
/// report as `ClientReceiveMacroReporting`, which keys its list with the number and never shows it, P9-450.)
// covers: rpc:MMOPlayerController_C.ServerReportingPlayer
#[tokio::test]
async fn a_reported_player_never_learns_who_reported() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
    let (tx, mut log) = mpsc::channel(8);
    h.instance.set_play_log(tx);
    let (other, ids) = h.subject(h.viewer_at());
    h.instance.player_mut(other).unwrap().account = ro_util::AccountId(77);
    h.update();
    let me = h.instance.player(h.viewer).unwrap().player.account;
    let (account, character) = {
        let reported = &h.instance.player(other).unwrap().player;
        (reported.account, reported.character)
    };
    assert_ne!(me, account, "vacuum guard");
    let report = |h: &mut Harness, pawn: u64, reporter: i64| {
        let channel = h.pc_channel();
        let params = pc::ServerReportingPlayerParams {
            target_player_character: Some(ObjectRef::new(pawn)),
            reporter_id: Some(i32::try_from(reporter).unwrap()),
        };
        let fields = [call(&params, &udp::MMO_PLAYER_CONTROLLER_C)];
        let bunch = h.client.actor_calls(channel, true, &fields);
        h.send(&[bunch]);
    };
    // Somebody else's number, the own pawn, no pawn: refused.
    report(&mut h, ids.pawn.0, 999_999);
    let own_pawn = h.session().actor_ids().unwrap().pawn.0;
    report(&mut h, own_pawn, me.0);
    report(&mut h, 0, me.0);
    assert!(log.try_recv().is_err());
    assert_eq!(violations(&metrics, "unexpected_message"), 3.0);
    let mark = h.client.delivered.len();
    report(&mut h, ids.pawn.0, me.0);
    report(&mut h, ids.pawn.0, me.0);
    let expected = PlayEvent {
        account,
        character,
        what: PlayEventKind::Reported { by: me },
    };
    assert_eq!(log.try_recv().unwrap(), expected);
    assert!(log.try_recv().is_err(), "once in ten minutes");
    assert_eq!(violations(&metrics, "unexpected_message"), 3.0);
    let answered = h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == h.pc_channel())
        .count();
    assert_eq!(answered, 0, "no record names the reporter");
}

/// `ServerReportingPlayer` of the viewer about the player whose pawn is `pawn`, in the name `reporter`.
fn report_player(h: &mut Harness, pawn: u64, reporter: i64) {
    let channel = h.pc_channel();
    let params = pc::ServerReportingPlayerParams {
        target_player_character: Some(ObjectRef::new(pawn)),
        reporter_id: Some(i32::try_from(reporter).unwrap()),
    };
    let fields = [call(&params, &udp::MMO_PLAYER_CONTROLLER_C)];
    let bunch = h.client.actor_calls(channel, true, &fields);
    h.send(&[bunch]);
}

/// Which of its two numbers the client names as `ReporterId` is not proven (G-P8-62), so the server takes both
/// of the caller's own; the account's and the character's number of somebody else are refused alike.
// covers: rpc:MMOPlayerController_C.ServerReportingPlayer
#[tokio::test]
async fn a_report_under_another_name_is_refused() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
    let (tx, mut log) = mpsc::channel(8);
    h.instance.set_play_log(tx);
    h.instance.player_mut(h.viewer).unwrap().account = ro_util::AccountId(55);
    let (other, ids) = h.subject(h.viewer_at());
    h.instance.player_mut(other).unwrap().account = ro_util::AccountId(77);
    h.update();
    let numbers = |h: &Harness, who| {
        let player = &h.instance.player(who).unwrap().player;
        (player.account, player.character)
    };
    let (my_account, my_character) = numbers(&h, h.viewer);
    let (their_account, their_character) = numbers(&h, other);
    assert_ne!(
        my_account.0, my_character.0,
        "vacuum guard: two own numbers"
    );
    report_player(&mut h, ids.pawn.0, their_account.0);
    report_player(&mut h, ids.pawn.0, their_character.0);
    assert!(log.try_recv().is_err(), "neither of the other's numbers");
    assert_eq!(violations(&metrics, "unexpected_message"), 2.0);
    // The own character's number is taken, as the own account's is (`a_reported_player_never_learns_who_reported`).
    report_player(&mut h, ids.pawn.0, my_character.0);
    let noted = log.try_recv().unwrap();
    assert_eq!(noted.account, their_account);
    assert_eq!(noted.what, PlayEventKind::Reported { by: my_account });
    assert_eq!(violations(&metrics, "unexpected_message"), 2.0);
}

/// A report `CLEAN` is the client's claim: the server's own findings stay counted. Two high findings and any
/// number of clean reports leave the player in; the third finding fills the rule as if no report had come.
// covers: tcp:0x82:client_clean_status_report
#[tokio::test]
async fn a_clean_report_clears_no_server_finding() {
    let (mut h, metrics) = gm_harness(Authority::AuthorityPlayer).await;
    h.instance.set_policy(policy(Step::Kick, false));
    let finding = |h: &mut Harness| {
        let violation = Violation {
            kind: ViolationKind::RefusedCall,
            severity: Severity::High,
            context: ViolationContext {
                character: Some(h.character),
                opcode: None,
                detail: "a request no client sends",
            },
        };
        let input = InstanceInput::Violation {
            character: h.character,
            admission: h.admission,
            violation,
            at: h.clock.now(),
        };
        h.input(input);
        pass(h, Duration::from_secs(2));
    };
    finding(&mut h);
    finding(&mut h);
    for _ in 0..5 {
        h.send_tcp(report("CLEAN"));
    }
    pass(&mut h, Duration::from_secs(2));
    assert!(is_in(&h), "vacuum guard: two findings are below the rule");
    assert_eq!(
        violations(&metrics, "client_report"),
        0.0,
        "a clean report is none"
    );
    finding(&mut h);
    pass(&mut h, Duration::from_secs(1));
    assert!(!is_in(&h), "the clean reports cleared none of the findings");
}

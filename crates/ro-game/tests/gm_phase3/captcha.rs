//! A captcha started by a GM (Phase 8 Task 20): what the client is told, which answer counts, what follows
//! when none comes.

use super::*;
use ro_game::captcha::{DEADLINE, deadline};
use ro_game::play_event::{PlayEvent, PlayEventKind};
use ro_protocol::enums::ECaptchaType as Kind;

async fn start(g: &mut Gm, kind: Kind) -> Result<GmOutcome, GmError> {
    let character = g.h.character;
    g.execute(GmCommand::Captcha { character, kind }).await
}

fn answer(g: &mut Gm, kind: Kind) {
    let channel = g.h.pc_channel();
    let fields = [call(
        &pc::ServerResponseCptParams {
            captcha_type: Some(kind),
        },
        &udp::MMO_PLAYER_CONTROLLER_C,
    )];
    let bunch = g.h.client.actor_calls(channel, true, &fields);
    g.h.send(&[bunch]);
}

/// Time passes while the client acknowledges.
fn pass(g: &mut Gm, seconds: u64) {
    for _ in 0..seconds {
        g.h.clock.advance(Duration::from_secs(1));
        g.h.update();
    }
}

fn events(log: &mut mpsc::Receiver<PlayEvent>) -> Vec<PlayEventKind> {
    std::iter::from_fn(|| log.try_recv().ok())
        .map(|event| event.what)
        .collect()
}

fn told<R: Rpc>(g: &Gm, mark: usize) -> usize {
    // The windows are calls on the controller, so its class reads them.
    g.h.controller_calls_since::<R>(mark).len()
}

async fn with_log() -> (Gm, mpsc::Receiver<PlayEvent>) {
    let mut g = gm(Authority::AuthorityPlayer).await;
    let (tx, log) = mpsc::channel(8);
    g.h.instance.set_play_log(tx);
    (g, log)
}

/// Each kind opens its own window; the right answer closes the captcha, clears nothing else and is noted.
// covers: rpc:MMOPlayerController_C.Client_ForceCaptchaReason
// covers: rpc:MMOPlayerController_C.ClientForceUpgradeCaptcha
// covers: rpc:MMOPlayerController_C.OnClientRandomMacroCaptcha
// covers: rpc:MMOPlayerController_C.Server_ResponseCpt
#[tokio::test]
async fn a_solved_captcha_clears_no_violation() {
    let (mut g, mut log) = with_log().await;
    for kind in [
        Kind::MacroReporting,
        Kind::UpgradeCount,
        Kind::KeyPressDetection,
    ] {
        let mark = g.mark();
        start(&mut g, kind).await.unwrap();
        let windows = (
            told::<pc::ClientForceCaptchaReasonParams>(&g, mark),
            told::<pc::ClientForceUpgradeCaptchaParams>(&g, mark),
            told::<pc::OnClientRandomMacroCaptchaParams>(&g, mark),
        );
        let expected = match kind {
            Kind::UpgradeCount => (0, 1, 0),
            Kind::KeyPressDetection => (0, 0, 1),
            _ => (1, 0, 0),
        };
        assert_eq!(windows, expected, "{kind:?}");
        let again = start(&mut g, kind).await;
        assert!(
            matches!(again, Err(GmError::Refused(GmRefusal::CaptchaOpen))),
            "{again:?}"
        );
        // Too fast, then another kind: neither counts.
        answer(&mut g, kind);
        pass(&mut g, 3);
        answer(&mut g, Kind::FarmerSellingItem);
        assert_eq!(events(&mut log), []);
        let counted = g.violations("client_report");
        answer(&mut g, kind);
        assert_eq!(
            events(&mut log),
            [PlayEventKind::CaptchaPassed(u8::from(kind))]
        );
        assert_eq!(g.violations("client_report"), counted, "{kind:?}");
    }
    assert_eq!(g.violations("client_report"), 6.0);
    // Nothing is open now: one more answer changes nothing.
    answer(&mut g, Kind::MacroReporting);
    assert_eq!(events(&mut log), []);
    assert_eq!(g.violations("client_report"), 7.0);
}

/// K363 (P9-450): an unsolved captcha is a detected macro, as the official client's lines say ("Macro has been
/// detected. Item upgrade disabled." and the Z shortcut blocked): the player stays, the client is told
/// `ClientZblock` once, and its upgrades are refused for the rest of the stay. The macro-report captcha ends
/// after its official 40 s (closed beta 1.6).
// covers: rpc:ModularPlayerCharacter_C.ClientZblock
#[tokio::test]
async fn an_unsolved_captcha_blocks_the_z_key_and_the_upgrades() {
    let (mut g, mut log) = with_log().await;
    start(&mut g, Kind::MacroReporting).await.unwrap();
    assert_eq!(deadline(Kind::MacroReporting), Duration::from_secs(40));
    pass(&mut g, deadline(Kind::MacroReporting).as_secs() - 1);
    assert_eq!(events(&mut log), []);
    let mark = g.mark();
    g.h.clock.advance(Duration::from_secs(1));
    g.h.tick();
    g.h.update();
    assert_eq!(events(&mut log), [PlayEventKind::CaptchaFailed(2)]);
    assert!(
        g.h.instance.player(g.h.viewer).is_some(),
        "the player stays"
    );
    let channel = g.h.pawn_channel();
    let blocked = g.h.calls_since::<pawn::ClientZblockParams>(mark, channel);
    assert_eq!(blocked.len(), 1);
    assert!(g.h.instance.macro_detected(g.h.viewer));
    // A second captcha that is not solved tells the client no second time.
    start(&mut g, Kind::KeyPressDetection).await.unwrap();
    pass(&mut g, DEADLINE.as_secs() + 1);
    assert_eq!(
        g.h.calls_since::<pawn::ClientZblockParams>(mark, channel)
            .len(),
        1
    );
}

/// P9-452 (K368): `/spy <name>` arms the macro watch on the named player's pawn, `ClientSpyMod(GMID)` with the
/// GM's id, and the second one ends it, `ClientSpyMod(0)` (the client's handler toggles; 0 is the default, so the
/// parameter is not sent). While it runs, an unsolved captcha of the watched player is told to the GM.
// covers: rpc:ModularPlayerCharacter_C.ClientSpyMod
#[tokio::test]
async fn a_spy_watch_toggles_with_the_gms_id() {
    let (mut g, _log) = with_log().await;
    let watched = g.h.character;
    let gm = CharacterId(4_242);
    let mark = g.mark();
    let spy = GmCommand::Spy {
        character: watched,
        gm,
    };
    g.execute(spy.clone()).await.unwrap();
    g.h.update();
    let channel = g.h.pawn_channel();
    let told: Vec<i32> =
        g.h.calls_since::<pawn::ClientSpyModParams>(mark, channel)
            .iter()
            .map(|call| call.gmid.unwrap_or(0))
            .collect();
    assert_eq!(told, [4_242]);
    assert!(g.h.instance.spied_by(g.h.viewer).is_some_and(|by| by == gm));
    g.execute(spy).await.unwrap();
    g.h.update();
    let told: Vec<i32> =
        g.h.calls_since::<pawn::ClientSpyModParams>(mark, channel)
            .iter()
            .map(|call| call.gmid.unwrap_or(0))
            .collect();
    assert_eq!(told, [4_242, 0]);
    assert!(g.h.instance.spied_by(g.h.viewer).is_none());
}

/// G-P8-60: a captcha open when the player leaves (a logout, a channel or zone change) is not judged: it is not
/// noted as failed and goes with the player to its next entry (World keeps it, `world/session.rs`). A player who
/// stays past the deadline fails it, which is the vacuum guard.
#[tokio::test]
async fn a_captcha_open_at_the_leave_is_carried_not_failed() {
    use ro_game::instance::{InstanceInput, LeaveReason};
    let mut failed = 0;
    for leaves in [false, true] {
        let (mut g, mut log) = with_log().await;
        start(&mut g, Kind::MacroReporting).await.unwrap();
        if leaves {
            let (character, admission) = (g.h.character, g.h.admission);
            g.h.input(InstanceInput::PlayerLeave {
                character,
                admission,
                reason: LeaveReason::Logout,
            });
            assert_eq!(g.h.instance.player_id(character), None, "left");
        }
        g.h.clock.advance(DEADLINE + Duration::from_secs(1));
        g.h.tick();
        g.h.tick();
        let noted = events(&mut log);
        if leaves {
            assert_eq!(noted, [], "a captcha carried away is not failed");
        } else {
            assert_eq!(noted, [PlayEventKind::CaptchaFailed(2)]);
            failed += 1;
        }
    }
    assert_eq!(failed, 1, "vacuum guard");
}

/// K403 (1): the server's own check of the keys after a stretch of play opens the window of kind 5 through the
/// pawn's `ClientRandomMacroCaptcha()`; a GM's captcha of the same kind keeps the controller's
/// `OnClientRandomMacroCaptcha` (`a_solved_captcha_clears_no_violation`). The answer of kind 5 solves it.
// covers: rpc:ModularPlayerCharacter_C.ClientRandomMacroCaptcha
#[tokio::test]
async fn the_servers_check_of_the_keys_goes_through_the_pawn() {
    let (mut g, mut log) = with_log().await;
    g.h.instance
        .set_random_captcha_every(Some(Duration::from_secs(5)));
    let mark = g.mark();
    // The first tick starts the stretch; nothing is asked before it is over.
    pass(&mut g, 4);
    let channel = g.h.pawn_channel();
    assert!(
        g.h.calls_since::<pawn::ClientRandomMacroCaptchaParams>(mark, channel)
            .is_empty(),
        "vacuum guard: not before the stretch is over"
    );
    pass(&mut g, 2);
    assert_eq!(
        g.h.calls_since::<pawn::ClientRandomMacroCaptchaParams>(mark, channel)
            .len(),
        1
    );
    assert_eq!(told::<pc::OnClientRandomMacroCaptchaParams>(&g, mark), 0);
    // Not sooner than somebody can type.
    pass(&mut g, 3);
    answer(&mut g, Kind::KeyPressDetection);
    assert_eq!(
        events(&mut log),
        [PlayEventKind::CaptchaPassed(u8::from(
            Kind::KeyPressDetection
        ))]
    );
}

/// P9-450 (patch notes 1.3.0, "Captcha will not come if you are in fishing, crafting or merchant mode."): the
/// server's own check of the keys (told through the pawn, K403 (1)) waits while the player fishes or a craft of its runs, and comes once it is
/// free again.
#[tokio::test]
async fn the_servers_captcha_waits_while_the_player_fishes_or_crafts() {
    use ro_protocol::enums::PlayerResHpType;
    let (mut g, _log) = with_log().await;
    let viewer = g.h.viewer;
    g.h.instance
        .set_random_captcha_every(Some(Duration::from_secs(2)));
    let fishing = |g: &mut Gm, on: bool| {
        g.h.instance.player_mut(viewer).unwrap().activity.posture = if on {
            PlayerResHpType::PlayerUserIsFish
        } else {
            PlayerResHpType::PlayerUserStanding
        };
    };
    let crafting = |g: &mut Gm, on: bool| {
        let started_at = on.then_some(1);
        g.h.instance
            .player_mut(viewer)
            .unwrap()
            .professions
            .set_started_at(started_at);
    };
    let mark = g.mark();
    fishing(&mut g, true);
    pass(&mut g, 7);
    assert_eq!(pawn_checks(&g, mark), 0, "fishing");
    fishing(&mut g, false);
    crafting(&mut g, true);
    pass(&mut g, 7);
    assert_eq!(pawn_checks(&g, mark), 0, "crafting");
    crafting(&mut g, false);
    pass(&mut g, 7);
    assert_eq!(
        pawn_checks(&g, mark),
        1,
        "vacuum guard: a free player is asked"
    );
}

/// K401 (3): with the development switch on, the server asks no check of the keys and no macro-report captcha
/// of its own; a GM's captcha still comes. Off again, the check of the keys comes.
#[tokio::test]
async fn the_development_switch_turns_the_servers_macro_captchas_off() {
    let (mut g, _log) = with_log().await;
    g.h.instance
        .set_random_captcha_every(Some(Duration::from_secs(2)));
    g.h.instance.set_macro_captchas_off(true);
    let mark = g.mark();
    pass(&mut g, 7);
    assert_eq!(pawn_checks(&g, mark), 0);
    start(&mut g, Kind::MacroReporting).await.unwrap();
    assert_eq!(
        told::<pc::ClientForceCaptchaReasonParams>(&g, mark),
        1,
        "a GM's captcha comes"
    );
    answer(&mut g, Kind::MacroReporting);
    pass(&mut g, 3);
    answer(&mut g, Kind::MacroReporting);
    g.h.instance.set_macro_captchas_off(false);
    pass(&mut g, 7);
    assert_eq!(pawn_checks(&g, mark), 1, "vacuum guard: on again, it comes");
}

/// The server's own checks of the keys told through the pawn's `ClientRandomMacroCaptcha()` since `mark` (K403 (1)).
fn pawn_checks(g: &Gm, mark: usize) -> usize {
    g.h.calls_since::<pawn::ClientRandomMacroCaptchaParams>(mark, g.h.pawn_channel())
        .len()
}

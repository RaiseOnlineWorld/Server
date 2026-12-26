//! A captcha started by a GM (Phase 8 Task 20): what the client is told, which answer counts, what follows
//! when none comes.

use super::*;
use ro_game::captcha::DEADLINE;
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

#[tokio::test]
async fn an_unsolved_captcha_ends_the_session_with_a_save() {
    let (mut g, mut log) = with_log().await;
    start(&mut g, Kind::MacroReporting).await.unwrap();
    pass(&mut g, DEADLINE.as_secs() - 1);
    assert!(g.h.instance.player(g.h.viewer).is_some(), "still time");
    assert_eq!(events(&mut log), []);
    g.h.clock.advance(Duration::from_secs(1));
    g.h.tick();
    assert_eq!(events(&mut log), [PlayEventKind::CaptchaFailed(2)]);
    // The ordinary leave, whose final save is proven in `ro-game::save`.
    assert!(g.h.instance.player(g.h.viewer).is_none());
}

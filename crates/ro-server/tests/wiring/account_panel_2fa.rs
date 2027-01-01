//! The account's two-factor authentication through the panel's bridge on a database (K412 (2)): set up and
//! switched on, the game's desk reads it at once and takes only the current code; switching it off asks the
//! code of the same desk, whose wrong ones count with the game's (K198 (1)).

use std::sync::Arc;
use std::time::Duration;

use ro_db::totp::{self, TotpKey, TotpSecret};
use ro_db::{AccountRow, GmTwoFactorOff, PasswordHasher, PgAccountPanel, TwoFactor};
use ro_game::item::service::{
    SealCheck, SealDesk, SealPassword, SealPurpose, SealVerdict, TotpSource,
    spawn_seal_desk_with_totp,
};
use ro_login::gm_two_factor::{GmTwoFactorDesk as _, GmTwoFactorFailure};
use ro_login::panel::{PanelFailure, PanelGateway as _};
use ro_login::two_factor::{CodeVerdict, LoginTwoFactor as _};
use ro_server::account_panel::{GmTwoFactorBridge, LoginTwoFactorBridge, PanelBridge};
use ro_util::{Clock, ManualClock};
use tokio::sync::{mpsc, oneshot};

use super::*;

/// RFC 6238 appendix B: at T = 1111111111 the secret "12345678901234567890" gives ...050471.
const NOW_MS: i64 = 1_111_111_111_000;
const CODE: &str = "050471";

fn key() -> TotpKey {
    TotpKey::new(&"k".repeat(32)).unwrap()
}

fn rfc_secret() -> TotpSecret {
    TotpSecret::from_bytes(*b"12345678901234567890")
}

struct TwoFactorPanel {
    server: Server,
    bridge: PanelBridge,
    desk: SealDesk,
    clock: Arc<ManualClock>,
}

async fn two_factor_panel(db: &TestDb) -> TwoFactorPanel {
    let server = start(db).await;
    let clock = Arc::new(ManualClock::new(NOW_MS));
    let totp = TotpSource {
        lookup: Arc::new(PgAccountPanel::new(db.pool().clone())),
        key: Some(key()),
    };
    let (desk, changes) = spawn_seal_desk_with_totp(
        PasswordHasher::for_tests(2),
        Arc::clone(&clock) as Arc<dyn Clock>,
        totp,
    );
    let (reset_asked, _asked) = mpsc::channel(4);
    let bridge = PanelBridge::new(
        db.pool(),
        server.running.world().clone(),
        (desk.clone(), changes),
        reset_asked,
        Arc::clone(&clock) as Arc<dyn Clock>,
    );
    TwoFactorPanel {
        server,
        bridge,
        desk,
        clock,
    }
}

impl TwoFactorPanel {
    /// A lock asked for in the game with `typed` by a player without a seal password.
    async fn lock_in_game(&self, account: &AccountRow, typed: &str) -> SealVerdict {
        let (reply, answer) = oneshot::channel();
        let check = SealCheck {
            account: account.id,
            password: SealPassword::from_text(typed).unwrap(),
            stored: None,
            purpose: SealPurpose::Lock,
            reply,
        };
        self.desk.try_send(check).unwrap();
        answer.await.unwrap()
    }

    /// The account's 2FA, set up and switched on with the RFC secret.
    async fn switch_on(&self, account: &AccountRow) {
        let sealed = totp::seal(&key(), &rfc_secret(), [4; totp::NONCE_BYTES]);
        self.bridge
            .start_two_factor(account.id, sealed.clone())
            .await
            .unwrap();
        assert_eq!(
            self.bridge.two_factor(account.id).await.unwrap(),
            TwoFactor::Pending(sealed.clone())
        );
        self.bridge
            .enable_two_factor(account.id, sealed)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn switched_on_in_the_panel_the_game_takes_only_the_current_code() {
    let db = TestDb::pooled().await;
    let p = two_factor_panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    assert!(
        matches!(p.lock_in_game(&ali, "4711").await, SealVerdict::New(_)),
        "without 2FA the first lock makes a seal password"
    );
    p.switch_on(&ali).await;
    assert_eq!(
        p.lock_in_game(&ali, "4711").await,
        SealVerdict::WrongCode(Duration::ZERO),
        "at once, without a word to the desk"
    );
    assert_eq!(p.lock_in_game(&ali, CODE).await, SealVerdict::CodeCorrect);
    p.server.running.shutdown(StopCause::Requested).await;
}

#[tokio::test]
async fn switching_off_asks_the_desk_for_the_current_code() {
    let db = TestDb::pooled().await;
    let p = two_factor_panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    assert_eq!(
        p.bridge.disable_two_factor(ali.id, CODE.to_owned()).await,
        Err(PanelFailure::TwoFactorChanged),
        "nothing to switch off"
    );
    p.switch_on(&ali).await;
    assert_eq!(
        p.bridge
            .disable_two_factor(ali.id, "123456".to_owned())
            .await,
        Err(PanelFailure::WrongTwoFactorCode(Duration::ZERO))
    );
    assert!(p.bridge.two_factor(ali.id).await.unwrap().is_enabled());
    // The next step's code (the RFC one was not taken yet, but any current one will do).
    p.clock.advance(Duration::from_secs(30));
    let next = format!(
        "{:06}",
        totp::code_at(&rfc_secret(), NOW_MS / 1000 + totp::STEP_SECONDS)
    );
    assert_eq!(p.bridge.disable_two_factor(ali.id, next).await, Ok(()));
    assert_eq!(p.bridge.two_factor(ali.id).await.unwrap(), TwoFactor::Off);
    p.server.running.shutdown(StopCause::Requested).await;
}

/// K414 (3): a full GM switches the 2FA of a player who lost the phone off with a reason; the player's
/// connection closes, its history names the GM and the reason, and the game's desk asks the seal password again.
#[tokio::test]
async fn a_full_gm_switches_a_players_2fa_off_and_the_player_is_disconnected() {
    let db = TestDb::pooled().await;
    let p = two_factor_panel(&db).await;
    let (ali, _, key, mut client) = join(&p.server, &db, "Ali").await;
    p.switch_on(&ali).await;
    let (gm, _) = account_with_character(&db, "GameMaster").await;
    let gm_desk = GmTwoFactorBridge::new(db.pool(), p.server.running.world().clone());
    let off = |name: &str| GmTwoFactorOff {
        login_name: name.to_owned(),
        gm: gm.id,
        reason: "lost phone, ticket 12".to_owned(),
        at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
    };
    assert_eq!(
        gm_desk.switch_off(off("ali")).await,
        Err(GmTwoFactorFailure::NotFullGm),
        "a player is no GM"
    );
    sqlx::query("UPDATE game.account SET authority = 0 WHERE account_id = $1")
        .bind(gm.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(
        gm_desk.switch_off(off("nobody")).await,
        Err(GmTwoFactorFailure::NoSuchAccount)
    );
    assert_eq!(gm_desk.switch_off(off("ali")).await, Ok(ali.id));
    while client.recv().await.is_some() {}
    assert!(
        p.server
            .running
            .world()
            .session_account(&key)
            .await
            .is_err(),
        "the player's session ended"
    );
    assert_eq!(p.bridge.two_factor(ali.id).await.unwrap(), TwoFactor::Off);
    let (actor, detail): (Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT actor_account_id, detail FROM game.account_event
         WHERE account_id = $1 ORDER BY account_event_id DESC LIMIT 1",
    )
    .bind(ali.id.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        (actor, detail.as_deref()),
        (Some(gm.id.0), Some("lost phone, ticket 12"))
    );
    assert_eq!(
        gm_desk.switch_off(off("ali")).await,
        Err(GmTwoFactorFailure::NotEnabled),
        "nothing left to switch off"
    );
    assert!(
        matches!(p.lock_in_game(&ali, "4711").await, SealVerdict::New(_)),
        "the seal password is asked again"
    );
    p.server.running.shutdown(StopCause::Requested).await;
}

/// K414 (4): the login's bridge reads the 2FA state of the database and asks the game's desk for the code: each
/// code once.
#[tokio::test]
async fn the_login_asks_the_desk_for_the_code_of_an_account_with_2fa_on() {
    let db = TestDb::pooled().await;
    let p = two_factor_panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    let login = LoginTwoFactorBridge::new(db.pool(), p.desk.clone());
    assert_eq!(login.is_on(ali.id).await, Some(false));
    assert_eq!(
        login.check(ali.id, CODE.to_owned()).await,
        CodeVerdict::NotOn,
        "no 2FA, nothing to check"
    );
    p.switch_on(&ali).await;
    assert_eq!(login.is_on(ali.id).await, Some(true));
    assert_eq!(
        login.check(ali.id, "123456".to_owned()).await,
        CodeVerdict::Wrong(Duration::ZERO)
    );
    assert_eq!(
        login.check(ali.id, CODE.to_owned()).await,
        CodeVerdict::Correct
    );
    assert!(
        matches!(
            login.check(ali.id, CODE.to_owned()).await,
            CodeVerdict::Wrong(_)
        ),
        "a code is taken once"
    );
    p.server.running.shutdown(StopCause::Requested).await;
}

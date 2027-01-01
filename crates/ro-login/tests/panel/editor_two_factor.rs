//! A full GM switches a player's 2FA off in the content editor (K414 (3), a lost phone): only a full GM at that
//! moment, with the player's account name and a reason; a form needs its origin and its token. The write and the
//! GM's rank in its transaction are `ro-db`'s (`bank_repo::two_factor::a_full_gm_switches_a_players_2fa_off_with_a_reason`),
//! the end of the player's sessions `ro-server`'s (`wiring::account_panel_2fa`).

use super::*;

use std::sync::Mutex;

use ro_db::GmTwoFactorOff;
use ro_login::gm_two_factor::{GmTwoFactorDesk, GmTwoFactorFailure, GmTwoFactorFuture};

const PAGE: &str = "/editor/2fa";
const OFF: &str = "/editor/2fa/off";
/// The player's account in the fake.
const KAAN: AccountId = AccountId(41);

/// The fake: Kaan has 2FA on, Ayse has it off, every other name is unknown; what was asked is kept.
#[derive(Default)]
struct FakeTwoFactor {
    asked: Mutex<Vec<GmTwoFactorOff>>,
    /// The answer for Kaan instead of a success.
    refusal: Mutex<Option<GmTwoFactorFailure>>,
}

impl GmTwoFactorDesk for FakeTwoFactor {
    fn switch_off(&self, off: GmTwoFactorOff) -> GmTwoFactorFuture<'_> {
        let answer = match off.login_name.to_ascii_lowercase().as_str() {
            "kaan" => self.refusal.lock().unwrap().map_or(Ok(KAAN), Err),
            "ayse" => Err(GmTwoFactorFailure::NotEnabled),
            _ => Err(GmTwoFactorFailure::NoSuchAccount),
        };
        self.asked.lock().unwrap().push(off);
        Box::pin(async move { answer })
    }
}

/// Ali (authority `rank`) at the editor with the 2FA page.
async fn two_factor_desk(rank: i32) -> (Desk, Arc<FakeTwoFactor>) {
    let mut d = desk(rank).await;
    let store = Arc::new(FakeTwoFactor::default());
    let state = Arc::try_unwrap(d.state).ok().unwrap();
    d.state = Arc::new(state.with_two_factor(Arc::clone(&store) as _));
    (d, store)
}

#[tokio::test]
async fn a_full_gm_switches_a_players_2fa_off_with_a_reason() {
    let (d, store) = two_factor_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let page = d.get(&cookie, PAGE).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(
        page.body.contains(r#"action="/editor/2fa/off""#),
        "{}",
        page.body
    );
    let done = d
        .post(
            &cookie,
            OFF,
            &with(
                &csrf,
                &[("account", " Kaan "), ("reason", "lost phone, ticket 12")],
            ),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert!(done.body.contains("is off"), "{}", done.body);
    assert!(
        done.body.contains("sessions of the game were ended"),
        "{}",
        done.body
    );
    let asked = store.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    let ali = d.f.accounts.find_by_login("ali").await.unwrap().unwrap().id;
    assert_eq!(
        (
            asked[0].login_name.as_str(),
            asked[0].gm,
            asked[0].reason.as_str()
        ),
        ("Kaan", ali, "lost phone, ticket 12")
    );
}

#[tokio::test]
async fn an_unknown_account_or_one_without_2fa_is_told() {
    let (d, _store) = two_factor_desk(0).await;
    let (cookie, csrf) = d.session().await;
    for (name, word) in [("nobody", "No account"), ("Ayse", "no 2FA on")] {
        let answer = d
            .post(
                &cookie,
                OFF,
                &with(&csrf, &[("account", name), ("reason", "why")]),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{name}");
        assert!(answer.body.contains(word), "{name}: {}", answer.body);
        assert!(!answer.body.contains("is off"), "{name}");
    }
}

/// The rank is asked again at every request, and once more in the write's own transaction.
#[tokio::test]
async fn a_gm_without_full_rights_switches_nothing() {
    for rank in [1, 250] {
        let (d, _) = two_factor_desk(rank).await;
        assert_eq!(
            d.login(PASSWORD).await.status,
            StatusCode::FORBIDDEN,
            "{rank}"
        );
    }
    let (d, store) = two_factor_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let fields = [("account", "Kaan"), ("reason", "lost phone")];
    d.f.accounts.set_authority("ali", 250).await.unwrap();
    let late = d.post(&cookie, OFF, &with(&csrf, &fields)).await;
    assert_eq!(late.location(), "/editor/login");
    assert!(store.asked.lock().unwrap().is_empty(), "nothing was asked");
    // The rank lost between the page's check and the write: the write's transaction refuses it.
    d.f.accounts.set_authority("ali", 0).await.unwrap();
    let (cookie, csrf) = d.session().await;
    *store.refusal.lock().unwrap() = Some(GmTwoFactorFailure::NotFullGm);
    let refused = d.post(&cookie, OFF, &with(&csrf, &fields)).await;
    assert_eq!(refused.location(), "/editor/login", "{}", refused.body);
}

#[tokio::test]
async fn the_2fa_form_needs_its_origin_its_token_an_account_and_a_reason() {
    let (d, store) = two_factor_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let fields = [("account", "Kaan"), ("reason", "lost phone")];
    let foreign = d
        .post_from("http://evil.example", &cookie, OFF, &with(&csrf, &fields))
        .await;
    assert_eq!(foreign.status, StatusCode::FORBIDDEN);
    for token in ["", "0", &csrf[1..]] {
        let answer = d.post(&cookie, OFF, &with(token, &fields)).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{token:?}");
    }
    let too_long = "x".repeat(201);
    for fields in [
        [("account", "Kaan"), ("reason", " ")],
        [("account", " "), ("reason", "why")],
        [("account", "Kaan"), ("reason", too_long.as_str())],
    ] {
        let answer = d.post(&cookie, OFF, &with(&csrf, &fields)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{fields:?}");
    }
    assert!(store.asked.lock().unwrap().is_empty(), "nothing was asked");
}

#[tokio::test]
async fn without_the_store_the_page_says_it_is_not_served() {
    let d = desk(0).await;
    let (cookie, _) = d.session().await;
    let page = d.get(&cookie, PAGE).await;
    assert_eq!(page.status, StatusCode::BAD_REQUEST);
    assert!(page.body.contains("not served here"), "{}", page.body);
}

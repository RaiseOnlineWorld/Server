//! The GMs' list of kicks in the content editor (G-P8-53): only a full GM at that moment reads it and clears an
//! account's kicks, a form needs its origin, its token and a reason, every text is escaped. The queries are
//! `ro-db`'s test `phase8_tables::a_cleared_kick_stays_listed_and_counts_no_more`.

use super::*;

use std::sync::Mutex;
use std::time::Duration;

use ro_db::{DbError, KickEntry, KickToClear};
use ro_login::kicks::{KickFuture, KickReview, KickStore};

/// A text a careless page would run.
const SCRIPT_TEXT: &str = "<script>alert(1)</script>";

/// Kicks in memory: a clearing marks every kick of its account up to its time.
#[derive(Default)]
struct FakeKicks {
    kicks: Mutex<Vec<KickEntry>>,
    cleared: Mutex<Vec<KickToClear>>,
}

impl KickStore for FakeKicks {
    fn list(&self, since: jiff::Timestamp) -> KickFuture<'_, Vec<KickEntry>> {
        let kicks: Vec<KickEntry> = self
            .kicks
            .lock()
            .unwrap()
            .iter()
            .filter(|kick| kick.at >= since)
            .cloned()
            .collect();
        Box::pin(async move { Ok::<_, DbError>(kicks) })
    }

    fn clear(&self, clear: KickToClear) -> KickFuture<'_, ()> {
        for kick in self.kicks.lock().unwrap().iter_mut() {
            if kick.account == clear.account && kick.at <= clear.at {
                kick.is_cleared = true;
            }
        }
        self.cleared.lock().unwrap().push(clear);
        Box::pin(async { Ok(()) })
    }
}

/// Ali (authority `rank`) at the editor, with three kicks of account 7 in the last day.
async fn kick_desk(rank: i32) -> (Desk, Arc<FakeKicks>) {
    let mut d = desk(rank).await;
    let now = jiff::Timestamp::from_millisecond(d.f.clock.unix_millis()).unwrap();
    let store = Arc::new(FakeKicks::default());
    for minutes in [30, 20, 10] {
        store.kicks.lock().unwrap().push(KickEntry {
            account: AccountId(7),
            character: Some(CharacterId(70)),
            violation_kind: 1,
            count: Some(20),
            detail: Some(SCRIPT_TEXT.to_owned()),
            at: now - jiff::SignedDuration::from_mins(minutes),
            is_cleared: false,
        });
    }
    let review = KickReview {
        window: Duration::from_secs(24 * 3_600),
        kicks: 3,
    };
    let state = Arc::try_unwrap(d.state).ok().unwrap();
    d.state = Arc::new(state.with_kicks(Arc::clone(&store) as _, review));
    (d, store)
}

#[tokio::test]
async fn a_full_gm_reads_the_kicks_and_clears_those_of_our_fault() {
    let (d, store) = kick_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let list = d.get(&cookie, "/editor/kicks").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert!(
        list.body.contains("Account 7 <b>to review</b>"),
        "{}",
        list.body
    );
    assert!(list.body.contains("SpeedExceeded"), "{}", list.body);
    assert!(list.body.contains("&lt;script&gt;"), "escaped");
    assert!(!list.body.contains("<script>"), "{}", list.body);
    let cleared = d
        .post(
            &cookie,
            "/editor/kicks/clear",
            &with(&csrf, &[("account", "7"), ("reason", "our speed check")]),
        )
        .await;
    assert_eq!(cleared.location(), "/editor/kicks", "{}", cleared.body);
    let written = store.cleared.lock().unwrap().clone();
    assert_eq!(written.len(), 1);
    assert_eq!(
        (written[0].account, written[0].detail.as_str()),
        (AccountId(7), "our speed check")
    );
    assert_eq!(
        written[0].gm,
        d.f.accounts.find_by_login("ali").await.unwrap().unwrap().id
    );
    let list = d.get(&cookie, "/editor/kicks").await;
    assert!(!list.body.contains("to review"), "{}", list.body);
    assert!(list.body.contains("cleared"), "{}", list.body);
    assert!(
        !list.body.contains("/editor/kicks/clear"),
        "nothing left to clear"
    );
}

#[tokio::test]
async fn the_rank_is_asked_again_and_a_form_needs_its_token_and_a_reason() {
    let (d, store) = kick_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let fields = [("account", "7"), ("reason", "forged")];
    let foreign = d
        .post_from(
            "http://evil.example",
            &cookie,
            "/editor/kicks/clear",
            &with(&csrf, &fields),
        )
        .await;
    assert_eq!(foreign.status, StatusCode::FORBIDDEN);
    for token in ["", "0", &csrf[1..]] {
        let answer = d
            .post(&cookie, "/editor/kicks/clear", &with(token, &fields))
            .await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{token:?}");
    }
    for fields in [
        [("account", "7"), ("reason", " ")],
        [("account", "x"), ("reason", "why")],
        [("account", "0"), ("reason", "why")],
    ] {
        let answer = d
            .post(&cookie, "/editor/kicks/clear", &with(&csrf, &fields))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{fields:?}");
    }
    // A GM whose rights were taken is sent to the login, at the list and at the form.
    d.f.accounts.set_authority("ali", 250).await.unwrap();
    assert_eq!(
        d.get(&cookie, "/editor/kicks").await.location(),
        "/editor/login"
    );
    let late = d
        .post(&cookie, "/editor/kicks/clear", &with(&csrf, &fields))
        .await;
    assert_eq!(late.location(), "/editor/login");
    assert!(
        store.cleared.lock().unwrap().is_empty(),
        "nothing was written"
    );
}

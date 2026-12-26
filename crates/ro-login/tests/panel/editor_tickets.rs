//! The GMs' support ticket pages in the content editor (K301 (3), K308 (6)): only a full GM at that moment
//! sees and answers, a form needs its origin and its token, every answer and close is audited, every text
//! escaped. The store's own rules are `ro-db`'s test `support_ticket`.

use super::*;

#[path = "../support/fake_store.rs"]
mod fake_store;

use fake_store::FakeTickets;
use ro_db::support_ticket::TicketStatus;

/// A text a careless page would run.
const SCRIPT_TEXT: &str = "</pre><script>alert(1)</script>";

/// Ali (authority `rank`) at the editor, with a store that holds one ticket of account 7.
async fn ticket_desk(rank: i32) -> (Desk, Arc<FakeTickets>) {
    let mut d = desk(rank).await;
    let store = Arc::new(FakeTickets::default());
    store.insert(AccountId(7), SCRIPT_TEXT);
    let state = Arc::try_unwrap(d.state).ok().unwrap();
    d.state = Arc::new(state.with_tickets(Arc::clone(&store) as _));
    (d, store)
}

async fn ali(d: &Desk) -> AccountId {
    d.f.accounts.find_by_login("ali").await.unwrap().unwrap().id
}

#[tokio::test]
async fn a_full_gm_reads_answers_and_closes_and_every_action_is_audited() {
    let (d, store) = ticket_desk(0).await;
    let (cookie, csrf) = d.session().await;
    let list = d.get(&cookie, "/editor/tickets").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert!(
        list.body
            .contains(r#"href="/editor/ticket?id=1">#1</a> <b>new</b>"#),
        "{}",
        list.body
    );
    assert!(!list.body.contains("alert(1)"), "the list shows no text");
    let open_only = d.get(&cookie, "/editor/tickets?status=closed").await;
    assert!(!open_only.body.contains("?id=1"), "{}", open_only.body);

    let page = d.get(&cookie, "/editor/ticket?id=1").await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(
        page.body
            .contains("&lt;/pre&gt;&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{}",
        page.body
    );
    assert!(!page.body.contains("<script"), "{}", page.body);

    let answered = d
        .post(
            &cookie,
            "/editor/ticket/answer",
            &with(&csrf, &[("id", "1"), ("body", "Look in your bank.")]),
        )
        .await;
    assert_eq!(
        answered.location(),
        "/editor/ticket?id=1",
        "{}",
        answered.body
    );
    assert_eq!(
        store.messages(1),
        [
            (false, SCRIPT_TEXT.to_owned()),
            (true, "Look in your bank.".to_owned())
        ]
    );
    let closed = d
        .post(
            &cookie,
            "/editor/ticket/close",
            &with(&csrf, &[("id", "1")]),
        )
        .await;
    assert_eq!(closed.location(), "/editor/ticket?id=1");
    assert_eq!(store.status(1), TicketStatus::Closed);
    let gm = ali(&d).await;
    assert_eq!(
        *store.audit.lock().unwrap(),
        [(gm, 1, "answered"), (gm, 1, "closed")]
    );
    // A closed ticket takes no answer, and the page has no form for one.
    let late = d
        .post(
            &cookie,
            "/editor/ticket/answer",
            &with(&csrf, &[("id", "1"), ("body", "late")]),
        )
        .await;
    assert_eq!(late.status, StatusCode::BAD_REQUEST);
    assert!(late.body.contains("The ticket is closed."), "{}", late.body);
    let page = d.get(&cookie, "/editor/ticket?id=1").await;
    assert!(
        !page.body.contains("/editor/ticket/answer"),
        "{}",
        page.body
    );
    assert_eq!(store.messages(1).len(), 2);
}

#[tokio::test]
async fn the_rank_is_asked_again_at_every_ticket_request() {
    let (d, store) = ticket_desk(0).await;
    let (cookie, csrf) = d.session().await;
    d.f.accounts.set_authority("ali", 250).await.unwrap();
    let answer = d
        .post(
            &cookie,
            "/editor/ticket/answer",
            &with(&csrf, &[("id", "1"), ("body", "from a limited GM")]),
        )
        .await;
    assert_eq!(answer.location(), "/editor/login");
    for path in ["/editor/tickets", "/editor/ticket?id=1"] {
        assert_eq!(
            d.get(&cookie, path).await.location(),
            "/editor/login",
            "{path}"
        );
        assert_eq!(d.get("", path).await.location(), "/editor/login", "{path}");
    }
    assert_eq!(store.messages(1).len(), 1);
    assert!(store.audit.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_ticket_form_needs_its_origin_and_its_token() {
    let (d, store) = ticket_desk(0).await;
    let (cookie, csrf) = d.session().await;
    for path in ["/editor/ticket/answer", "/editor/ticket/close"] {
        let fields = [("id", "1"), ("body", "forged")];
        let foreign = d
            .post_from("http://evil.example", &cookie, path, &with(&csrf, &fields))
            .await;
        assert_eq!(foreign.status, StatusCode::FORBIDDEN, "{path}");
        for token in ["", "0", &csrf[1..]] {
            let answer = d.post(&cookie, path, &with(token, &fields)).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{path} {token:?}");
        }
    }
    assert_eq!(store.messages(1).len(), 1);
    assert_eq!(store.status(1), TicketStatus::Open);
    // An empty answer and an unknown ticket write nothing.
    for fields in [[("id", "1"), ("body", " ")], [("id", "9"), ("body", "x")]] {
        let answer = d
            .post(&cookie, "/editor/ticket/answer", &with(&csrf, &fields))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{fields:?}");
    }
    assert!(store.audit.lock().unwrap().is_empty());
}

#[tokio::test]
async fn without_a_store_the_ticket_pages_say_so() {
    let d = desk(0).await;
    let (cookie, _) = d.session().await;
    let page = d.get(&cookie, "/editor/tickets").await;
    assert_eq!(page.status, StatusCode::BAD_REQUEST);
    assert!(page.body.contains("not served here"), "{}", page.body);
}

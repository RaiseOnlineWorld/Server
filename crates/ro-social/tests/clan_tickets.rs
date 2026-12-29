//! K301 (3), P9-224: the in-game ticket window on the clan socket (`clan-tickets`), end to end on loopback
//! (`docs/phase-8/re-clan-tickets.md`). The window lists the tickets of the socket's account, reads one and sends
//! another message to one; the account is always the verified character's. The tickets come from a fake server
//! desk; a refusal is told with a `notice-message` banner of our own text. No database, no fixtures (quick).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use ro_social::{TicketDesk, TicketLine, TicketNote, TicketRefusal, TicketThread};
use serde_json::{Value, json};
use support::{
    KNOWN_CHARACTER, KNOWN_SESSION, QUIET, Running, SioClient, log_text, start, start_tickets,
    wait_for_log,
};

const CLAN: &str = "clan.riseonlineworld.com";

/// The account of [`KNOWN_CHARACTER`] (`OneCharacter`'s `user_id`).
const OWN_ACCOUNT: i64 = 77;

/// Another account, whose tickets the verified socket must never see.
const OTHER_ACCOUNT: i64 = 88;

fn clan_query(character_id: i64, session_key: &str) -> String {
    format!(
        "&character_id={character_id}&isGlobal=0&lang=en&session_key={session_key}&zone_number=1"
    )
}

/// The marker of a refusal's log line.
fn refused(reason: &str) -> String {
    format!("refusal=\"{reason}\"")
}

/// A clan socket verified as `Tester` ([`KNOWN_CHARACTER`]).
async fn verified(server: &Running) -> SioClient {
    let query = clan_query(KNOWN_CHARACTER, KNOWN_SESSION);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (event, data) = client.next_event().await;
    assert_eq!(
        (
            event.as_str(),
            &data["sub_type"],
            &data["character"]["name"]
        ),
        ("message", &json!("handshake_login"), &json!("Tester")),
        "vacuum guard: verified as Tester"
    );
    client
}

/// The `notice-message` banner of `text` at the top.
fn notice(text: &str) -> (String, Value) {
    (
        "notice-message".to_owned(),
        json!({"type": "notice", "message": text, "event": "notice", "position": 1}),
    )
}

/// One stored ticket of the fake desk.
struct Stored {
    account: i64,
    line: TicketLine,
    closed: bool,
    notes: Vec<TicketNote>,
}

/// The server side: tickets per account; every stored reply is noted as (account, ticket, text).
struct Desk {
    tickets: Mutex<Vec<Stored>>,
    replies: Mutex<Vec<(i64, i64, String)>>,
}

fn note(from_gm: bool, text: &str) -> TicketNote {
    TicketNote {
        from_gm,
        written_at: "2026-12-25 18:04 UTC".to_owned(),
        text: text.to_owned(),
    }
}

fn line(id: i64, status: &str, subject: &str) -> TicketLine {
    TicketLine {
        id,
        status: status.to_owned(),
        subject: subject.to_owned(),
        created_at: "2026-12-25 18:00 UTC".to_owned(),
    }
}

impl Desk {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            tickets: Mutex::new(vec![
                Stored {
                    account: OWN_ACCOUNT,
                    line: line(31, "Cevaplandı / Answered", "Hata / Bug"),
                    closed: false,
                    notes: vec![note(false, "my item is gone"), note(true, "we look at it")],
                },
                Stored {
                    account: OWN_ACCOUNT,
                    line: line(7, "Kapandı / Closed", "Hesap / Account"),
                    closed: true,
                    notes: vec![note(false, "old question")],
                },
                Stored {
                    account: OTHER_ACCOUNT,
                    line: line(50, "GM bekleniyor / Waiting for a GM", "Diğer / Other"),
                    closed: false,
                    notes: vec![note(false, "somebody else's words")],
                },
            ]),
            replies: Mutex::new(Vec::new()),
        })
    }

    fn replies(&self) -> Vec<(i64, i64, String)> {
        self.replies.lock().unwrap().clone()
    }
}

impl TicketDesk for Desk {
    fn list(&self, account: i64) -> BoxFuture<'_, Result<Vec<TicketLine>, TicketRefusal>> {
        let lines = self
            .tickets
            .lock()
            .unwrap()
            .iter()
            .filter(|t| t.account == account)
            .map(|t| t.line.clone())
            .collect();
        Box::pin(async move { Ok(lines) })
    }

    fn read(
        &self,
        account: i64,
        ticket: i64,
    ) -> BoxFuture<'_, Result<TicketThread, TicketRefusal>> {
        let found = self
            .tickets
            .lock()
            .unwrap()
            .iter()
            .find(|t| t.account == account && t.line.id == ticket)
            .map(|t| TicketThread {
                id: t.line.id,
                author: Some("Opener".to_owned()),
                notes: t.notes.clone(),
            })
            .ok_or(TicketRefusal::NotFound);
        Box::pin(async move { found })
    }

    fn reply(
        &self,
        account: i64,
        ticket: i64,
        text: String,
    ) -> BoxFuture<'_, Result<(), TicketRefusal>> {
        let mut tickets = self.tickets.lock().unwrap();
        let outcome = match tickets
            .iter_mut()
            .find(|t| t.account == account && t.line.id == ticket)
        {
            None => Err(TicketRefusal::NotFound),
            Some(t) if t.closed => Err(TicketRefusal::Closed),
            Some(_) if text.trim().is_empty() => Err(TicketRefusal::BadText),
            Some(t) => {
                t.notes.push(note(false, text.trim()));
                self.replies
                    .lock()
                    .unwrap()
                    .push((account, ticket, text.clone()));
                Ok(())
            }
        };
        Box::pin(async move { outcome })
    }
}

/// The list answer of `Tester`'s two tickets.
fn own_list() -> Value {
    json!({
        "event": "clan-tickets",
        "self": "open",
        "results": [
            {"id": 31, "status": "Cevaplandı / Answered", "subject": "Hata / Bug",
             "created_at": "2026-12-25 18:00 UTC"},
            {"id": 7, "status": "Kapandı / Closed", "subject": "Hesap / Account",
             "created_at": "2026-12-25 18:00 UTC"},
        ],
    })
}

fn message(kind: &str, text: &str, sender: &str) -> Value {
    json!({"type": kind, "created_at": "2026-12-25 18:04 UTC", "message": text, "sender": sender})
}

// covers: socketio:clan.c2s.clan_tickets socketio:clan.s2c.clan_tickets_list
// covers: socketio:clan.s2c.clan_tickets_detail socketio:clan.s2c.clan_tickets_reply
#[tokio::test]
async fn the_window_lists_reads_and_answers_the_own_accounts_tickets() {
    let desk = Desk::new();
    let server = start_tickets(desk.clone()).await;
    let mut client = verified(&server).await;

    // The window opens: the account's tickets, the other account's ticket 50 not among them.
    client
        .emit("clan-tickets", json!({"action": "list", "self": "open"}))
        .await;
    assert_eq!(
        client.next_event().await,
        ("message".to_owned(), own_list())
    );

    // A ticket of the list is clicked: its messages, the GM's on the admin side. The client writes the id as a
    // float.
    client
        .emit(
            "clan-tickets",
            json!({"id": 31.0, "action": "detail", "self": "detail"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        (
            "message".to_owned(),
            json!({"event": "clan-tickets", "self": "detail", "id": 31, "results": [
                message("user", "my item is gone", "Opener"),
                message("admin", "we look at it", "GM"),
            ]})
        )
    );

    // Another message: stored for the socket's account, answered with the ticket, whose messages the client then
    // asks for again.
    let words = "thanks, it is the sword of my alt";
    client
        .emit(
            "clan-tickets",
            json!({"id": 31, "action": "reply", "self": "reply", "content": words}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        (
            "message".to_owned(),
            json!({"event": "clan-tickets", "self": "reply", "id": 31})
        )
    );
    assert_eq!(desk.replies(), [(OWN_ACCOUNT, 31, words.to_owned())]);
    client
        .emit(
            "clan-tickets",
            json!({"id": 31, "action": "detail", "self": "detail"}),
        )
        .await;
    let (event, detail) = client.next_event().await;
    assert_eq!(event, "message");
    assert_eq!(
        detail["results"].as_array().map(Vec::len),
        Some(3),
        "the new message is the last"
    );
    assert_eq!(detail["results"][2], message("user", words, "Opener"));
    client.expect_quiet().await;

    // The text of a ticket is personal data: no log line carries it.
    assert!(
        !log_text().contains("sword of my alt"),
        "a ticket's text is logged"
    );
    assert!(
        log_text().contains("service=\"clan\""),
        "vacuum guard: the capture holds the clan socket's lines"
    );
}

#[tokio::test]
async fn another_accounts_ticket_is_no_such_ticket_and_a_closed_one_takes_no_message() {
    let desk = Desk::new();
    let mut server = start_tickets(desk.clone()).await;
    let mut client = verified(&server).await;

    // Ticket 50 is the other account's: no such ticket, for reading and writing alike.
    client
        .emit(
            "clan-tickets",
            json!({"id": 50, "action": "detail", "self": "detail"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        notice("Böyle bir destek talebi yok. / There is no such ticket.")
    );
    client
        .emit(
            "clan-tickets",
            json!({"id": 50, "action": "reply", "self": "reply", "content": "let me in"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        notice("Böyle bir destek talebi yok. / There is no such ticket.")
    );
    wait_for_log(&[&refused("not_found"), "ticket request refused"]).await;

    // Ticket 7 is closed.
    client
        .emit(
            "clan-tickets",
            json!({"id": 7, "action": "reply", "self": "reply", "content": "one more"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        notice(
            "Bu talep kapandı, lütfen yeni bir talep açın. / This ticket is closed, please open a new one."
        )
    );
    wait_for_log(&[&refused("closed"), "ticket request refused"]).await;

    // An empty text (the window sends none, a forged client may).
    client
        .emit(
            "clan-tickets",
            json!({"id": 31, "action": "reply", "self": "reply", "content": "   "}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        notice(
            "Mesaj boş, çok uzun ya da izin verilmeyen bir karakter içeriyor. / The message is empty, too long or holds a character that is not allowed."
        )
    );
    assert!(desk.replies().is_empty(), "nothing stored");
    client.expect_quiet().await;
    assert!(server.reports.try_recv().is_err(), "no violation reported");
}

#[tokio::test]
async fn an_unbound_socket_an_unknown_request_or_an_unopened_desk_is_refused() {
    let mut server = start().await;

    // A socket without a verified character: a violation, no answer, never reported (it names nobody).
    let mut stranger = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    stranger
        .emit("clan-tickets", json!({"action": "list", "self": "open"}))
        .await;
    stranger.expect_quiet().await;
    wait_for_log(&[&refused("unbound"), "ticket request refused"]).await;
    wait_for_log(&[
        "kind=\"unbound\"",
        "clan-tickets of a socket without a verified character",
    ])
    .await;
    assert!(
        server.reports.try_recv().is_err(),
        "an unbound socket names nobody"
    );

    let mut client = verified(&server).await;
    // A request the window does not send, and one without its ticket: dropped with a logged reason.
    client
        .emit(
            "clan-tickets",
            json!({"action": "create", "self": "create"}),
        )
        .await;
    client
        .emit(
            "clan-tickets",
            json!({"action": "detail", "self": "detail"}),
        )
        .await;
    // Not decoded: the id is text.
    client
        .emit(
            "clan-tickets",
            json!({"id": "31", "action": "detail", "self": "detail"}),
        )
        .await;
    client.expect_quiet().await;
    wait_for_log(&[&refused("action_unresolved"), "ticket request refused"]).await;
    wait_for_log(&[&refused("malformed"), "ticket request refused"]).await;
    wait_for_log(&["event=\"clan-tickets\"", "payload rejected"]).await;

    // The server has not opened the desk: the window is told the tickets cannot be read.
    client
        .emit("clan-tickets", json!({"action": "list", "self": "open"}))
        .await;
    assert_eq!(
        client.next_event().await,
        notice(
            "Destek talepleri şu anda okunamıyor, lütfen daha sonra tekrar deneyin. / The tickets cannot be read right now, please try again later."
        )
    );
    wait_for_log(&[&refused("desk_closed"), "ticket request refused"]).await;
    // Served by the ticket window, never ignored as an event without a handler.
    let ignored = log_text()
        .lines()
        .filter(|l| l.contains("clan-tickets") && l.contains("event ignored"))
        .count();
    assert_eq!(ignored, 0, "served, not ignored");
}

/// The burst of the side services' request rate (`tickets::RATE`, ours).
const BURST: usize = 12;

/// P9-595: the window's requests are paced like the clan requests: a flood is answered no faster than the rate,
/// and recorded, because each request reads the database.
#[tokio::test]
async fn a_flood_of_ticket_requests_is_paced_and_recorded() {
    let desk = Desk::new();
    let server = start_tickets(desk.clone()).await;
    let mut client = verified(&server).await;
    for _ in 0..3 * BURST {
        client
            .emit("clan-tickets", json!({"action": "list", "self": "open"}))
            .await;
    }
    let mut answered = 0;
    while client.next_event_within(QUIET).await.is_some() {
        answered += 1;
    }
    assert!(
        (BURST..2 * BURST).contains(&answered),
        "{answered} of a flood"
    );
    wait_for_log(&["kind=\"flood\"", "ticket requests"]).await;
}

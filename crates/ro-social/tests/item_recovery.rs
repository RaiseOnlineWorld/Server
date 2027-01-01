//! K319: the item-recovery and Gift of Reclamation windows on the clan socket, end to end on loopback
//! (`docs/phase-9/re-k319-item-recovery-reclamation.md`). Requests are judged against the socket's verified
//! character; the rows come from a fake server desk. A refused or uncertain buy is told after the list with a
//! `notice-message` banner of our own text (K329). A lost item is reclaimed with the same buy when the server lists
//! it in the Item-recovery window (K341 (3)). No database, no fixtures (quick).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use ro_social::{
    BuyRefusal, RecoveryClaim, RecoveryEntry, RecoveryWindow, RecoveryWindows, SocialViolation,
};
use serde_json::{Value, json};
use support::{
    KNOWN_CHARACTER, KNOWN_SESSION, QUIET, Running, SioClient, end_session, start, start_recovery,
    wait_for_log,
};

const CLAN: &str = "clan.riseonlineworld.com";

/// Another character, whose rows the verified one must never buy.
const OTHER_CHARACTER: i64 = 999;
const ITEM: i32 = 120_010_041;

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

fn entry(id: i64, claimed: bool) -> RecoveryEntry {
    RecoveryEntry {
        id,
        item_id: ITEM,
        amount: 2,
        price: 300,
        claimed,
        kind: SOLD,
    }
}

/// The stored source of a sold row and of a lost one (`game.recoverable_item.source`), sent as `type`.
const SOLD: i16 = 1;
const LOST: i16 = 2;

/// The server side: rows per character and window; every buy is noted and answered with `answer` (a claimed
/// row is marked, as the database does).
struct Desk {
    answer: RecoveryClaim,
    rows: Mutex<Vec<(i64, RecoveryWindow, RecoveryEntry)>>,
    buys: Mutex<Vec<(i64, i64)>>,
}

impl Desk {
    fn with_rows(
        answer: RecoveryClaim,
        rows: Vec<(i64, RecoveryWindow, RecoveryEntry)>,
    ) -> Arc<Self> {
        Arc::new(Self {
            answer,
            rows: Mutex::new(rows),
            buys: Mutex::new(Vec::new()),
        })
    }

    fn answering(answer: RecoveryClaim) -> Arc<Self> {
        Arc::new(Self {
            answer,
            rows: Mutex::new(vec![
                (
                    KNOWN_CHARACTER,
                    RecoveryWindow::ItemRecovery,
                    entry(9, false),
                ),
                (
                    KNOWN_CHARACTER,
                    RecoveryWindow::ItemRecovery,
                    entry(5, true),
                ),
                (KNOWN_CHARACTER, RecoveryWindow::FailedPool, entry(6, false)),
                (KNOWN_CHARACTER, RecoveryWindow::FailedPool, entry(7, true)),
                (
                    OTHER_CHARACTER,
                    RecoveryWindow::ItemRecovery,
                    entry(11, false),
                ),
            ]),
            buys: Mutex::new(Vec::new()),
        })
    }

    fn buys(&self) -> Vec<(i64, i64)> {
        self.buys.lock().unwrap().clone()
    }
}

impl RecoveryWindows for Desk {
    fn rows(
        &self,
        character: i64,
        window: RecoveryWindow,
    ) -> BoxFuture<'_, Option<Vec<RecoveryEntry>>> {
        let rows = self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|(c, w, _)| *c == character && *w == window)
            .map(|(_, _, e)| e.clone())
            .collect();
        Box::pin(async move { Some(rows) })
    }

    fn buy_back(&self, character: i64, id: i64) -> BoxFuture<'_, RecoveryClaim> {
        self.buys.lock().unwrap().push((character, id));
        if self.answer == RecoveryClaim::Claimed {
            for (c, _, e) in self.rows.lock().unwrap().iter_mut() {
                if *c == character && e.id == id {
                    e.claimed = true;
                }
            }
        }
        let answer = self.answer;
        Box::pin(async move { answer })
    }
}

/// The `item-recovery` answer of the rows 9 and 5 of `Tester`, 9 claimed or not.
fn recovery_list(nine_claimed: bool) -> Value {
    json!({"results": [
        {"itemId": ITEM, "amount": "2", "buy_price": 300, "type": "1", "buy_index": 0, "buy_id": "9",
         "is_claimed": u8::from(nine_claimed)},
        {"itemId": ITEM, "amount": "2", "buy_price": 300, "type": "1", "buy_index": 1, "buy_id": "5",
         "is_claimed": 1},
    ]})
}

fn buy(id: &str, index: &str) -> Value {
    json!({"action": "buy", "buy_id": id, "buy_index": index})
}

/// The `notice-message` banner of `text` at the top (K329).
fn notice(text: &str) -> (String, Value) {
    (
        "notice-message".to_owned(),
        json!({"type": "notice", "message": text, "event": "notice", "position": 1}),
    )
}

// covers: socketio:clan.c2s.item_recovery socketio:clan.s2c.item_recovery_list
#[tokio::test]
async fn item_recovery_lists_the_own_rows_and_a_buy_claims_one_and_refreshes_them() {
    let desk = Desk::answering(RecoveryClaim::Claimed);
    let server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;

    // The list is asked without an action, with an empty payload or none.
    for ask in [json!({}), Value::Null] {
        client.emit("item-recovery", ask).await;
        assert_eq!(
            client.next_event().await,
            ("item-recovery".to_owned(), recovery_list(false))
        );
    }

    // The buy of row 9 at position 0: claimed, and the refreshed list shows it.
    client.emit("item-recovery", buy("9", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), recovery_list(true))
    );
    assert_eq!(desk.buys(), [(KNOWN_CHARACTER, 9)]);
    wait_for_log(&["claim=\"claimed\"", "item recovery buy answered"]).await;
    // A claimed item is told by the list alone: no notice.
    client.expect_quiet().await;

    // Bought already: refused before the server, the list again and the notice.
    client.emit("item-recovery", buy("9", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), recovery_list(true))
    );
    assert_eq!(
        client.next_event().await,
        notice("Bu eşya zaten geri alındı. / This item has already been bought back.")
    );
    wait_for_log(&["event=item-recovery", &refused("already_claimed")]).await;
    assert_eq!(desk.buys().len(), 1, "never sent twice");
    client.expect_quiet().await;
}

#[tokio::test]
async fn a_buy_of_another_characters_row_or_at_a_stale_position_is_refused_with_the_list() {
    let desk = Desk::answering(RecoveryClaim::Claimed);
    let mut server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;

    // Row 11 is the other character's: not in this window's list.
    client.emit("item-recovery", buy("11", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), recovery_list(false))
    );
    assert_eq!(
        client.next_event().await,
        notice("Bu eşya geri alma listenizde yok. / This item is not in your recovery list.")
    );
    wait_for_log(&["event=item-recovery", &refused("not_listed")]).await;

    // Row 9 is at position 0, not 1: the window's list is old.
    client.emit("item-recovery", buy("9", "1")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), recovery_list(false))
    );
    assert_eq!(
        client.next_event().await,
        notice(
            "Geri alma listesi değişti, lütfen tekrar deneyin. / The recovery list has changed, please try again."
        )
    );
    wait_for_log(&["event=item-recovery", &refused("stale_index")]).await;

    // A buy without whole numbers is dropped; an unknown action too.
    client.emit("item-recovery", buy("9", "x")).await;
    client
        .emit("item-recovery", json!({"action": "sell"}))
        .await;
    client.expect_quiet().await;
    wait_for_log(&["event=item-recovery", &refused("malformed")]).await;
    wait_for_log(&["event=item-recovery", &refused("action_unresolved")]).await;
    assert!(desk.buys().is_empty(), "nothing reached the server");
    assert!(server.reports.try_recv().is_err(), "no violation");
}

#[tokio::test]
async fn a_buy_refused_by_the_server_or_of_an_uncertain_outcome_is_answered_with_the_list_and_a_notice()
 {
    for (answer, label, text) in [
        (
            RecoveryClaim::NotHere,
            "claim=\"not_here\"",
            "Eşya geri almak için oyunda olmalısınız. / You must be in the game to buy an item back.",
        ),
        (
            RecoveryClaim::Unknown,
            "claim=\"unknown\"",
            "Geri alma sonucu belli değil, lütfen Pazar kutunuzu (Siparişlerim) kontrol edin. / The outcome of the buy-back is not certain, please check your Auction House box (My Orders).",
        ),
        (
            RecoveryClaim::Refused(BuyRefusal::NotEnoughGold),
            "reason=\"not_enough_gold\"",
            "Yeterli altınınız yok. / You do not have enough gold.",
        ),
        (
            RecoveryClaim::Refused(BuyRefusal::NoRoom),
            "reason=\"no_room\"",
            "Çantanızda yeterli yer yok. / There is not enough room in your bag.",
        ),
        (
            RecoveryClaim::Refused(BuyRefusal::NotCommitted),
            "reason=\"not_committed\"",
            "Eşya geri alınamadı, lütfen tekrar deneyin. / The item could not be bought back, please try again.",
        ),
    ] {
        let desk = Desk::answering(answer);
        let server = start_recovery(desk.clone()).await;
        let mut client = verified(&server).await;
        client.emit("item-recovery", buy("9", "0")).await;
        assert_eq!(
            client.next_event().await,
            ("item-recovery".to_owned(), recovery_list(false))
        );
        assert_eq!(client.next_event().await, notice(text));
        assert_eq!(desk.buys(), [(KNOWN_CHARACTER, 9)], "vacuum guard: sent");
        wait_for_log(&[label, "item recovery buy answered"]).await;
        client.expect_quiet().await;
    }
}

// covers: socketio:clan.c2s.item_failed_pool socketio:clan.s2c.item_failed_pool_list
#[tokio::test]
async fn the_gift_of_reclamation_lists_the_own_unclaimed_losses() {
    let desk = Desk::answering(RecoveryClaim::Claimed);
    let mut server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;

    client
        .emit(
            "item-failed-pool",
            json!({"action": "list", "character_name": "Tester"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        (
            "message".to_owned(),
            json!({"results": [{"character_name": "Tester", "item_id": ITEM}]})
        )
    );

    // Another character's pool: a binding violation reported for the socket's own character, no answer.
    client
        .emit(
            "item-failed-pool",
            json!({"action": "list", "character_name": "SomebodyElse"}),
        )
        .await;
    client.expect_quiet().await;
    let report = tokio::time::timeout(std::time::Duration::from_secs(5), server.reports.recv())
        .await
        .expect("a report")
        .expect("the queue is open");
    assert_eq!(
        (report.character, report.violation, report.service),
        (KNOWN_CHARACTER, SocialViolation::BindingMismatch, "clan")
    );

    // A reclaim: the window is not known to send one.
    client
        .emit(
            "item-failed-pool",
            json!({"action": "reclaim", "character_name": "Tester", "item_id": ITEM}),
        )
        .await;
    client.expect_quiet().await;
    wait_for_log(&["event=item-failed-pool", &refused("action_unresolved")]).await;
    assert!(desk.buys().is_empty());
}

#[tokio::test]
async fn without_a_verified_character_or_an_open_desk_nothing_is_answered() {
    let mut server = start().await;

    // A socket without a verified character: a violation, no answer, never reported (it names nobody).
    let mut stranger = SioClient::connect(server.clan, CLAN, Some(&server.cert), "").await;
    stranger
        .emit(
            "item-failed-pool",
            json!({"action": "list", "character_name": "Tester"}),
        )
        .await;
    stranger.emit("item-recovery", json!({})).await;
    stranger.expect_quiet().await;
    wait_for_log(&["event=item-failed-pool", &refused("unbound")]).await;
    wait_for_log(&["event=item-recovery", &refused("unbound")]).await;
    assert!(
        server.reports.try_recv().is_err(),
        "an unbound socket names nobody"
    );

    // The server has not opened the windows: refused as closed.
    let mut client = verified(&server).await;
    client.emit("item-recovery", json!({})).await;
    client.expect_quiet().await;
    wait_for_log(&["event=item-recovery", &refused("closed")]).await;

    // A malformed request is dropped before it is judged; the socket stays.
    client
        .emit(
            "item-failed-pool",
            json!({"action": "list", "character_name": 7}),
        )
        .await;
    client.expect_quiet().await;
    wait_for_log(&["event=\"item-failed-pool\"", "payload rejected"]).await;
    client.emit("get-server", json!({})).await;
    let (event, _) = client.next_event().await;
    assert_eq!(event, "message", "the socket still answers");
    assert!(server.reports.try_recv().is_err(), "no report in all");
}

/// A lost item with a recovery row (the build's one, K341 (3)): 121210047, reclaimed for 50,000 gold.
const BOUND: i32 = 121_210_047;
const FEE: i64 = 50_000;

/// The server lists a reclaimable lost item (row 7) in the Item-recovery window, beside the sold row 9; the
/// pool lists row 7 and row 6, a loss without a recovery row.
fn reclaim_desk() -> Arc<Desk> {
    let lost = |id: i64, item_id: i32, price: i64| RecoveryEntry {
        id,
        item_id,
        amount: 1,
        price,
        claimed: false,
        kind: LOST,
    };
    Desk::with_rows(
        RecoveryClaim::Claimed,
        vec![
            (
                KNOWN_CHARACTER,
                RecoveryWindow::ItemRecovery,
                lost(7, BOUND, FEE),
            ),
            (
                KNOWN_CHARACTER,
                RecoveryWindow::ItemRecovery,
                entry(9, false),
            ),
            (
                KNOWN_CHARACTER,
                RecoveryWindow::FailedPool,
                lost(7, BOUND, 300),
            ),
            (
                KNOWN_CHARACTER,
                RecoveryWindow::FailedPool,
                lost(6, ITEM, 300),
            ),
        ],
    )
}

/// The `item-recovery` answer of [`reclaim_desk`], row 7 claimed or not.
fn reclaim_list(seven_claimed: bool) -> Value {
    json!({"results": [
        {"itemId": BOUND, "amount": "1", "buy_price": FEE, "type": "2", "buy_index": 0, "buy_id": "7",
         "is_claimed": u8::from(seven_claimed)},
        {"itemId": ITEM, "amount": "2", "buy_price": 300, "type": "1", "buy_index": 1, "buy_id": "9",
         "is_claimed": 0},
    ]})
}

#[tokio::test]
async fn a_lost_item_is_reclaimed_with_the_item_recovery_buy_at_its_fee() {
    let desk = reclaim_desk();
    let server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;

    client.emit("item-recovery", json!({})).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(false)),
        "the reclaimable loss is listed with its fee"
    );
    client.emit("item-recovery", buy("7", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(true))
    );
    assert_eq!(desk.buys(), [(KNOWN_CHARACTER, 7)]);
    client.expect_quiet().await;

    // Once: the same buy again is refused before the server.
    client.emit("item-recovery", buy("7", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(true))
    );
    assert_eq!(
        client.next_event().await,
        notice("Bu eşya zaten geri alındı. / This item has already been bought back.")
    );
    assert_eq!(desk.buys().len(), 1, "never sent twice");
    client.expect_quiet().await;
}

#[tokio::test]
async fn a_lost_item_without_a_recovery_row_or_of_a_stale_position_is_refused_with_the_notice() {
    let desk = reclaim_desk();
    let mut server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;

    // The pool shows both losses.
    client
        .emit(
            "item-failed-pool",
            json!({"action": "list", "character_name": "Tester"}),
        )
        .await;
    assert_eq!(
        client.next_event().await,
        (
            "message".to_owned(),
            json!({"results": [
                {"character_name": "Tester", "item_id": BOUND},
                {"character_name": "Tester", "item_id": ITEM},
            ]})
        )
    );

    // Row 6 is in the pool only: no recovery row, not in the Item-recovery list.
    client.emit("item-recovery", buy("6", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(false))
    );
    assert_eq!(
        client.next_event().await,
        notice("Bu eşya geri alma listenizde yok. / This item is not in your recovery list.")
    );
    wait_for_log(&["event=item-recovery", &refused("not_listed")]).await;

    // Row 7 at an old position.
    client.emit("item-recovery", buy("7", "1")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(false))
    );
    assert_eq!(
        client.next_event().await,
        notice(
            "Geri alma listesi değişti, lütfen tekrar deneyin. / The recovery list has changed, please try again."
        )
    );
    wait_for_log(&["event=item-recovery", &refused("stale_index")]).await;
    client.expect_quiet().await;
    assert!(desk.buys().is_empty(), "nothing reached the server");
    assert!(server.reports.try_recv().is_err(), "no violation");

    // Vacuum guard: the same row at its position reaches the server.
    client.emit("item-recovery", buy("7", "0")).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), reclaim_list(true))
    );
    assert_eq!(desk.buys(), [(KNOWN_CHARACTER, 7)]);
}

/// The burst of the side services' request rate (`recovery::RATE`, ours).
const BURST: usize = 12;

/// P9-595: the window's requests are paced like the clan requests: a flood is answered no faster than the rate,
/// and recorded, because each request reads the database.
#[tokio::test]
async fn a_flood_of_recovery_requests_is_paced_and_recorded() {
    let desk = Desk::answering(RecoveryClaim::Claimed);
    let server = start_recovery(desk.clone()).await;
    let mut client = verified(&server).await;
    for _ in 0..3 * BURST {
        client.emit("item-recovery", json!({})).await;
    }
    let mut answered = 0;
    while client.next_event_within(QUIET).await.is_some() {
        answered += 1;
    }
    assert!(
        (BURST..2 * BURST).contains(&answered),
        "{answered} of a flood"
    );
    wait_for_log(&["kind=\"flood\"", "item recovery requests"]).await;
}

/// P9-603: the windows act for the character of the handshake only while its session still plays it: after the
/// session ended, a socket that stayed open gets no list and the request is recorded.
#[tokio::test]
async fn a_socket_whose_session_ended_gets_no_recovery_list() {
    let desk = Desk::answering(RecoveryClaim::Claimed);
    let server = start_recovery(desk.clone()).await;
    let key = format!("{KNOWN_SESSION}-recovery-ends");
    let query = clan_query(KNOWN_CHARACTER, &key);
    let mut client = SioClient::connect(server.clan, CLAN, Some(&server.cert), &query).await;
    let (_, login) = client.next_event().await;
    assert_eq!(
        login["sub_type"], "handshake_login",
        "vacuum guard: verified"
    );
    client.emit("item-recovery", json!({})).await;
    assert_eq!(
        client.next_event().await,
        ("item-recovery".to_owned(), recovery_list(false))
    );
    end_session(&key);
    client.emit("item-recovery", json!({})).await;
    client.expect_quiet().await;
    wait_for_log(&[
        "kind=\"binding_mismatch\"",
        "clan request of a session that plays this character no more",
    ])
    .await;
}

//! The chat task's own tests (P9-411: moved from `chat/mod.rs`).

use super::lines::{hides_the_name, outgoing};
use super::registrations::lookup_candidates;
use super::sockets::{admits, deliver, offer};
use super::*;

#[tokio::test]
async fn a_full_queue_drops_client_lines_but_never_a_lifecycle_command() {
    let (tx, mut rx) = mpsc::channel(1);
    let sid = Sid::new();
    // The queue is full: a client line is dropped and counted.
    assert!(offer(&tx, Command::Gone { sid }));
    let line = Command::PmBlock {
        sid,
        block: PmBlock { action: None },
    };
    assert!(!offer(&tx, line));
    // Lifecycle commands wait for room instead.
    let sender = tokio::spawn({
        let tx = tx.clone();
        async move {
            for _ in 0..3 {
                deliver(&tx, Command::Gone { sid }).await;
            }
        }
    });
    let mut received = 0;
    while received < 4 {
        assert!(matches!(rx.recv().await, Some(Command::Gone { .. })));
        received += 1;
    }
    sender.await.unwrap();
    assert!(rx.try_recv().is_err(), "nothing else was queued");
}

/// Phase 8 Task 34: one socket cannot fill the queue every player's lines go through.
#[test]
fn one_socket_cannot_fill_the_chat_queue() {
    let start = Instant::now();
    let intake = Mutex::new(Limiter::new(&INTAKE_RATE, start));
    let admitted = (0..100 * CHAT_QUEUE)
        .filter(|_| admits(&intake, start))
        .count();
    assert_eq!(admitted, 60);
    let second = start + Duration::from_secs(1);
    let admitted = (0..CHAT_QUEUE).filter(|_| admits(&intake, second)).count();
    assert_eq!(admitted, 20);
}

/// Phase 8 Task 34, finding 10: the chat goes on after a command that panicked.
#[test]
fn a_panic_costs_one_command_not_the_chat() {
    let (tx, _rx) = mpsc::channel(1);
    let settings = ChatSettings {
        directory: Arc::new(binding::NoChatDirectory),
        limits: ChatLimits::DEVELOPMENT,
        wire: WireDump::off(),
        reports: Reports::default(),
        auction: AuctionState {
            market: crate::auction::MarketSlot::default(),
            directory: Arc::new(crate::actor::NoActors),
            lookups: Arc::new(std::sync::Mutex::new(
                ro_util::source_limit::SourceRate::new(
                    1,
                    Duration::from_secs(10),
                    ro_util::source_limit::Sources::default(),
                    Instant::now(),
                ),
            )),
            salt: None,
        },
    };
    let mut task = ChatTask::new(settings, tx.downgrade());
    let lines = RepeatedLines::new(REPEATED_LINE_INTERVAL);
    let mut served = 0;
    task.guarded(&lines, |_| panic!("a fault in one command"));
    task.guarded(&lines, |task| {
        task.handle(Command::Resync);
        served += 1;
    });
    assert_eq!(served, 1);
}

fn identity(character: i64, zone_number: i32) -> ChatIdentity {
    ChatIdentity {
        account: character,
        character,
        name: "Ali".to_owned(),
        nation: 1,
        is_gm: false,
        zone_number,
        instance: 1,
        clan_id: -1,
        transfer_to: None,
    }
}

#[tokio::test(start_paused = true)]
async fn a_timed_out_lookup_drops_its_partial_candidates() {
    // Review N-1: one clan candidate answers, the admission ask is held past the timeout.
    let by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>> =
        vec![Box::pin(std::future::ready(Some(identity(7, 7000))))];
    let held: BoxFuture<'static, Option<Vec<ChatIdentity>>> = Box::pin(std::future::pending());
    assert_eq!(
        lookup_candidates(by_clan, held, DIRECTORY_TIMEOUT).await,
        None
    );
    // Within the timeout every candidate counts.
    let by_clan: Vec<BoxFuture<'static, Option<ChatIdentity>>> =
        vec![Box::pin(std::future::ready(Some(identity(7, 7000))))];
    let answered: BoxFuture<'static, Option<Vec<ChatIdentity>>> = Box::pin(async {
        tokio::time::sleep(DIRECTORY_TIMEOUT / 2).await;
        Some(vec![identity(8, 7000)])
    });
    let found = lookup_candidates(by_clan, answered, DIRECTORY_TIMEOUT)
        .await
        .unwrap();
    assert_eq!(
        found,
        vec![
            (identity(7, 7000), BindRule::ClanSocket),
            (identity(8, 7000), BindRule::ZoneAdmission)
        ]
    );
}

/// Two players of one house: one's clan is not known now. The other one must not become the only answer.
#[tokio::test]
async fn an_admission_that_is_not_known_leaves_the_question_open() {
    let by_clan = |character| -> BoxFuture<'static, Option<ChatIdentity>> {
        Box::pin(std::future::ready(Some(identity(character, 7000))))
    };
    let unknown: BoxFuture<'static, Option<Vec<ChatIdentity>>> = Box::pin(std::future::ready(None));
    let found = lookup_candidates(vec![by_clan(8)], unknown, DIRECTORY_TIMEOUT).await;
    assert_eq!(found, None);
    // Vacuum guard: with an answer, also an empty one, it counts.
    let nobody: BoxFuture<'static, Option<Vec<ChatIdentity>>> =
        Box::pin(std::future::ready(Some(Vec::new())));
    let found = lookup_candidates(vec![by_clan(8)], nobody, DIRECTORY_TIMEOUT).await;
    assert_eq!(found, Some(vec![(identity(8, 7000), BindRule::ClanSocket)]));
}

#[test]
fn a_pm_block_is_kept_bounded() {
    let note = |action: Option<&str>| {
        PmBlockNote::of(&PmBlock {
            action: action.map(str::to_owned),
        })
    };
    assert_eq!(note(None), PmBlockNote::Empty);
    assert_eq!(note(Some("unblock")), PmBlockNote::Unblock);
    assert_eq!(note(Some(&"x".repeat(100_000))), PmBlockNote::Other);
}

#[test]
fn the_outgoing_line_takes_the_senders_identity() {
    let sender = ChatIdentity {
        account: 5,
        character: 42,
        name: "Dabrin".to_owned(),
        nation: 2,
        is_gm: true,
        zone_number: 7000,
        instance: 1,
        clan_id: 9,
        transfer_to: None,
    };
    let out = outgoing(&sender, ChatMessage::MESSAGE_TYPE_SAY, "hello", false);
    assert_eq!(
        (
            out.player_id.as_str(),
            out.player_name.as_str(),
            out.player_nation,
            out.channel_id.as_str(),
            out.is_gm,
            out.message_type,
            out.message.as_str(),
            out.address.as_str()
        ),
        ("42", "Dabrin", 2, "0", 1, 1, "hello", "127.0.0.1")
    );
    assert_eq!(
        outgoing(&sender, ChatMessage::MESSAGE_TYPE_GUILD, "x", false).channel_id,
        "9"
    );
}

/// P11-100 (RE 195fdbf56): a nameless line keeps everything of its sender but the name, which the client shows as
/// it is.
#[test]
fn a_nameless_line_goes_out_without_the_senders_name() {
    let sender = ChatIdentity {
        account: 5,
        character: 42,
        name: "Dabrin".to_owned(),
        nation: 2,
        is_gm: false,
        zone_number: 5000,
        instance: 3,
        clan_id: 9,
        transfer_to: None,
    };
    let out = outgoing(&sender, ChatMessage::MESSAGE_TYPE_YELL, "hello", true);
    assert_eq!(out.player_name, "");
    assert_eq!(
        (out.player_id.as_str(), out.message.as_str()),
        ("42", "hello")
    );
    assert_eq!(
        outgoing(&sender, ChatMessage::MESSAGE_TYPE_YELL, "hello", false).player_name,
        "Dabrin",
        "vacuum guard"
    );
}

/// P11-100: in the castle war only the lines of the place go nameless, Say and Yell (`guessed`: the RE names no
/// channel); party, clan, alliance, global lines and whispers keep the name.
#[test]
fn only_the_lines_of_the_place_go_nameless() {
    for (kind, hidden) in [
        (ChatMessage::MESSAGE_TYPE_SAY, true),
        (ChatMessage::MESSAGE_TYPE_YELL, true),
        (ChatMessage::MESSAGE_TYPE_PARTY, false),
        (ChatMessage::MESSAGE_TYPE_GUILD, false),
        (ChatMessage::MESSAGE_TYPE_ALLIANCE, false),
        (ChatMessage::MESSAGE_TYPE_GLOBAL, false),
        (ChatMessage::MESSAGE_TYPE_WHISPER, false),
    ] {
        assert_eq!(hides_the_name(kind), hidden, "{kind}");
    }
}

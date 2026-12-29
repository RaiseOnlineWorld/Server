//! Punishments and chat reports without a database (plan Phase 6 Task 19, `moderation`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_db::{ChatReport, DbError};
use ro_game::moderation::punishment::{Forbidden, Punishments, known_kind};
use ro_game::moderation::report::{
    MAX_BODY_CHARS, MAX_TITLE_CHARS, REPORTS_PER_WINDOW, ReportLimit, ReportRefusal, ReportRequest,
    ReportStore, spawn_reports,
};
use ro_protocol::FString;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_protocol::rpcs::social_system_component_c::ReportPmChatParams;
use ro_util::{AccountId, CharacterId};

const ACCOUNT: PunishmentOwner = PunishmentOwner::Account(AccountId(7));
const CHARACTER: PunishmentOwner = PunishmentOwner::Character(CharacterId(70));
const REPORTER: CharacterId = CharacterId(1);
const OTHER: CharacterId = CharacterId(2);
const GONE: CharacterId = CharacterId(3);

const EVERY_GATE: [Forbidden; 14] = [
    Forbidden::Login,
    Forbidden::Whisper,
    Forbidden::Speech,
    Forbidden::Trade,
    Forbidden::Merchant,
    Forbidden::Party,
    Forbidden::Spin,
    Forbidden::EventGift,
    Forbidden::SoloDungeon,
    Forbidden::GroupDungeon,
    Forbidden::CastleWar,
    Forbidden::TitanWar,
    Forbidden::Sevenfold,
    Forbidden::Warehouse,
];

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(1_800_000_000 + second).unwrap()
}

fn row(owner: PunishmentOwner, kind: Kind, from: i64, until: Option<i64>) -> PunishmentRow {
    PunishmentRow {
        affect_ip: false,
        affect_hardware: false,
        id: 1,
        owner,
        kind: i16::from(u8::from(kind)),
        starts_at: at(from),
        ends_at: until.map(at),
    }
}

/// P9-140 (RE `re-p9-140-punishment-model.md`): `Client_UpdatePunishment` carries the stored row's details: the
/// group, the kind, the times and its `AffectIP` and `AffectHardware`; the parameters, which the client never reads,
/// go empty.
#[test]
fn the_punishment_notice_carries_the_stored_details() {
    use ro_protocol::enums::EPunishmentGroups;
    let zone = ro_game::server_zone::ServerZone::default();
    let plain = Punishments::from_rows(&[row(ACCOUNT, Kind::TradePunishment, 0, Some(600))]);
    let shown = plain.notice(Kind::TradePunishment, at(1), zone).unwrap();
    let details = shown.punishment_details.unwrap();
    assert_eq!(
        (details.affect_ip, details.affect_hardware),
        (false, false),
        "vacuum guard: a plain row"
    );
    let flagged = PunishmentRow {
        affect_ip: true,
        affect_hardware: true,
        ..row(ACCOUNT, Kind::TradePunishment, 0, Some(600))
    };
    let shown = Punishments::from_rows(&[flagged])
        .notice(Kind::TradePunishment, at(1), zone)
        .unwrap();
    assert_eq!(shown.punishment_type, Some(Kind::TradePunishment));
    let details = shown.punishment_details.unwrap();
    assert_eq!(details.punishment_group, EPunishmentGroups::Account);
    assert_eq!(details.punishment_type, Kind::TradePunishment);
    assert_eq!((details.affect_ip, details.affect_hardware), (true, true));
    assert_eq!(
        details.punishment_end_at,
        zone.wire_end(at(600).as_second())
    );
    assert_eq!(details.punishment_parameters, FString::default());
}

/// What a single punishment of `kind` forbids while it holds.
fn forbidden(kind: Kind) -> Vec<Forbidden> {
    let punishments = Punishments::from_rows(&[row(CHARACTER, kind, 0, None)]);
    EVERY_GATE
        .into_iter()
        .filter(|gate| punishments.forbids(*gate, at(0)))
        .collect()
}

#[test]
fn mute_ends_on_time() {
    let muted = Punishments::from_rows(&[row(CHARACTER, Kind::ChatPunishment, 100, Some(160))]);
    for (second, forbids) in [(99, false), (100, true), (159, true), (160, false)] {
        for gate in [Forbidden::Speech, Forbidden::Whisper] {
            assert_eq!(
                muted.forbids(gate, at(second)),
                forbids,
                "{gate:?} {second}"
            );
        }
    }
    // Without an end it never ends, and one that was lifted before its start never begins.
    let forever = Punishments::from_rows(&[row(CHARACTER, Kind::ChatPunishment, 100, None)]);
    assert!(forever.forbids(Forbidden::Speech, at(1_000_000_000)));
    let lifted = Punishments::from_rows(&[row(CHARACTER, Kind::ChatPunishment, 100, Some(100))]);
    assert!(!lifted.forbids(Forbidden::Speech, at(100)));
    // Two that overlap: the later end counts.
    let two = Punishments::from_rows(&[
        row(CHARACTER, Kind::ChatPunishment, 0, Some(10)),
        row(ACCOUNT, Kind::ChatPunishment, 5, Some(20)),
    ]);
    assert!(two.forbids(Forbidden::Speech, at(15)));
    assert!(!two.forbids(Forbidden::Speech, at(20)));
}

#[test]
fn a_mute_covers_the_lines_it_names() {
    assert_eq!(
        forbidden(Kind::ChatPunishment),
        [Forbidden::Whisper, Forbidden::Speech]
    );
    assert_eq!(forbidden(Kind::ChatWhisperPunishment), [Forbidden::Whisper]);
    assert_eq!(
        forbidden(Kind::ChatWithoutWhisperPunishment),
        [Forbidden::Speech]
    );
}

#[test]
fn trade_ban_covers_stall_and_market() {
    assert_eq!(
        forbidden(Kind::TradeAndMerchantPunishment),
        [Forbidden::Trade, Forbidden::Merchant]
    );
    assert_eq!(forbidden(Kind::TradePunishment), [Forbidden::Trade]);
    assert_eq!(forbidden(Kind::MerchantPunishment), [Forbidden::Merchant]);
}

/// `PunishmentWarehouseBlock` (30) closes both banks, the account's and the clan's, and nothing else.
#[test]
fn a_warehouse_block_closes_the_banks() {
    assert_eq!(
        forbidden(Kind::PunishmentWarehouseBlock),
        [Forbidden::Warehouse]
    );
    assert!(!forbidden(Kind::TradeAndMerchantPunishment).contains(&Forbidden::Warehouse));
}

#[test]
fn each_punishment_of_an_event_or_a_dungeon_covers_itself_alone() {
    for (kind, gate) in [
        (Kind::SpinPunishment, Forbidden::Spin),
        (Kind::EarnEventGiftPunishment, Forbidden::EventGift),
        (Kind::PunishmentSoloDungeon, Forbidden::SoloDungeon),
        (Kind::PunishmentGroupDungeon, Forbidden::GroupDungeon),
        (Kind::PunishmentCastleDefenseWar, Forbidden::CastleWar),
        (Kind::PunishmentTitanWar, Forbidden::TitanWar),
        (Kind::PunishmentSevenFold, Forbidden::Sevenfold),
    ] {
        assert_eq!(forbidden(kind), [gate]);
    }
}

#[test]
fn a_ban_and_a_punishment_of_everything_are_two_things() {
    assert_eq!(forbidden(Kind::LoginPunishment), [Forbidden::Login]);
    assert_eq!(
        forbidden(Kind::JoinOrCreatePartyPunishment),
        [Forbidden::Party]
    );
    assert_eq!(forbidden(Kind::PunishmentAll), EVERY_GATE[1..]);
    assert!(forbidden(Kind::FishingPunishment).is_empty());
    let all = Punishments::from_rows(&[row(ACCOUNT, Kind::PunishmentAll, 0, None)]);
    assert!(all.active(Kind::FishingPunishment, at(0)));
}

#[test]
fn an_account_ban_holds_for_every_character() {
    // The reader gives both characters of the account the account's row (`ro-db::moderation_repo`).
    let ban = row(ACCOUNT, Kind::LoginPunishment, 0, None);
    let mute = row(CHARACTER, Kind::ChatPunishment, 0, None);
    let first = Punishments::from_rows(&[ban, mute]);
    let second = Punishments::from_rows(&[ban]);
    for player in [&first, &second] {
        assert!(player.forbids(Forbidden::Login, at(1)));
        assert!(player.rows()[0].of_account);
    }
    assert!(first.forbids(Forbidden::Speech, at(1)));
    assert!(!second.forbids(Forbidden::Speech, at(1)));
}

#[test]
fn unknown_kinds_forbid_nothing() {
    for code in [-1, 0, 31, 32, 255, 256] {
        assert_eq!(known_kind(code), None, "{code}");
    }
    assert_eq!((1..=30).filter_map(known_kind).count(), 30);
    let mut unknown = row(CHARACTER, Kind::ChatPunishment, 0, None);
    unknown.kind = 31;
    assert_eq!(Punishments::from_rows(&[unknown]), Punishments::default());
}

#[test]
fn the_chat_service_gets_every_mute_with_its_times() {
    let punishments = Punishments::from_rows(&[
        row(CHARACTER, Kind::ChatWhisperPunishment, 0, Some(5)),
        row(CHARACTER, Kind::TradePunishment, 0, None),
        row(ACCOUNT, Kind::PunishmentAll, 9, None),
        row(ACCOUNT, Kind::ChatWithoutWhisperPunishment, 1, None),
    ]);
    let mutes: Vec<_> = punishments
        .mutes()
        .map(|p| (p.kind, p.starts_at, p.ends_at))
        .collect();
    assert_eq!(
        mutes,
        [
            (Kind::ChatWhisperPunishment, at(0), Some(at(5))),
            (Kind::PunishmentAll, at(9), None),
            (Kind::ChatWithoutWhisperPunishment, at(1), None),
        ]
    );
}

fn call(name: &str, title: &str, body: &str) -> ReportPmChatParams {
    ReportPmChatParams {
        target_user_name: Some(FString::new(name)),
        log_title: Some(FString::new(title)),
        log_body: Some(FString::new(body)),
    }
}

fn request(reporter: CharacterId, name: &str, second: i64) -> ReportRequest {
    ReportRequest::read(reporter, &call(name, "title", "secret line"), at(second)).unwrap()
}

#[test]
fn a_report_is_read_within_its_limits() {
    let report = ReportRequest::read(REPORTER, &call(" Gone ", "t", "b"), at(3)).unwrap();
    assert_eq!(
        (report.reporter, report.target_name.as_str(), report.at),
        (REPORTER, "Gone", at(3))
    );
    assert_eq!((report.title.as_str(), report.body.as_str()), ("t", "b"));
    // Too long is cut by characters, not bytes.
    let long = ReportRequest::read(
        REPORTER,
        &call("Gone", &"ş".repeat(5_000), &"ğ".repeat(5_000)),
        at(3),
    )
    .unwrap();
    assert_eq!(long.title, "ş".repeat(MAX_TITLE_CHARS));
    assert_eq!(long.body, "ğ".repeat(MAX_BODY_CHARS));
    // What is no report.
    let refused =
        |params: &ReportPmChatParams| ReportRequest::read(REPORTER, params, at(3)).unwrap_err();
    for name in ["", "ab", "a name", "x'; DROP", "n".repeat(21).as_str()] {
        assert_eq!(
            refused(&call(name, "t", "b")),
            ReportRefusal::Name,
            "{name}"
        );
    }
    assert_eq!(refused(&call("Gone", " ", "\n")), ReportRefusal::Empty);
    let mut broken = call("Gone", "t", "b");
    broken.log_body = Some(FString::from_utf16_units(vec![0xd800, 0]));
    assert_eq!(refused(&broken), ReportRefusal::Text);
    let nothing = ReportPmChatParams {
        target_user_name: None,
        log_title: None,
        log_body: None,
    };
    assert_eq!(refused(&nothing), ReportRefusal::Name);
}

#[test]
fn the_text_of_a_report_is_in_no_debug_output() {
    let shown = format!("{:?}", request(REPORTER, "Gone", 0));
    assert!(shown.contains("CharacterId(1)"), "{shown}");
    for hidden in ["Gone", "title", "secret"] {
        assert!(!shown.contains(hidden), "{shown}");
    }
}

#[test]
fn report_flood_is_limited() {
    let mut limit = ReportLimit::default();
    let taken = |limit: &mut ReportLimit, second| limit.take(REPORTER, at(second));
    assert!((0..5).all(|n| taken(&mut limit, n * 10)));
    assert!((41..3_600).step_by(7).all(|n| !taken(&mut limit, n)));
    // Another player has a limit of its own.
    assert!(limit.take(OTHER, at(50)));
    // The oldest leaves the hour: one more, not five, and the refused ones did not push it back.
    assert!(taken(&mut limit, 3_600));
    assert!(!taken(&mut limit, 3_601));
    assert!(taken(&mut limit, 3_610));
    // A clock that goes back opens nothing.
    assert!(!taken(&mut limit, 0));
}

#[test]
fn the_limit_forgets_who_stopped() {
    let mut limit = ReportLimit::default();
    for n in 0..1_000 {
        assert!(limit.take(CharacterId(n), at(0)));
    }
    assert_eq!(limit.len(), 1_000);
    assert!(limit.take(REPORTER, at(3_600)));
    assert_eq!(limit.len(), 1);
}

/// A store in memory: OTHER plays, GONE left the game (only the database knows it).
#[derive(Clone, Default)]
struct Store {
    kept: Arc<Mutex<Vec<ChatReport>>>,
    asked: Arc<Mutex<usize>>,
}

impl ReportStore for Store {
    async fn find_character(&self, name: &str) -> Result<Option<CharacterId>, DbError> {
        *self.asked.lock().unwrap() += 1;
        match name {
            "Reporter" => Ok(Some(REPORTER)),
            "Other" => Ok(Some(OTHER)),
            "Gone" => Ok(Some(GONE)),
            "Broken" => Err(DbError::NoSuchRow("test")),
            _ => Ok(None),
        }
    }

    async fn insert(&self, report: &ChatReport) -> Result<(), DbError> {
        self.kept.lock().unwrap().push(report.clone());
        Ok(())
    }
}

/// Sends `requests` through the task; what it kept, and how often it asked for a name.
async fn sent(requests: Vec<ReportRequest>) -> (Vec<ChatReport>, usize) {
    let store = Store::default();
    let (port, task) = spawn_reports(store.clone());
    for request in requests {
        // The test must not lose one to a full queue.
        while !port.send(request.clone()) {
            tokio::task::yield_now().await;
        }
    }
    drop(port);
    task.await.unwrap();
    let kept = store.kept.lock().unwrap().clone();
    let asked = *store.asked.lock().unwrap();
    (kept, asked)
}

#[tokio::test]
async fn a_report_about_a_player_who_left_is_kept() {
    let (kept, _) = sent(vec![
        request(REPORTER, "Nobody", 0),
        request(REPORTER, "Reporter", 1),
        request(REPORTER, "Broken", 2),
        request(REPORTER, "Gone", 3),
    ])
    .await;
    // A name nobody has, the reporter itself and a failure of the database store nothing and do not
    // stop the next one.
    assert_eq!(
        kept,
        [ChatReport {
            reporter: REPORTER,
            target: GONE,
            title: "title".to_owned(),
            body: "secret line".to_owned(),
            at: at(3),
        }]
    );
}

#[tokio::test]
async fn a_flood_does_not_reach_the_database() {
    let mut requests: Vec<_> = (0..500).map(|n| request(REPORTER, "Other", n)).collect();
    requests.push(request(OTHER, "Gone", 500));
    let (kept, asked) = sent(requests).await;
    assert_eq!(asked, REPORTS_PER_WINDOW + 1);
    let reporters: Vec<_> = kept.iter().map(|r| r.reporter).collect();
    assert_eq!(
        reporters,
        [REPORTER, REPORTER, REPORTER, REPORTER, REPORTER, OTHER]
    );
}

#[tokio::test]
async fn a_full_queue_refuses_without_waiting() {
    // On one thread the task runs only when the test waits: the queue fills.
    let (port, task) = spawn_reports(Store::default());
    let taken = (0..200)
        .filter(|n| port.send(request(REPORTER, "Other", *n)))
        .count();
    assert_eq!(taken, 64);
    task.abort();
}

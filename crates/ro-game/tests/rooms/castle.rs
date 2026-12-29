//! The owner of the castle in the event service (Phase 7 Task 26, the holders of the game state): read from the
//! castle war's row at the boot and told to every channel once, also to one that opens later. Its share of the
//! market's tax (Phase 7 Task 23b, P9-491): heard from the market, written once a minute and at the stop.

use super::*;

use ro_db::{CastleState, OwnerChange, TaxDeposit};
use ro_game::event::castle_war::owner::CastleOwner;
use ro_game::event::castle_war::tax::CollectedTax;
use ro_util::{ClanId, Gold};

const CASTLE: EventId = EventId(-40);
const SECOND_CASTLE: EventId = EventId(-41);

/// A castle war that is switched off: the castle keeps its owner between two wars (`guessed`).
fn war(event: EventId, code: &str) -> EventDefinitionRow {
    EventDefinitionRow {
        is_enabled: false,
        duration_minutes: Some(60),
        configuration: r#"{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 50,
            "maximum_players": 750, "tax_share_percent": 3}"#
            .to_owned(),
        ..definition(event, code, "castle_war")
    }
}

fn castle_content() -> Arc<Content> {
    Arc::new(
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .zone_level(ZoneLevel {
                zone_id: DORION,
                level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
                map_name: None,
                level_selection: LevelSelection::Only,
                is_default: true,
                landing_level_number: None,
                row_status: ValueStatus::Verified,
            })
            .events(EventRows {
                definitions: vec![war(SECOND_CASTLE, "second_castle"), war(CASTLE, "castle")],
                ..EventRows::default()
            })
            .build()
            .unwrap(),
    )
}

fn key(event: EventId, channel_number: i16) -> EventStateKey {
    EventStateKey {
        event,
        zone: Some(DORION),
        channel_number,
    }
}

fn owned(clan: Option<i32>, alliance: Option<i32>) -> CastleState {
    CastleState {
        owner: clan.map(ClanId),
        alliance,
        balance: Gold(0),
    }
}

fn castles_told(queue: &mut mpsc::Receiver<InstanceInput>) -> Vec<CastleOwner> {
    std::iter::from_fn(|| queue.try_recv().ok())
        .filter_map(|input| match input {
            InstanceInput::Event(EventInput::Castle(owner)) => Some(owner),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn the_owner_of_the_castle_reaches_every_channel_once() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), Some(7)));
    let s = scene_of(fixture(), runs, Arc::default(), castle_content()).await;
    let mut first = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    pass().await;
    let owner = CastleOwner {
        clan: Some(ClanId(41)),
        alliance: Some(7),
    };
    assert_eq!(castles_told(&mut first), [owner]);
    pass().await;
    assert_eq!(castles_told(&mut first), [], "told once");
    let mut second = s.f.channel(DORION, 2, DORION_2_ENDPOINT, 10).await;
    pass().await;
    assert_eq!(
        castles_told(&mut second),
        [owner],
        "a later channel learns it too"
    );
}

/// The first war by its number that names an owner counts; a row without an owner and a row of one channel are
/// no owner of the castle.
#[tokio::test(start_paused = true)]
async fn the_first_castle_war_with_an_owner_counts() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(SECOND_CASTLE, 0), owned(None, Some(3)));
    runs.castle_row(key(SECOND_CASTLE, 1), owned(Some(5), None));
    runs.castle_row(key(CASTLE, 0), owned(Some(41), None));
    let s = scene_of(fixture(), runs, Arc::default(), castle_content()).await;
    let mut dorion = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    pass().await;
    assert_eq!(
        castles_told(&mut dorion),
        [CastleOwner {
            clan: Some(ClanId(41)),
            alliance: None,
        }]
    );
}

/// An instance starts with nobody, so a castle without an owner is not told at all.
#[tokio::test(start_paused = true)]
async fn a_castle_without_an_owner_tells_nothing() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(None, None));
    let s = scene_of(fixture(), runs, Arc::default(), castle_content()).await;
    let mut dorion = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    pass().await;
    let told: Vec<InstanceInput> = std::iter::from_fn(|| dorion.try_recv().ok()).collect();
    // Vacuum guard: the service did speak to the channel.
    assert!(!told.is_empty(), "the channel was told something");
    assert!(
        !told
            .iter()
            .any(|input| matches!(input, InstanceInput::Event(EventInput::Castle(_)))),
        "no owner is sent"
    );
}

fn tax(gold: i64) -> CollectedTax {
    CollectedTax::of_committed_sale(Gold(gold)).unwrap()
}

/// What a balance took for `owner`; the war of the test names no cap.
fn deposit(owner: i32, gold: i64) -> (EventStateKey, TaxDeposit) {
    (
        key(CASTLE, 0),
        TaxDeposit {
            owner: ClanId(owner),
            gold: Gold(gold),
            cap: None,
        },
    )
}

/// The service over `runs` with the castles of [`castle_content`], hearing the market's tax.
async fn taxed_scene(runs: Arc<Runs>) -> (Scene, mpsc::UnboundedSender<CollectedTax>) {
    let (taxes, heard) = mpsc::unbounded_channel();
    let s = scene_taxed(
        fixture(),
        runs,
        Arc::default(),
        Arc::default(),
        castle_content(),
        Some(heard),
    )
    .await;
    (s, taxes)
}

/// P9-491 (Phase 7 Task 23b, K229 (3)): the owner of the castle gets 3 % of the tax of the sales, counted in
/// hundredths of a gold and written once a minute in whole gold; what is not whole yet waits for the next minute.
#[tokio::test(start_paused = true)]
async fn the_owner_gets_its_share_of_the_tax_once_a_minute() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), None));
    let (s, taxes) = taxed_scene(Arc::clone(&runs)).await;
    // 3 % of 10 × 333 = 99.9.
    for _ in 0..10 {
        taxes.send(tax(333)).unwrap();
    }
    pass().await;
    assert_eq!(runs.deposits(), [], "not before the minute");
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(runs.deposits(), [deposit(41, 99)]);
    assert_eq!(runs.balance(key(CASTLE, 0)), Some(Gold(99)));
    // The 0.9 left and 3 % of 4 (0.12) make one whole gold the next minute.
    taxes.send(tax(4)).unwrap();
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(runs.deposits(), [deposit(41, 99), deposit(41, 1)]);
    assert_eq!(runs.balance(key(CASTLE, 0)), Some(Gold(100)));
}

/// Without an owner the tax stays destroyed: nothing is written (K229 (3), `TaxLedger::collect`).
#[tokio::test(start_paused = true)]
async fn a_castle_without_an_owner_collects_no_tax() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(None, None));
    let (s, taxes) = taxed_scene(Arc::clone(&runs)).await;
    taxes.send(tax(1_000)).unwrap();
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    // Vacuum guard: the service runs and still hears the market.
    assert!(!taxes.is_closed(), "the service goes on");
    assert_eq!(runs.deposits(), []);
    assert_eq!(runs.balance(key(CASTLE, 0)), Some(Gold(0)));
}

/// The orderly stop writes what was collected before its minute, also what still waits in the channel.
#[tokio::test(start_paused = true)]
async fn the_stop_writes_the_collected_share() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), None));
    let (s, taxes) = taxed_scene(Arc::clone(&runs)).await;
    taxes.send(tax(1_000)).unwrap();
    s.events.shut_down().await;
    assert_eq!(runs.deposits(), [deposit(41, 30)]);
}

/// A write for an owner the castle no longer has writes nothing and its gold is given up (gold may go missing,
/// never appear); the service reads the castle again, and the next share goes to the owner its row names.
#[tokio::test(start_paused = true)]
async fn a_share_for_a_former_owner_is_not_written() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), None));
    let (s, taxes) = taxed_scene(Arc::clone(&runs)).await;
    taxes.send(tax(1_000)).unwrap();
    pass().await;
    let change = OwnerChange {
        from: Some(ClanId(41)),
        to: Some(ClanId(42)),
        alliance: None,
    };
    let changed = runs
        .change_owner(key(CASTLE, 0), 0, &change, Timestamp::UNIX_EPOCH)
        .await
        .unwrap();
    assert!(changed, "vacuum guard: the row names another owner");
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(runs.deposits(), [], "not for the former owner");
    taxes.send(tax(1_000)).unwrap();
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(runs.deposits(), [deposit(42, 30)]);
}

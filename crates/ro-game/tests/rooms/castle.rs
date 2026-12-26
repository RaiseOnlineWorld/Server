//! The owner of the castle in the event service (Phase 7 Task 26, the holders of the game state): read from the
//! castle war's row at the boot and told to every channel once, also to one that opens later.

use super::*;

use ro_db::CastleState;
use ro_game::event::castle_war::owner::CastleOwner;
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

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

/// The service over `runs` with the castles of [`castle_content`], hearing the market's tax and the clans' disbands.
async fn told_scene(
    runs: Arc<Runs>,
) -> (
    Scene,
    mpsc::UnboundedSender<CollectedTax>,
    mpsc::UnboundedSender<ClanId>,
) {
    let (taxes, heard) = mpsc::unbounded_channel();
    let (disbands, disbands_heard) = mpsc::unbounded_channel();
    let s = scene_told(
        fixture(),
        runs,
        Arc::default(),
        Arc::default(),
        castle_content(),
        Some(heard),
        Some(disbands_heard),
    )
    .await;
    (s, taxes, disbands)
}

/// The owner the row of [`CASTLE`] names.
async fn owner_of(runs: &Runs) -> Option<ClanId> {
    runs.castle(key(CASTLE, 0))
        .await
        .unwrap()
        .and_then(|castle| castle.owner)
}

/// K426: the clan that holds the castle is disbanded while no castle war runs: the castle has no owner until the next
/// war. Its row is written without an owner (a restart finds none), every channel hears it, and its share of the tax
/// goes to nobody. Vacuum guards: the disband of another clan changes nothing, and the owner's share was collected
/// before.
#[tokio::test(start_paused = true)]
async fn a_disbanded_owner_leaves_the_castle_without_an_owner() {
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), Some(7)));
    let (s, taxes, disbands) = told_scene(Arc::clone(&runs)).await;
    let mut dorion = s.f.channel(DORION, 1, DORION_ENDPOINT, 10).await;
    pass().await;
    let owner = CastleOwner {
        clan: Some(ClanId(41)),
        alliance: Some(7),
    };
    assert_eq!(castles_told(&mut dorion), [owner]);
    taxes.send(tax(1_000)).unwrap();
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(
        runs.deposits(),
        [deposit(41, 30)],
        "vacuum guard: the owner's share"
    );
    assert_eq!(castles_told(&mut dorion), [], "told once");
    disbands.send(ClanId(99)).unwrap();
    pass().await;
    assert_eq!(castles_told(&mut dorion), [], "another clan's disband");
    assert_eq!(owner_of(&runs).await, Some(ClanId(41)));
    disbands.send(ClanId(41)).unwrap();
    pass().await;
    assert_eq!(owner_of(&runs).await, None, "the row has no owner");
    assert_eq!(castles_told(&mut dorion), [CastleOwner::default()]);
    taxes.send(tax(1_000)).unwrap();
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    assert_eq!(runs.deposits(), [deposit(41, 30)], "no share for anybody");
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

/// K409 (7), PN 10.0.6: the share goes to the balance once a week. The first minute asks for the week of the event zone
/// it is in (Monday 00:00 in Turkey, guessed); a minute of a week asked already asks nothing; a minute of the next
/// week asks again.
#[tokio::test(start_paused = true)]
async fn the_share_is_assigned_once_a_week() {
    use ro_game::world::event::schedule::{EventZone, week_start};

    const WEEK_SECONDS: u64 = 7 * 24 * 3600;
    let turkey = EventZone::parse("Etc/GMT-3").unwrap();
    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(Some(41), None));
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let week_now = || week_start(s.f.clock.unix_millis().div_euclid(1000), turkey).unwrap();
    assert_eq!(
        runs.assigned(),
        [],
        "vacuum guard: not before the first minute"
    );
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    let first = week_now();
    assert_eq!(runs.assigned(), [(key(CASTLE, 0), first)]);
    s.f.clock.advance(Duration::from_secs(61));
    pass().await;
    if week_now() == first {
        assert_eq!(runs.assigned().len(), 1, "the same week asks nothing");
    }
    s.f.clock.advance(Duration::from_secs(WEEK_SECONDS));
    pass().await;
    let assigned = runs.assigned();
    assert_eq!(assigned.last(), Some(&(key(CASTLE, 0), week_now())));
    assert!(week_now() > first, "a later week");
}

/// The castle of [`CASTLE`] owned by `clan` with `balance` gold to take.
fn holding(clan: i32, balance: i64) -> CastleState {
    CastleState {
        balance: Gold(balance),
        ..owned(Some(clan), None)
    }
}

fn ask_window(
    character: i64,
    clan: Option<i32>,
    is_leader: bool,
    request: ro_game::event::castle_war::tax::TaxWindowRequest,
) -> ro_game::event::castle_war::tax::TaxWindowAsk {
    ro_game::event::castle_war::tax::TaxWindowAsk {
        character: CharacterId(character),
        who: ro_game::event::castle_war::tax::Withdrawer {
            clan: clan.map(ClanId),
            is_leader,
        },
        request,
    }
}

/// P11-104 (RE ed81c7d1b, `cdw` `stats` and `history`): the castle tax window shows the owner and the balance the
/// castle's row holds, to anybody who asks; nothing is taken.
#[tokio::test(start_paused = true)]
async fn the_tax_window_shows_the_owner_and_the_balance() {
    use ro_game::event::castle_war::tax::{TaxWindowAnswer, TaxWindowRequest};

    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), holding(41, 500));
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let shown = TaxWindowAnswer {
        owner: Some(ClanId(41)),
        balance: Gold(500),
        refusal: None,
        history: Vec::new(),
    };
    for request in [TaxWindowRequest::Stats, TaxWindowRequest::History] {
        for (clan, is_leader) in [(Some(41), true), (Some(42), false), (None, false)] {
            let answer = s
                .events
                .tax_window(ask_window(7, clan, is_leader, request))
                .await
                .unwrap();
            assert_eq!(answer, shown, "{request:?} {clan:?}");
        }
    }
    assert_eq!(runs.withdrawn(), []);
    assert_eq!(runs.balance(key(CASTLE, 0)), Some(Gold(500)));
}

/// K418 (1), RE 67fa7689b: the history page lists the castle's tax history as the database keeps it (newest first,
/// at most a page); the balance page carries none, and another castle's entries never show.
#[tokio::test(start_paused = true)]
async fn the_history_page_lists_the_castles_movements() {
    use ro_db::{CastleTaxEntry, CastleTaxEntryKind};
    use ro_game::event::castle_war::tax::{HISTORY_PAGE, TaxWindowRequest};

    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), holding(41, 500));
    let entry =
        |kind: CastleTaxEntryKind, gold: i64, name: Option<&str>, second: i64| CastleTaxEntry {
            kind,
            amount: Gold(gold),
            clan: ClanId(41),
            clan_name: "Keepers".to_owned(),
            character_name: name.map(str::to_owned),
            at: Timestamp::from_second(1_767_000_000 + second).unwrap(),
        };
    let taken = entry(CastleTaxEntryKind::Withdrawal, 200, Some("Keeper"), 2);
    let collected = entry(CastleTaxEntryKind::Collection, 700, None, 1);
    runs.tax_entry(key(CASTLE, 0), taken.clone());
    runs.tax_entry(key(CASTLE, 0), collected.clone());
    runs.tax_entry(
        key(SECOND_CASTLE, 0),
        entry(CastleTaxEntryKind::Collection, 9, None, 3),
    );
    for extra in 0..HISTORY_PAGE {
        runs.tax_entry(
            key(CASTLE, 0),
            entry(CastleTaxEntryKind::Collection, 1, None, -extra),
        );
    }
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let history = s
        .events
        .tax_window(ask_window(7, None, false, TaxWindowRequest::History))
        .await
        .unwrap();
    assert_eq!(history.refusal, None);
    assert_eq!(history.balance, Gold(500));
    assert_eq!(
        history.history.len(),
        usize::try_from(HISTORY_PAGE).unwrap(),
        "one page"
    );
    assert_eq!(history.history[..2], [taken, collected]);
    assert!(
        history.history.iter().all(|entry| entry.amount != Gold(9)),
        "only this castle's"
    );
    let stats = s
        .events
        .tax_window(ask_window(7, None, false, TaxWindowRequest::Stats))
        .await
        .unwrap();
    assert_eq!(stats.history, [], "the balance page carries no history");
}

/// P11-104 (`cdw` `manage` `withdraw`; PN 11.0.0: only the clan leader withdraws): only the leader of the owner clan
/// takes gold, at most the balance and more than 0; it goes into the leader's box and the window shows what is left.
#[tokio::test(start_paused = true)]
async fn only_the_owner_clans_leader_takes_the_castle_tax() {
    use ro_game::event::castle_war::tax::{TaxWindowRefusal, TaxWindowRequest, WithdrawalRefusal};

    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), holding(41, 500));
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let take = |gold: i64| TaxWindowRequest::Withdraw(Gold(gold));
    for (clan, is_leader, gold, why) in [
        (Some(41), false, 100, WithdrawalRefusal::NotTheLeader),
        (Some(42), true, 100, WithdrawalRefusal::NotTheOwner),
        (None, false, 100, WithdrawalRefusal::NotTheOwner),
        (Some(41), true, 0, WithdrawalRefusal::Amount),
        (Some(41), true, 501, WithdrawalRefusal::Balance),
    ] {
        let answer = s
            .events
            .tax_window(ask_window(7, clan, is_leader, take(gold)))
            .await
            .unwrap();
        assert_eq!(
            answer.refusal,
            Some(TaxWindowRefusal::Withdrawal(why)),
            "{clan:?} {is_leader} {gold}"
        );
        assert_eq!(answer.balance, Gold(500));
    }
    assert_eq!(runs.withdrawn(), [], "a refusal writes nothing");
    let answer = s
        .events
        .tax_window(ask_window(7, Some(41), true, take(200)))
        .await
        .unwrap();
    assert_eq!(answer.refusal, None);
    assert_eq!(answer.balance, Gold(300));
    assert_eq!(answer.owner, Some(ClanId(41)));
    assert_eq!(
        runs.withdrawn(),
        [(key(CASTLE, 0), ClanId(41), CharacterId(7), Gold(200))]
    );
    assert_eq!(runs.balance(key(CASTLE, 0)), Some(Gold(300)));
}

/// A castle nobody owns: the window shows no balance, and a withdrawal is refused without a write.
#[tokio::test(start_paused = true)]
async fn the_tax_window_of_a_castle_nobody_owns_takes_nothing() {
    use ro_game::event::castle_war::tax::{TaxWindowRefusal, TaxWindowRequest, WithdrawalRefusal};

    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), owned(None, None));
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let stats = s
        .events
        .tax_window(ask_window(7, Some(41), true, TaxWindowRequest::Stats))
        .await
        .unwrap();
    assert_eq!(
        (stats.owner, stats.balance, stats.refusal),
        (None, Gold(0), None)
    );
    let taken = s
        .events
        .tax_window(ask_window(
            7,
            Some(41),
            true,
            TaxWindowRequest::Withdraw(Gold(1)),
        ))
        .await
        .unwrap();
    assert_eq!(
        taken.refusal,
        Some(TaxWindowRefusal::Withdrawal(WithdrawalRefusal::NotTheOwner))
    );
    assert_eq!(runs.withdrawn(), []);
}

/// Review r2-tick-1: any player with a clan socket opens the castle tax window, so its database read runs off the
/// service's loop. While a slow read waits, the service still answers the operator (here: the list of the events), and
/// the window gets its answer once the read comes back.
#[tokio::test(start_paused = true)]
async fn a_slow_tax_window_read_does_not_hold_the_event_service() {
    use ro_game::event::castle_war::tax::TaxWindowRequest;

    let runs = Arc::new(Runs::default());
    runs.castle_row(key(CASTLE, 0), holding(41, 500));
    let (s, _taxes) = taxed_scene(Arc::clone(&runs)).await;
    let gate = Arc::new(tokio::sync::Semaphore::new(0));
    *runs.castle_gate.lock().unwrap() = Some(Arc::clone(&gate));
    let events = s.events.clone();
    let window = tokio::spawn(async move {
        events
            .tax_window(ask_window(7, None, false, TaxWindowRequest::Stats))
            .await
    });
    pass().await;
    assert!(!window.is_finished(), "vacuum guard: the read waits");
    let listed = tokio::time::timeout(Duration::from_secs(5), s.events.list()).await;
    assert!(
        listed.is_ok_and(|answer| answer.is_ok()),
        "the service answers while the read waits"
    );
    gate.add_permits(1);
    let answer = window.await.unwrap().unwrap();
    assert_eq!(
        (answer.owner, answer.balance),
        (Some(ClanId(41)), Gold(500))
    );
}

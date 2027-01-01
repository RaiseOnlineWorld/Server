//! The lucky draw in the event service (Phase 7 Task 30a): a round per occurrence, a ticket is what the database
//! holds, and every ticket is drawn or paid back, also over a restart. The test plays the instance and its item
//! transaction.

use super::*;

use ro_content::event::definition::EventModuleKind;
use ro_content::lucky_draw::{
    COIN_ITEM, EntryChoice, LuckyDrawCostRow, LuckyDrawId, LuckyDrawRewardRow, LuckyDrawRow,
    LuckyDrawTable,
};
use ro_db::{BoxLine, FinishRound, LuckyResult, StoredRound, TicketRow};
use ro_game::event::kill_coin::lucky_draw_runs;
use ro_game::event::message::{LuckyInput, LuckyPayment, StatusLine};
use ro_game::event::notice::status_map;
use ro_game::world::event::lucky_ledger::LuckyLedger;
use ro_protocol::enums::LuckyDrawResultType;
use ro_util::ItemId;

const PRICE: i64 = 500;
const PRIZE: i32 = 9_000;
const DRAW: i32 = 4;
const HOUR: Duration = Duration::from_secs(3_600);

/// One draw for the operator: 500 gold a ticket, one prize, at least two players, an hour.
pub(super) fn draws() -> LuckyDrawTable {
    let draw = LuckyDrawId(DRAW);
    LuckyDrawTable::new(
        vec![LuckyDrawRow {
            draw,
            title: "Draw".to_owned(),
            schedule_number: None,
            ticket_cooldown_seconds: 10,
            minimum_participants: 2,
            maximum_participants: 10,
            maximum_tickets_per_player: 5,
            duration_minutes: 60,
            is_enabled: true,
        }],
        &[LuckyDrawCostRow {
            draw,
            line_number: 1,
            item: COIN_ITEM,
            item_count: PRICE,
        }],
        &[LuckyDrawRewardRow {
            draw,
            group_number: 1,
            line_number: 1,
            item: COIN_ITEM,
            item_count: PRIZE,
        }],
        |_| true,
    )
    .unwrap()
}

#[derive(Default)]
struct StoredRow {
    is_closed: bool,
    is_stopped: bool,
    finish: Option<FinishRound>,
    tickets: BTreeMap<CharacterId, i16>,
}

/// The rounds with the rules of the tables.
#[derive(Default)]
pub(super) struct Rounds(Mutex<BTreeMap<EventRunId, StoredRow>>);

impl Rounds {
    fn change<T>(&self, run: EventRunId, change: impl FnOnce(&mut StoredRow) -> T) -> T {
        change(self.0.lock().unwrap().entry(run).or_default())
    }

    /// What the item transaction does: `false` = no ticket is sold any more.
    fn pay(&self, payment: &LuckyPayment) -> bool {
        let tickets = i16::try_from(payment.hold.bought.get() + payment.hold.free).unwrap();
        self.change(payment.run, |row| {
            if row.is_closed {
                return false;
            }
            *row.tickets.entry(payment.hold.character).or_default() += tickets;
            true
        })
    }

    fn finished(&self, run: EventRunId) -> Option<FinishRound> {
        self.change(run, |row| row.finish.clone())
    }
}

impl LuckyLedger for Rounds {
    fn open_round(&self, run: EventRunId, draw: i32) -> RunFuture<'_, Result<(), DbError>> {
        assert_eq!(draw, DRAW);
        self.change(run, |_| ());
        ready(Ok(()))
    }

    fn round(&self, run: EventRunId) -> RunFuture<'_, Result<Option<StoredRound>, DbError>> {
        let rows = self.0.lock().unwrap();
        ready(Ok(rows.get(&run).map(|row| StoredRound {
            draw: DRAW,
            is_closed: row.is_closed,
            is_stopped: row.is_stopped,
            is_finished: row.finish.is_some(),
        })))
    }

    fn close_sales(&self, run: EventRunId, _at: Timestamp) -> RunFuture<'_, Result<(), DbError>> {
        self.change(run, |row| row.is_closed = true);
        ready(Ok(()))
    }

    fn tickets(&self, run: EventRunId) -> RunFuture<'_, Result<Vec<TicketRow>, DbError>> {
        let rows = self.change(run, |row| {
            row.tickets
                .iter()
                .map(|(character, tickets)| TicketRow {
                    character: *character,
                    tickets: *tickets,
                    gold: PRICE * i64::from(*tickets),
                    items: BTreeMap::new(),
                })
                .collect()
        });
        ready(Ok(rows))
    }

    fn tickets_of(
        &self,
        run: EventRunId,
        character: CharacterId,
    ) -> RunFuture<'_, Result<Option<i16>, DbError>> {
        ready(Ok(
            self.change(run, |row| row.tickets.get(&character).copied())
        ))
    }

    fn finish<'a>(&'a self, finish: &'a FinishRound) -> RunFuture<'a, Result<bool, DbError>> {
        let is_new = self.change(finish.run, |row| {
            assert!(row.is_closed, "the tickets were read while they were sold");
            let is_new = row.finish.is_none();
            row.finish.get_or_insert_with(|| finish.clone());
            is_new
        });
        ready(Ok(is_new))
    }
}

/// What the instance was told of the draw since the last look.
fn heard(queue: &mut mpsc::Receiver<InstanceInput>) -> Vec<LuckyInput> {
    let mut heard = Vec::new();
    while let Ok(input) = queue.try_recv() {
        if let InstanceInput::Event(EventInput::Lucky(input)) = input {
            heard.push(input);
        }
    }
    heard
}

fn result(player: &Player, code: LuckyDrawResultType, tickets: Option<u32>) -> LuckyInput {
    LuckyInput::Result {
        character: player.character,
        code: Some(code),
        tickets,
    }
}

impl Scene {
    fn asks_for_a_ticket(&self, player: &Player, has_free_ticket: bool) {
        // The draw has one entry option, the gold: a join that names none pays with it.
        self.hall.says(EventReport::LuckyJoin {
            by: player.character,
            has_free_ticket,
            choice: None,
        });
    }

    /// The seat the service holds for `player`.
    async fn seat(
        &self,
        queue: &mut mpsc::Receiver<InstanceInput>,
        player: &Player,
        has_free_ticket: bool,
    ) -> LuckyPayment {
        self.asks_for_a_ticket(player, has_free_ticket);
        pass().await;
        let heard = heard(queue);
        let [LuckyInput::Pay(payment)] = &heard[..] else {
            panic!("{heard:?}")
        };
        payment.as_ref().clone()
    }

    fn says_paid(&self, payment: &LuckyPayment, refused: Option<LuckyDrawResultType>) {
        self.hall.says(EventReport::LuckyPaid {
            run: payment.run,
            hold: payment.hold.id,
            character: payment.hold.character,
            refused,
        });
    }

    async fn buys(&self, queue: &mut mpsc::Receiver<InstanceInput>, player: &Player) -> EventRunId {
        let payment = self.seat(queue, player, false).await;
        assert!(self.rounds.pay(&payment));
        self.says_paid(&payment, None);
        pass().await;
        assert_eq!(
            heard(queue),
            [result(player, LuckyDrawResultType::Success, Some(1))]
        );
        payment.run
    }
}

/// What each player gets, by player.
fn gold_of(finish: &FinishRound) -> BTreeMap<CharacterId, i64> {
    finish
        .payouts
        .iter()
        .map(|(character, lines)| {
            // K409 (9): the box entries of the round.
            let [line] = &lines[..] else {
                panic!("{lines:?}")
            };
            let BoxLine::Gold(gold) = line else {
                panic!("{line:?}")
            };
            (*character, *gold)
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_ticket_is_what_the_database_holds() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    pass().await;
    s.asks_for_a_ticket(&ali, false);
    pass().await;
    assert_eq!(
        heard(&mut dorion),
        [result(&ali, LuckyDrawResultType::EventNotActive, None)]
    );
    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;

    let payment = s.seat(&mut dorion, &ali, true).await;
    assert_eq!(
        (payment.hold.bought.get(), payment.hold.free),
        (1, 1),
        "the title gives one more"
    );
    assert_eq!(payment.hold.price.gold, PRICE);
    assert!(s.rounds.pay(&payment));
    s.says_paid(&payment, None);
    pass().await;
    assert_eq!(
        heard(&mut dorion),
        [result(&ali, LuckyDrawResultType::Success, Some(2))]
    );
    s.asks_for_a_ticket(&ali, false);
    pass().await;
    assert_eq!(
        heard(&mut dorion),
        [result(
            &ali,
            LuckyDrawResultType::InvalidRegisterCooldown,
            None
        )]
    );

    // A refused payment takes nothing and leaves nothing.
    let payment = s.seat(&mut dorion, &kaan, false).await;
    s.says_paid(&payment, Some(LuckyDrawResultType::NotEnoughCoins));
    pass().await;
    assert_eq!(
        heard(&mut dorion),
        [result(&kaan, LuckyDrawResultType::NotEnoughCoins, None)]
    );

    // An instance that paid and never answered: the database is asked once the seat is overdue.
    s.f.clock.advance(Duration::from_secs(10));
    let payment = s.seat(&mut dorion, &kaan, false).await;
    assert!(s.rounds.pay(&payment));
    s.f.clock.advance(Duration::from_secs(10));
    pass().await;
    assert_eq!(
        heard(&mut dorion),
        [result(&kaan, LuckyDrawResultType::Success, Some(1))]
    );
}

/// The status lines the instance was told last since the last look; `None` = none came.
fn last_status(queue: &mut mpsc::Receiver<InstanceInput>) -> Option<Arc<Vec<StatusLine>>> {
    let mut last = None;
    while let Ok(input) = queue.try_recv() {
        if let InstanceInput::Event(EventInput::Status(lines)) = input {
            last = Some(lines);
        }
    }
    last
}

/// The user's report of 2026-12-30: a running lucky draw showed in the client as an event to join. The official map of
/// the running events (`ClientRecvEventStatusMap`, recording of 2026-12-25 at 16:02 UTC, inside the draw's 16:00 to
/// 21:00 UTC) names only the Snowball War, and no `event_notify` names a draw: the draw is joined in its own window
/// (the clan socket's `lucky`, RE E8). Its line still reaches the instances, unlisted, for the Kill Coin.
#[tokio::test(start_paused = true)]
async fn a_running_draw_is_not_in_the_clients_map_of_running_events() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;
    let lines = last_status(&mut dorion).expect("the instance hears the running events");
    let [line] = &lines[..] else {
        panic!("{lines:?}")
    };
    let now = s.f.clock.now();
    assert_eq!(
        (line.event, line.module),
        (LUCKY, EventModuleKind::LuckyDraw),
        "vacuum guard: the draw runs"
    );
    assert!(
        lucky_draw_runs(&lines, now),
        "the Kill Coin still sees the draw"
    );
    assert!(!line.is_listed, "the draw is not a listed event");
    let map = status_map(&lines, DORION, now);
    assert_eq!(
        map.client_events_status.unwrap_or_default().len(),
        0,
        "the client's map names no draw"
    );
}

/// RE E8, K410 (5): the join names the entry option it pays with. The draw's own option (its gold, at its price) holds
/// a seat that pays with it; an option the draw does not list is refused before any seat, so no wait starts either.
#[tokio::test(start_paused = true)]
async fn a_join_pays_with_the_option_it_names_and_an_unlisted_one_is_refused() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;
    let named = |item, quantity| {
        Some(EntryChoice {
            item: ItemId(item),
            quantity,
        })
    };
    for choice in [named(508_210_007, 50), named(COIN_ITEM.0, PRICE + 1)] {
        s.hall.says(EventReport::LuckyJoin {
            by: ali.character,
            has_free_ticket: false,
            choice,
        });
        pass().await;
        assert_eq!(
            heard(&mut dorion),
            [result(&ali, LuckyDrawResultType::InvalidItem, None)],
            "{choice:?}"
        );
    }
    s.hall.says(EventReport::LuckyJoin {
        by: ali.character,
        has_free_ticket: false,
        choice: named(COIN_ITEM.0, PRICE),
    });
    pass().await;
    let heard = heard(&mut dorion);
    let [LuckyInput::Pay(payment)] = &heard[..] else {
        panic!("{heard:?}")
    };
    assert_eq!(payment.option, COIN_ITEM, "the gold pays");
}

#[tokio::test(start_paused = true)]
async fn the_end_draws_among_the_stored_tickets() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let (ali, kaan) = (s.ready("Ali").await, s.ready("Kaan").await);
    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;
    let run = s.buys(&mut dorion, &ali).await;
    s.buys(&mut dorion, &kaan).await;
    assert_eq!(s.rounds.finished(run), None, "vacuum guard");
    s.f.clock.advance(HOUR);
    pass().await;
    let finish = s.rounds.finished(run).unwrap();
    let LuckyResult::Drawn { winners, .. } = &finish.result else {
        panic!("{:?}", finish.result)
    };
    let [(winner, 1)] = winners[..] else {
        panic!("{winners:?}")
    };
    assert!([ali.character, kaan.character].contains(&winner));
    assert_eq!(gold_of(&finish), [(winner, i64::from(PRIZE))].into());
    assert_eq!(s.runs.ends(), [(LUCKY, Some(EndReason::Completed))]);
    // Everybody's count is gone.
    let none_left = |player: &Player| LuckyInput::Result {
        character: player.character,
        code: None,
        tickets: Some(0),
    };
    let heard = heard(&mut dorion);
    assert!(heard.contains(&none_left(&ali)) && heard.contains(&none_left(&kaan)));
}

#[tokio::test(start_paused = true)]
async fn a_stopped_round_and_one_with_too_few_players_pay_back() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;
    let run = s.buys(&mut dorion, &ali).await;
    s.events.stop(&run.0.to_string()).await.unwrap();
    pass().await;
    let finish = s.rounds.finished(run).unwrap();
    assert_eq!(finish.result, LuckyResult::Stopped);
    assert_eq!(gold_of(&finish), [(ali.character, PRICE)].into());
    heard(&mut dorion);

    s.events.start("lucky_draw", "tester").await.unwrap();
    pass().await;
    let next = s.buys(&mut dorion, &ali).await;
    assert_ne!(next, run);
    s.f.clock.advance(HOUR);
    pass().await;
    let finish = s.rounds.finished(next).unwrap();
    assert_eq!(finish.result, LuckyResult::TooFewPlayers);
    assert_eq!(gold_of(&finish), [(ali.character, PRICE)].into());
    assert_eq!(
        s.runs.ends(),
        [
            (LUCKY, Some(EndReason::Stopped)),
            (LUCKY, Some(EndReason::Completed))
        ]
    );
}

/// A round the last run of the server left: its end lies `ends_in` seconds ahead.
fn left_round(
    runs: &Runs,
    ends_in: i64,
    change: impl FnOnce(&mut StoredRow),
) -> (EventRunId, Arc<Rounds>) {
    let now = Timestamp::from_millisecond(START_MILLIS).unwrap();
    let ends_at = now
        .checked_add(jiff::SignedDuration::from_secs(ends_in))
        .unwrap();
    let run = runs.row(LUCKY, None, Some(ends_at));
    let rounds = Arc::new(Rounds::default());
    rounds.change(run, |row| {
        row.tickets = [(CharacterId(901), 1), (CharacterId(902), 3)].into();
        change(row);
    });
    (run, rounds)
}

#[tokio::test(start_paused = true)]
async fn the_boot_draws_a_round_whose_time_is_over_and_goes_on_with_the_others() {
    let runs = Arc::new(Runs::default());
    let (run, rounds) = left_round(&runs, -60, |_| {});
    let s = scene_with(fixture(), runs, rounds).await;
    let finish = s.rounds.finished(run).unwrap();
    assert!(matches!(finish.result, LuckyResult::Drawn { .. }));
    assert_eq!(s.runs.ends(), [(LUCKY, Some(EndReason::ServerStop))]);

    // Ten minutes are left: the tickets count on.
    let runs = Arc::new(Runs::default());
    let (run, rounds) = left_round(&runs, 600, |_| {});
    let s = scene_with(fixture(), runs, rounds).await;
    let mut dorion = s.dorion().await;
    let ali = s.ready("Ali").await;
    pass().await;
    assert_eq!(s.rounds.finished(run), None);
    assert_eq!(s.buys(&mut dorion, &ali).await, run);
    s.f.clock.advance(Duration::from_secs(600));
    pass().await;
    let finish = s.rounds.finished(run).unwrap();
    assert!(matches!(finish.result, LuckyResult::Drawn { .. }));
}

/// The server ended between the stop of an operator and the refund.
#[tokio::test(start_paused = true)]
async fn a_round_that_was_stopped_is_paid_back_after_the_restart() {
    for ends_in in [600, -60] {
        let runs = Arc::new(Runs::default());
        let (run, rounds) = left_round(&runs, ends_in, |row| {
            row.is_closed = true;
            row.is_stopped = true;
        });
        let s = scene_with(fixture(), runs, rounds).await;
        let finish = s.rounds.finished(run).unwrap();
        assert_eq!(finish.result, LuckyResult::Stopped, "{ends_in}");
        assert_eq!(
            gold_of(&finish),
            [(CharacterId(901), PRICE), (CharacterId(902), 3 * PRICE)].into()
        );
    }
}

/// The event was switched off while the server was down: the tickets are paid, so they are paid back, once.
#[tokio::test(start_paused = true)]
async fn the_round_of_an_event_that_is_off_now_is_paid_back_once() {
    for ends_in in [600, -60] {
        let runs = Arc::new(Runs::default());
        let (run, rounds) = left_round(&runs, ends_in, |_| {});
        let off = content_with(false);
        let s = scene_of(fixture(), runs.clone(), rounds.clone(), off.clone()).await;
        let finish = s.rounds.finished(run).unwrap();
        assert_eq!(finish.result, LuckyResult::Stopped, "{ends_in}");
        assert_eq!(
            gold_of(&finish),
            [(CharacterId(901), PRICE), (CharacterId(902), 3 * PRICE)].into()
        );
        let ends = [(LUCKY, Some(EndReason::ServerStop))];
        assert_eq!(s.runs.ends(), ends);
        // The next boot finds nothing to pay.
        let s = scene_of(fixture(), runs, rounds, off).await;
        assert_eq!(s.rounds.finished(run).unwrap(), finish);
        assert_eq!(s.runs.ends(), ends);
    }
}

/// A round that was drawn, but whose occurrence was not closed: nothing is drawn or paid again.
#[tokio::test(start_paused = true)]
async fn a_restart_after_the_draw_does_not_draw_again() {
    let runs = Arc::new(Runs::default());
    let (run, rounds) = left_round(&runs, -60, |row| {
        row.is_closed = true;
        row.finish = Some(FinishRound {
            run: EventRunId(1),
            result: LuckyResult::TooFewPlayers,
            payouts: Vec::new(),
            at: Timestamp::UNIX_EPOCH,
        });
    });
    let s = scene_with(fixture(), runs, rounds).await;
    let finish = s.rounds.finished(run).unwrap();
    assert_eq!(finish.at, Timestamp::UNIX_EPOCH, "the first result stands");
    assert_eq!(s.runs.ends(), [(LUCKY, Some(EndReason::ServerStop))]);
}

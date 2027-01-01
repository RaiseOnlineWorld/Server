#![allow(clippy::unwrap_used, clippy::panic)]

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::ValueStatus;
use ro_content::event::config::EventConfig;
use ro_content::event::schedule::{MissedStart, ScheduleKind};

use super::*;

const MINUTE: i64 = 60;
const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;
/// Tuesday 2026-12-22 14:00 in Turkey.
const START: i64 = 1_797_937_200;
const WAR: EventId = EventId(-6);
const OTHER_WAR: EventId = EventId(-7);
const BOSS: EventId = EventId(-1);
const BONUS: EventId = EventId(-8);

/// One channel of a zone.
fn channel(zone: i32, number: i16) -> RunScope {
    RunScope::stored(Some(ZoneId(zone)), Some(number))
}

/// An event; its module's settings are not read by the director.
fn event(
    id: EventId,
    module: EventModuleKind,
    run_mode: RunMode,
    minutes: Option<u32>,
) -> EventDefinition {
    EventDefinition {
        id,
        code: format!("event_{}", id.0.unsigned_abs()),
        name: "An event".to_owned(),
        module,
        room_type: None,
        zone: Some(ZoneId(6000)),
        level_path: None,
        run_mode,
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: minutes,
        preparation_minutes: None,
        pause_minutes: None,
        winning_score: None,
        priority: 0,
        exclusive_group: None,
        rule_override: BTreeMap::new(),
        config: EventConfig::BossTime,
        is_enabled: true,
        row_status: ValueStatus::Guessed,
        plain_settings: Default::default(),
    }
}

fn war(id: EventId) -> EventDefinition {
    event(id, EventModuleKind::TeamWar, RunMode::Instance, Some(20))
}

fn boss() -> EventDefinition {
    event(BOSS, EventModuleKind::BossTime, RunMode::Attach, None)
}

fn bonus() -> EventDefinition {
    event(
        BONUS,
        EventModuleKind::Sevenfold,
        RunMode::Attach,
        Some(120),
    )
}

fn daily(event: EventId, number: i16, hour: u16) -> EventSchedule {
    EventSchedule {
        event,
        number,
        kind: ScheduleKind::Daily {
            start_minute: hour * 60,
        },
        random_delay_maximum_minutes: 0,
        duration_minutes: None,
        valid_from_seconds: None,
        valid_until_seconds: None,
        registration_lead_minutes: None,
        announcement_minutes: None,
        zone: None,
        channel_scope: ChannelScope::All,
        missed_start: MissedStart::Skip,
        is_enabled: true,
        calendar_event_key: None,
        row_status: ValueStatus::Guessed,
    }
}

/// The registration lead these tests were written with: ten minutes, so that the registration opens with the
/// first notice. The seeded lead is K409 (10)'s four (`the_seeded_registration_opens_four_minutes_ahead`).
const TEST_LEAD_MINUTES: i64 = 10;

/// The seeded rules with the test's registration lead.
fn rules() -> DirectorRules {
    DirectorRules::of(&ro_content::EventSettings::seeded().with(
        ro_content::EventSettingKey::EventRegistrationLeadMinutes,
        TEST_LEAD_MINUTES,
    ))
}

/// K409 (10): without a lead of its own a schedule opens its registration four minutes before the start.
#[test]
fn the_seeded_registration_opens_four_minutes_ahead() {
    assert_eq!(DirectorRules::default().registration_lead_minutes, 4);
    let (mut stand, booted) = Stand::after_stop_with(
        START - HOUR,
        &[war(WAR)],
        &[daily(WAR, 1, 14)],
        &[],
        DirectorRules::default(),
    );
    assert_eq!(booted, []);
    let opened = |actions: &[DirectorAction]| {
        actions.iter().any(|action| {
            matches!(
                action,
                DirectorAction::RegistrationOpened {
                    starts_in_seconds: 240,
                    ..
                }
            )
        })
    };
    let early = stand.pass(56 * MINUTE - 1);
    assert!(!opened(&early), "{early:?}");
    let actions = stand.pass(1);
    assert!(opened(&actions), "{actions:?}");
}

/// A director with both clocks in the test's hand.
struct Stand {
    director: Director,
    now: Moment,
    rng: StdRng,
}

impl Stand {
    /// Booted at `wall_seconds` with nothing stored.
    fn at(wall_seconds: i64, events: &[EventDefinition], schedules: &[EventSchedule]) -> Self {
        let (stand, actions) = Self::after_stop(wall_seconds, events, schedules, &[]);
        assert_eq!(actions, []);
        stand
    }

    fn after_stop(
        wall_seconds: i64,
        events: &[EventDefinition],
        schedules: &[EventSchedule],
        stored: &[StoredRun],
    ) -> (Self, Vec<DirectorAction>) {
        Self::after_stop_with(wall_seconds, events, schedules, stored, rules())
    }

    /// [`Self::after_stop`] with other rules.
    fn after_stop_with(
        wall_seconds: i64,
        events: &[EventDefinition],
        schedules: &[EventSchedule],
        stored: &[StoredRun],
        rules: DirectorRules,
    ) -> (Self, Vec<DirectorAction>) {
        let zone = EventZone::parse("Etc/GMT-3").unwrap();
        let mut stand = Self {
            director: Director::new(events, schedules, zone, rules),
            now: Moment {
                wall_seconds,
                monotonic: Instant::now(),
            },
            rng: StdRng::seed_from_u64(5),
        };
        let actions = stand
            .director
            .boot(stored, &BTreeMap::new(), stand.now, &mut stand.rng);
        (stand, actions)
    }

    /// Both clocks go on by `seconds`, then the director looks.
    fn pass(&mut self, seconds: i64) -> Vec<DirectorAction> {
        self.now.wall_seconds += seconds;
        self.now.monotonic += Duration::from_secs(u64::try_from(seconds).unwrap());
        self.look()
    }

    /// Only the wall clock moves.
    fn set_wall(&mut self, wall_seconds: i64) -> Vec<DirectorAction> {
        self.now.wall_seconds = wall_seconds;
        self.look()
    }

    fn look(&mut self) -> Vec<DirectorAction> {
        self.director.tick(self.now, &mut self.rng)
    }

    /// Lets the single run in `actions` begin.
    fn open(&mut self, actions: &[DirectorAction]) -> RunTicket {
        let ticket = opening(actions);
        let answer = self.director.opened(ticket, OpenAnswer::Opened);
        assert!(matches!(
            answer.as_slice(),
            [DirectorAction::RunStarted { .. }]
        ));
        ticket
    }
}

/// K409 (10): the seeded settings open a registration 4 minutes before the start.
#[test]
fn registration_follows_the_seed() {
    assert_eq!(DirectorRules::default().registration_lead_minutes, 4);
}

fn opening(actions: &[DirectorAction]) -> RunTicket {
    match actions {
        [DirectorAction::OpenRun { ticket, .. }] => *ticket,
        other => panic!("one run to open, not {other:?}"),
    }
}

/// The occurrence under which the only stored run goes on.
fn resumed(actions: &[DirectorAction], stored: i64) -> RunTicket {
    match actions {
        [DirectorAction::ResumeRun { run_id, ticket, .. }] if *run_id == stored => *ticket,
        other => panic!("one run that goes on, not {other:?}"),
    }
}

fn is_end(actions: &[DirectorAction], of: RunTicket, why: EndCause) -> bool {
    matches!(actions, [DirectorAction::EndRun { ticket, cause, .. }] if *ticket == of && *cause == why)
}

fn refusal(actions: &[DirectorAction]) -> Option<StartRefusal> {
    match actions {
        [DirectorAction::NotStarted { why, .. }] => *why,
        other => panic!("one start that does not take place, not {other:?}"),
    }
}

#[test]
fn a_war_is_announced_opened_and_ended_at_its_times() {
    let mut stand = Stand::at(START - HOUR, &[war(WAR)], &[daily(WAR, 1, 14)]);
    assert_eq!(stand.pass(50 * MINUTE - 1), []);
    let actions = stand.pass(1);
    let ticket = match actions.as_slice() {
        [
            DirectorAction::RegistrationOpened {
                ticket,
                event: WAR,
                starts_in_seconds: 600,
            },
            DirectorAction::Notice {
                minutes_left: 10, ..
            },
        ] => *ticket,
        other => panic!("{other:?}"),
    };
    assert_eq!(stand.pass(5 * MINUTE - 1), []);
    assert_eq!(
        stand.pass(1),
        [DirectorAction::Notice {
            ticket,
            event: WAR,
            minutes_left: 5
        }]
    );
    assert_eq!(stand.pass(4 * MINUTE).len(), 1);
    let actions = stand.pass(MINUTE);
    assert_eq!(
        actions,
        [DirectorAction::OpenRun {
            ticket,
            event: WAR,
            origin: RunOrigin::Schedule {
                number: 1,
                planned_at: START
            },
            scope: RunScope {
                zone: Some(ZoneId(6000)),
                channels: ChannelScope::All
            },
            exclusive_group: None,
            seconds: Some(20 * MINUTE),
        }]
    );
    // Not listed before its row stands.
    assert_eq!(stand.director.status(stand.now.monotonic), []);
    stand.open(&actions);
    stand.pass(5 * MINUTE);
    assert_eq!(
        stand.director.status(stand.now.monotonic),
        [EventStatus {
            event: WAR,
            seconds_left: Some(900)
        }]
    );
    assert!(is_end(
        &stand.pass(15 * MINUTE),
        ticket,
        EndCause::Completed
    ));
    assert_eq!(stand.look(), []);
    assert_eq!(stand.director.status(stand.now.monotonic), []);
    assert!(stand.director.closed(ticket));
    assert!(!stand.director.closed(ticket));
}

#[test]
fn a_boot_inside_the_registration_opens_it_with_the_time_that_is_left() {
    let (_, actions) =
        Stand::after_stop(START - 4 * MINUTE, &[war(WAR)], &[daily(WAR, 1, 14)], &[]);
    // The notices of ten and five minutes are past; none is given late.
    assert!(
        matches!(
            actions.as_slice(),
            [DirectorAction::RegistrationOpened {
                starts_in_seconds: 240,
                ..
            }]
        ),
        "{actions:?}"
    );
}

#[test]
fn a_start_missed_while_the_server_was_down_follows_its_rule() {
    let boot = |missed_start, late: i64| {
        let mut schedule = daily(BONUS, 1, 14);
        schedule.missed_start = missed_start;
        Stand::after_stop(START + late, &[bonus()], &[schedule], &[]).1
    };
    assert_eq!(boot(MissedStart::Skip, 1), []);
    assert_eq!(boot(MissedStart::RunLate, 2 * HOUR), []);
    let seconds = |actions: Vec<DirectorAction>| match actions.as_slice() {
        [
            DirectorAction::OpenRun {
                seconds, origin, ..
            },
        ] => {
            assert_eq!(
                *origin,
                RunOrigin::Schedule {
                    number: 1,
                    planned_at: START
                }
            );
            *seconds
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(
        seconds(boot(MissedStart::RunLate, 30 * MINUTE)),
        Some(90 * MINUTE)
    );
    let within = MissedStart::RunIfWithin { minutes: 59 };
    assert_eq!(seconds(boot(within, 59 * MINUTE)), Some(2 * HOUR));
    assert_eq!(boot(within, 60 * MINUTE), []);
}

#[test]
fn a_missed_war_gets_its_registration_first() {
    let mut schedule = daily(WAR, 1, 14);
    schedule.missed_start = MissedStart::RunIfWithin { minutes: 30 };
    let (mut stand, actions) = Stand::after_stop(
        START + 5 * MINUTE,
        &[war(WAR)],
        std::slice::from_ref(&schedule),
        &[],
    );
    assert!(matches!(
        actions.as_slice(),
        [
            DirectorAction::RegistrationOpened {
                starts_in_seconds: 600,
                ..
            },
            DirectorAction::Notice {
                minutes_left: 10,
                ..
            }
        ]
    ));
    stand.pass(9 * MINUTE);
    opening(&stand.pass(MINUTE));
    // Too late together with the registration.
    let (_, actions) = Stand::after_stop(START + 21 * MINUTE, &[war(WAR)], &[schedule], &[]);
    assert_eq!(actions, []);
}

#[test]
fn restart_does_not_repeat_an_occurrence() {
    let mut schedule = daily(BONUS, 1, 14);
    schedule.missed_start = MissedStart::RunLate;
    let (mut stand, actions) = Stand::after_stop(START + 30 * MINUTE, &[bonus()], &[schedule], &[]);
    let ticket = opening(&actions);
    // It ran and was closed before the stop: the row answers, and nobody is told a reason.
    let actions = stand.director.opened(ticket, OpenAnswer::AlreadyRan);
    assert_eq!(
        actions,
        [DirectorAction::NotStarted {
            ticket,
            event: BONUS,
            why: None
        }]
    );
    assert_eq!(stand.pass(MINUTE), []);
    opening(&stand.pass(DAY - 31 * MINUTE));
}

#[test]
fn a_run_that_goes_on_after_the_boot_ends_at_its_planned_end() {
    let stored = StoredRun {
        run_id: 41,
        event: BONUS,
        scope: channel(6000, 1),
        planned: Some((1, START)),
        ends_at: Some(START + 2 * HOUR),
    };
    let mut schedule = daily(BONUS, 1, 14);
    schedule.missed_start = MissedStart::RunLate;
    let (mut stand, actions) = Stand::after_stop(START + HOUR, &[bonus()], &[schedule], &[stored]);
    // Its start has a row and is not looked at again.
    let ticket = resumed(&actions, 41);
    assert_eq!(stand.pass(HOUR - 1), []);
    assert!(is_end(&stand.pass(1), ticket, EndCause::Completed));
}

#[test]
fn a_living_boss_stands_again_after_a_restart_within_its_hour() {
    let mut schedule = daily(BOSS, 1, 14);
    schedule.missed_start = MissedStart::RunIfWithin { minutes: 59 };
    let stored = StoredRun {
        run_id: 42,
        event: BOSS,
        scope: channel(6000, 1),
        planned: Some((1, START)),
        ends_at: None,
    };
    let boot = |late| {
        Stand::after_stop(
            START + late,
            &[boss()],
            std::slice::from_ref(&schedule),
            &[stored],
        )
    };
    let (mut stand, actions) = boot(20 * MINUTE);
    resumed(&actions, 42);
    // Nothing takes its place before tomorrow.
    assert_eq!(stand.pass(MINUTE), []);
    let (_, actions) = boot(2 * HOUR);
    assert_eq!(
        actions,
        [DirectorAction::CloseStored {
            run_id: 42,
            event: BOSS,
            round: LeftRound::Nothing
        }]
    );
}

#[test]
fn rooms_and_unknown_events_are_closed_at_the_boot() {
    let stored = |run_id, event| StoredRun {
        run_id,
        event,
        scope: channel(6000, 1),
        planned: None,
        ends_at: Some(START + HOUR),
    };
    let (_, actions) = Stand::after_stop(
        START + MINUTE,
        &[war(WAR)],
        &[],
        &[stored(1, WAR), stored(2, OTHER_WAR)],
    );
    let close = |run_id, event, round| DirectorAction::CloseStored {
        run_id,
        event,
        round,
    };
    // The unknown one may have been a lucky draw.
    assert_eq!(
        actions,
        [
            close(1, WAR, LeftRound::Nothing),
            close(2, OTHER_WAR, LeftRound::PayBack)
        ]
    );
}

#[test]
fn a_clock_that_steps_back_starts_nothing_again() {
    let mut stand = Stand::at(START - MINUTE, &[bonus()], &[daily(BONUS, 1, 14)]);
    let actions = stand.pass(MINUTE);
    let ticket = stand.open(&actions);
    assert_eq!(stand.set_wall(START - HOUR), []);
    // The two hours of the run are counted on the other clock.
    assert_eq!(stand.pass(HOUR), []);
    assert!(is_end(&stand.pass(HOUR), ticket, EndCause::Completed));
    stand.director.closed(ticket);
    // 15:00 on the wall; the next start is tomorrow's.
    assert_eq!(stand.now.wall_seconds, START + HOUR);
    assert_eq!(stand.pass(23 * HOUR - 1), []);
    opening(&stand.pass(1));
}

#[test]
fn a_clock_set_right_does_not_move_an_announced_start() {
    let mut stand = Stand::at(START - 10 * MINUTE - 1, &[war(WAR)], &[daily(WAR, 1, 14)]);
    assert_eq!(stand.pass(1).len(), 2);
    // Forward over the start, then far back: the players were told ten minutes.
    assert_eq!(stand.set_wall(START + MINUTE), []);
    assert_eq!(stand.set_wall(START - HOUR), []);
    assert_eq!(stand.pass(5 * MINUTE).len(), 1);
    assert_eq!(stand.pass(4 * MINUTE).len(), 1);
    opening(&stand.pass(MINUTE));
}

#[test]
fn a_clock_that_jumps_over_days_starts_one_run_at_most() {
    let mut schedule = daily(BONUS, 1, 14);
    schedule.missed_start = MissedStart::RunLate;
    let mut stand = Stand::at(START - MINUTE, &[bonus()], &[schedule]);
    let actions = stand.set_wall(START + 5 * DAY + HOUR);
    match actions.as_slice() {
        [
            DirectorAction::OpenRun {
                origin: RunOrigin::Schedule { planned_at, .. },
                seconds: Some(3600),
                ..
            },
        ] => assert_eq!(*planned_at, START + 5 * DAY),
        other => panic!("{other:?}"),
    }
    assert_eq!(stand.look(), []);
}

#[test]
fn the_same_event_never_runs_twice_at_once() {
    let mut long = daily(BONUS, 1, 14);
    long.duration_minutes = Some(180);
    let schedules = [long, daily(BONUS, 2, 15)];
    let mut stand = Stand::at(START - 1, &[bonus()], &schedules);
    let actions = stand.pass(1);
    stand.open(&actions);
    assert_eq!(refusal(&stand.pass(HOUR)), Some(StartRefusal::StillRunning));
}

#[test]
fn the_same_event_runs_side_by_side_in_two_channels() {
    let mut first = daily(BONUS, 1, 14);
    first.channel_scope = ChannelScope::Main;
    let mut second = daily(BONUS, 2, 14);
    second.channel_scope = ChannelScope::One(2);
    let mut stand = Stand::at(START - 1, &[bonus()], &[first, second]);
    assert_eq!(stand.pass(1).len(), 2);
    let scope = |channels| RunScope {
        zone: None,
        channels,
    };
    assert!(scope(ChannelScope::Main).overlaps(&scope(ChannelScope::One(1))));
    assert!(scope(ChannelScope::All).overlaps(&scope(ChannelScope::One(2))));
}

#[test]
fn exclusive_group_refuses_the_second_run() {
    let mut first = bonus();
    first.exclusive_group = Some("weekend".to_owned());
    let mut second = event(
        OTHER_WAR,
        EventModuleKind::Sevenfold,
        RunMode::Attach,
        Some(10),
    );
    second.exclusive_group = Some("weekend".to_owned());
    let mut stand = Stand::at(
        START - 1,
        &[first, second],
        &[daily(BONUS, 1, 14), daily(OTHER_WAR, 1, 15)],
    );
    let actions = stand.pass(1);
    stand.open(&actions);
    assert_eq!(refusal(&stand.pass(HOUR)), Some(StartRefusal::GroupBusy));
}

#[test]
fn a_run_that_begins_as_the_last_one_ends_waits_for_its_close() {
    let mut first = daily(BONUS, 1, 14);
    first.duration_minutes = Some(60);
    let mut stand = Stand::at(START - 1, &[bonus()], &[first, daily(BONUS, 2, 15)]);
    let actions = stand.pass(1);
    let ticket = stand.open(&actions);
    assert!(is_end(&stand.pass(HOUR), ticket, EndCause::Completed));
    assert_eq!(stand.pass(1), []);
    stand.director.closed(ticket);
    opening(&stand.pass(1));
}

#[test]
fn a_run_that_never_closes_blocks_the_next_one_only_for_a_while() {
    let mut first = daily(BONUS, 1, 14);
    first.duration_minutes = Some(60);
    let mut stand = Stand::at(START - 1, &[bonus()], &[first, daily(BONUS, 2, 15)]);
    let actions = stand.pass(1);
    stand.open(&actions);
    stand.pass(HOUR);
    assert_eq!(stand.pass(59), []);
    assert_eq!(refusal(&stand.pass(1)), Some(StartRefusal::StillRunning));
}

#[test]
fn a_boss_nobody_killed_gives_way_to_the_next_one() {
    let mut stand = Stand::at(
        START - 1,
        &[boss()],
        &[daily(BOSS, 1, 14), daily(BOSS, 2, 17)],
    );
    let actions = stand.pass(1);
    let ticket = stand.open(&actions);
    assert_eq!(
        stand.director.status(stand.now.monotonic),
        [EventStatus {
            event: BOSS,
            seconds_left: None
        }]
    );
    assert!(is_end(&stand.pass(3 * HOUR), ticket, EndCause::Completed));
    stand.director.closed(ticket);
    opening(&stand.pass(1));
}

#[test]
fn a_random_delay_comes_after_the_planned_start() {
    let mut schedule = daily(BOSS, 1, 14);
    schedule.random_delay_maximum_minutes = 10;
    let mut stand = Stand::at(START - 1, &[boss()], &[schedule]);
    let mut waited = 0;
    let actions = loop {
        let actions = stand.pass(1);
        if !actions.is_empty() {
            break actions;
        }
        waited += 1;
        assert!(waited <= 600, "the delay is ten minutes at most");
    };
    assert!(waited >= 1);
    assert!(matches!(
        actions.as_slice(),
        [DirectorAction::OpenRun {
            origin: RunOrigin::Schedule {
                planned_at: START,
                ..
            },
            ..
        }]
    ));
}

/// K411 (21) (review r2-events-time-2): Thunderbreath comes only in the hour of 23:00. A start made up late after a
/// restart (run_if_within 59) draws its random moment only from what is left of the 60-minute window, never past it.
#[test]
fn a_late_start_keeps_its_random_moment_inside_the_window() {
    let mut schedule = daily(BOSS, 1, 14);
    schedule.random_delay_maximum_minutes = 60;
    schedule.missed_start = MissedStart::RunIfWithin { minutes: 59 };
    let late = 45 * MINUTE;
    let mut longest = 0;
    for seed in 0..20 {
        let mut stand = Stand {
            director: Director::new(
                &[boss()],
                std::slice::from_ref(&schedule),
                EventZone::parse("Etc/GMT-3").unwrap(),
                rules(),
            ),
            now: Moment {
                wall_seconds: START + late,
                monotonic: Instant::now(),
            },
            rng: StdRng::seed_from_u64(seed),
        };
        let mut actions = stand
            .director
            .boot(&[], &BTreeMap::new(), stand.now, &mut stand.rng);
        let mut waited = 0;
        while actions.is_empty() {
            assert!(waited < HOUR, "seed {seed}: never opened");
            actions = stand.pass(1);
            waited += 1;
        }
        opening(&actions);
        assert!(
            late + waited <= HOUR,
            "seed {seed}: opened {waited} s after a boot {late} s late, past the hour"
        );
        longest = longest.max(waited);
    }
    // vacuum guard: the moments spread over what is left of the window, not only its first seconds
    assert!(longest > 5 * MINUTE, "{longest}");
}

#[test]
fn an_operator_starts_and_stops_an_event() {
    let mut off = war(OTHER_WAR);
    off.is_enabled = false;
    let mut stand = Stand::at(START, &[bonus(), off], &[]);
    let user = || RunOrigin::Operator {
        user: "operator".to_owned(),
    };
    let now = stand.now.monotonic;
    assert_eq!(
        stand.director.start_now(EventId(99), user(), now),
        Err(StartRefusal::UnknownEvent)
    );
    assert_eq!(
        stand.director.start_now(OTHER_WAR, user(), now),
        Err(StartRefusal::Disabled)
    );
    let ticket = stand.director.start_now(BONUS, user(), now).unwrap();
    assert_eq!(
        stand.director.start_now(BONUS, user(), now),
        Err(StartRefusal::Announced)
    );
    let actions = stand.look();
    assert_eq!(opening(&actions), ticket);
    assert_eq!(
        stand.director.start_now(BONUS, user(), now),
        Err(StartRefusal::StillRunning)
    );
    stand.open(&actions);
    assert!(stand.director.set_seconds_left(ticket, 30, now));
    assert_eq!(
        stand.director.status(now),
        [EventStatus {
            event: BONUS,
            seconds_left: Some(30)
        }]
    );
    let actions = stand.director.stop(ticket, EndCause::Stopped);
    assert!(is_end(&actions, ticket, EndCause::Stopped));
    assert_eq!(stand.director.stop(ticket, EndCause::Stopped), []);
    assert!(!stand.director.set_seconds_left(ticket, 30, now));
}

#[test]
fn a_run_stopped_while_its_row_is_written_ends_with_the_answer() {
    let mut stand = Stand::at(START - 1, &[bonus()], &[daily(BONUS, 1, 14)]);
    let ticket = opening(&stand.pass(1));
    assert_eq!(stand.director.stop(ticket, EndCause::Cancelled), []);
    let actions = stand.director.opened(ticket, OpenAnswer::Opened);
    assert!(is_end(&actions, ticket, EndCause::Cancelled));
}

#[test]
fn a_run_that_could_not_be_recorded_does_not_take_place() {
    let mut stand = Stand::at(START - 1, &[bonus()], &[daily(BONUS, 1, 14)]);
    let ticket = opening(&stand.pass(1));
    assert_eq!(
        refusal(&stand.director.opened(ticket, OpenAnswer::Failed)),
        Some(StartRefusal::NotRecorded)
    );
    assert_eq!(stand.director.opened(ticket, OpenAnswer::Opened), []);
    assert_eq!(stand.pass(1), []);
}

#[test]
fn an_orderly_stop_closes_what_the_boot_would_close() {
    let mut early = daily(WAR, 1, 14);
    early.registration_lead_minutes = Some(0);
    early.announcement_minutes = Some(Vec::new());
    let mut stand = Stand::at(
        START - 1,
        &[war(WAR), bonus(), war(OTHER_WAR)],
        &[early, daily(BONUS, 1, 14)],
    );
    let tickets: Vec<RunTicket> = stand
        .pass(1)
        .iter()
        .map(|action| match action {
            DirectorAction::OpenRun { ticket, .. } => *ticket,
            other => panic!("{other:?}"),
        })
        .collect();
    let [war_run, bonus_run] = tickets.as_slice() else {
        panic!("two runs, not {tickets:?}");
    };
    stand.director.opened(*war_run, OpenAnswer::Opened);
    stand.director.opened(*bonus_run, OpenAnswer::Opened);
    let announced = stand
        .director
        .start_now(OTHER_WAR, RunOrigin::Script, stand.now.monotonic)
        .unwrap();
    assert_eq!(
        stand.director.shut_down(),
        [
            DirectorAction::NotStarted {
                ticket: announced,
                event: OTHER_WAR,
                why: Some(StartRefusal::Stopping)
            },
            DirectorAction::EndRun {
                ticket: *war_run,
                event: WAR,
                cause: EndCause::ServerStop
            },
        ]
    );
    assert_eq!(stand.pass(DAY), []);
}

#[test]
fn a_start_by_hand_has_its_own_place_and_length() {
    let mut stand = Stand::at(START, &[bonus()], &[]);
    let gm = || RunOrigin::Operator {
        user: "gm".to_owned(),
    };
    let start = |stand: &mut Stand, place, seconds| {
        stand
            .director
            .start_for(BONUS, gm(), place, seconds, stand.now.monotonic)
    };
    let second = start(&mut stand, channel(7000, 2), 600).unwrap();
    // The same place is taken from the request on, another channel is free, the whole server is not.
    assert_eq!(
        start(&mut stand, channel(7000, 2), 60),
        Err(StartRefusal::Announced)
    );
    let first = start(&mut stand, channel(7000, 1), 1200).unwrap();
    assert_eq!(
        start(&mut stand, RunScope::SERVER, 60),
        Err(StartRefusal::Announced)
    );
    let opened: Vec<_> = stand
        .pass(0)
        .into_iter()
        .map(|action| match action {
            DirectorAction::OpenRun {
                ticket,
                scope,
                seconds,
                ..
            } => (ticket, scope, seconds),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        opened,
        [
            (second, channel(7000, 2), Some(600)),
            (first, channel(7000, 1), Some(1200))
        ]
    );
    for ticket in [second, first] {
        stand.director.opened(ticket, OpenAnswer::Opened);
    }
    assert_eq!(
        start(&mut stand, RunScope::SERVER, 60),
        Err(StartRefusal::StillRunning)
    );
    assert_eq!(stand.pass(599), []);
    assert!(is_end(&stand.pass(1), second, EndCause::Completed));
    stand.director.closed(second);
    // The other channel's run still stands in the way of one for the whole server.
    assert_eq!(
        start(&mut stand, RunScope::SERVER, 60),
        Err(StartRefusal::StillRunning)
    );
    assert!(is_end(&stand.pass(600), first, EndCause::Completed));
    stand.director.closed(first);
    assert!(start(&mut stand, RunScope::SERVER, 60).is_ok());
}

#[test]
fn a_run_started_by_hand_keeps_its_place_over_a_restart() {
    let stored = StoredRun {
        run_id: 43,
        event: BONUS,
        scope: channel(7000, 2),
        planned: None,
        ends_at: Some(START + HOUR),
    };
    let (mut stand, actions) = Stand::after_stop(START, &[bonus()], &[], &[stored]);
    resumed(&actions, 43);
    let gm = RunOrigin::Script;
    let now = stand.now.monotonic;
    let mut start = |scope| stand.director.start_for(BONUS, gm.clone(), scope, 60, now);
    assert_eq!(start(channel(7000, 2)), Err(StartRefusal::StillRunning));
    assert!(start(channel(7000, 1)).is_ok());
}

#[test]
fn a_scope_holds_its_channels() {
    let zone = ZoneId(7000);
    let cases = [
        (RunScope::SERVER, [true, true]),
        (RunScope::stored(Some(zone), None), [true, true]),
        (channel(7000, 2), [false, true]),
        (channel(8000, 2), [false, false]),
    ];
    for (scope, expected) in cases {
        assert_eq!([1, 2].map(|n| scope.holds(zone, n)), expected, "{scope:?}");
    }
    assert!(!channel(7000, 2).holds(zone, u16::MAX));
}

/// K423 (3): the events that take a registration here are exactly those whose occurrences the database lets count a
/// GM's event ban down (`ro_db::EventRunRepo::close`); the two lists never drift apart.
#[test]
fn the_registration_events_match_the_ban_count_of_the_database() {
    let mut counted = 0;
    for module in EventModuleKind::ALL {
        for (run_mode, stored) in [(RunMode::Instance, "instance"), (RunMode::Attach, "attach")] {
            let in_database = stored == ro_db::REGISTRATION_RUN_MODE
                && ro_db::REGISTRATION_MODULES.contains(&module.name());
            assert_eq!(
                takes_registration(module, run_mode),
                in_database,
                "{} {stored}",
                module.name()
            );
            counted += usize::from(in_database);
        }
    }
    // Vacuum guard: every name of the database is a module, run as an instance.
    assert_eq!(counted, ro_db::REGISTRATION_MODULES.len());
    for module in [
        EventModuleKind::LuckyDraw,
        EventModuleKind::BossTime,
        EventModuleKind::Bonus,
        EventModuleKind::HuntingRace,
    ] {
        assert!(
            !takes_registration(module, RunMode::Instance),
            "{}",
            module.name()
        );
    }
}

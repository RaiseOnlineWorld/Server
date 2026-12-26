//! The weekly hunting race in the event service (Phase 7 Task 31): the instances learn the rules, their kills are
//! counted and written once a minute, and the places are paid once, also over a restart.

use super::*;

use ro_content::Item;
use ro_content::event::reward::RewardRow;
use ro_db::{EventPayment, HuntScoreRow, RewardContent};
use ro_game::event::collection_race::hunt::{HuntRules, KILL};
use ro_game::world::event::hunt_ledger::HuntLedger;
use ro_util::ItemId;

const COINS: ItemId = ItemId(900_000_000);
const HOUR: Duration = Duration::from_secs(3_600);

/// A race of an hour with a prize for three places: 300, 200 and 100 gold.
pub(super) fn definition_row() -> EventDefinitionRow {
    EventDefinitionRow {
        zone: None,
        duration_minutes: Some(60),
        configuration: r#"{"minimum_level": 60, "levels_below": 10, "minimum_kills": 2}"#
            .to_owned(),
        ..definition(HUNT, "hunt", "hunting_race")
    }
}

pub(super) fn prizes() -> Vec<RewardRow> {
    [(1, 300), (2, 200), (3, 100)]
        .map(|(place, amount)| RewardRow {
            event: HUNT,
            reward_number: place,
            result: "any".to_owned(),
            gift_group: None,
            difficulty: None,
            minimum_gear_score: None,
            maximum_gear_score: None,
            minimum_rank: Some(place),
            maximum_rank: Some(place),
            item: COINS,
            amount,
            duration: 0,
            remaining_rental_time: 0,
            expiration_time: 0,
            flag: 0,
            drop_rate: None,
            row_status: ValueStatus::Guessed,
        })
        .into()
}

pub(super) fn coins() -> Item {
    Item {
        item_id: COINS,
        extension_number: 0,
        name: String::new(),
        kind: 0,
        slot: 0,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 0,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 0,
        countable: 2,
    }
}

/// The scores and the payments, with the rules of the tables.
#[derive(Default)]
pub(super) struct Hunts {
    scores: Mutex<BTreeMap<CharacterId, HuntScoreRow>>,
    writes: Mutex<usize>,
    paid: Mutex<Vec<(CharacterId, i64)>>,
}

impl Hunts {
    fn points(&self) -> BTreeMap<CharacterId, i64> {
        let scores = self.scores.lock().unwrap();
        scores.iter().map(|(who, row)| (*who, row.points)).collect()
    }

    fn paid(&self) -> Vec<(CharacterId, i64)> {
        self.paid.lock().unwrap().clone()
    }
}

impl HuntLedger for Hunts {
    fn scores(&self, _run: EventRunId) -> RunFuture<'_, Result<Vec<HuntScoreRow>, DbError>> {
        super::ready(Ok(self.scores.lock().unwrap().values().copied().collect()))
    }

    fn write<'a>(
        &'a self,
        _run: EventRunId,
        scores: &'a [HuntScoreRow],
    ) -> RunFuture<'a, Result<(), DbError>> {
        *self.writes.lock().unwrap() += 1;
        let mut stored = self.scores.lock().unwrap();
        for row in scores {
            let held = stored.entry(row.character).or_insert(*row);
            if held.points < row.points {
                *held = *row;
            }
        }
        super::ready(Ok(()))
    }

    fn pay<'a>(
        &'a self,
        _run: EventRunId,
        payments: &'a [EventPayment],
        _at: Timestamp,
    ) -> RunFuture<'a, Result<Vec<CharacterId>, DbError>> {
        let mut paid = self.paid.lock().unwrap();
        let mut now = Vec::new();
        for payment in payments {
            if paid.iter().any(|(who, _)| *who == payment.character) {
                continue;
            }
            let [line] = &payment.lines[..] else {
                panic!("{payment:?}")
            };
            let RewardContent::Gold(gold) = line.content else {
                panic!("{line:?}")
            };
            paid.push((payment.character, gold));
            now.push(payment.character);
        }
        super::ready(Ok(now))
    }
}

fn who(number: i64) -> CharacterId {
    CharacterId(number)
}

impl Scene {
    fn kills(&self, kills: &[(i64, u32)]) {
        let at = Timestamp::from_millisecond(self.f.clock.unix_millis()).unwrap();
        self.hall.says(EventReport::Hunted {
            points: kills
                .iter()
                .map(|(number, kills)| (who(*number), kills * KILL))
                .collect(),
            at,
        });
    }
}

fn rules_told(queue: &mut mpsc::Receiver<InstanceInput>) -> Vec<Option<HuntRules>> {
    std::iter::from_fn(|| queue.try_recv().ok())
        .filter_map(|input| match input {
            InstanceInput::Event(EventInput::Hunt(rules)) => Some(rules),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_race_counts_writes_once_a_minute_and_pays_three_places() {
    let s = scene().await;
    let mut dorion = s.dorion().await;
    pass().await;
    s.events.start("hunt", "tester").await.unwrap();
    pass().await;
    let expected = HuntRules {
        minimum_level: 60,
        levels_below: 10,
        minimum_kills: 2,
        places: 3,
    };
    assert_eq!(rules_told(&mut dorion), [Some(expected)]);
    s.kills(&[(1, 5), (2, 4)]);
    s.kills(&[(1, 1), (3, 3), (4, 2), (5, 1)]);
    pass().await;
    assert_eq!(*s.hunts.writes.lock().unwrap(), 0, "never per kill");
    s.f.clock.advance(Duration::from_secs(60));
    pass().await;
    assert_eq!(*s.hunts.writes.lock().unwrap(), 1);
    assert_eq!(s.hunts.points()[&who(1)], i64::from(6 * KILL));
    // The last minute is written with the end.
    s.kills(&[(2, 3)]);
    s.f.clock.advance(HOUR);
    pass().await;
    assert_eq!(
        s.hunts.paid(),
        [(who(2), 300), (who(1), 200), (who(3), 100)]
    );
    assert_eq!(s.runs.ends(), [(HUNT, Some(EndReason::Completed))]);
    assert_eq!(rules_told(&mut dorion), [None]);
}

#[tokio::test(start_paused = true)]
async fn a_stopped_race_pays_nobody() {
    let s = scene().await;
    let _dorion = s.dorion().await;
    s.events.start("hunt", "tester").await.unwrap();
    pass().await;
    s.kills(&[(1, 5)]);
    s.events.stop("1").await.unwrap();
    pass().await;
    assert_eq!(s.hunts.paid(), []);
    assert_eq!(s.runs.ends(), [(HUNT, Some(EndReason::Stopped))]);
}

/// The week ended while the server was down, or has time left.
#[tokio::test(start_paused = true)]
async fn the_boot_pays_a_race_that_is_over_and_goes_on_with_the_other() {
    for ends_in in [-60, 600] {
        let runs = Arc::new(Runs::default());
        let hunts = Arc::new(Hunts::default());
        let now = Timestamp::from_millisecond(START_MILLIS).unwrap();
        let ends_at = now
            .checked_add(jiff::SignedDuration::from_secs(ends_in))
            .unwrap();
        runs.row(HUNT, None, Some(ends_at));
        let score = |number, kills: u32| HuntScoreRow {
            character: who(number),
            points: i64::from(kills * KILL),
            reached_at: now,
        };
        let stored = [score(1, 5), score(2, 4)].map(|row| (row.character, row));
        *hunts.scores.lock().unwrap() = stored.into();
        let s = scene_all(fixture(), runs, Arc::default(), hunts, content()).await;
        let _dorion = s.dorion().await;
        pass().await;
        if ends_in > 0 {
            assert_eq!(s.hunts.paid(), [], "vacuum guard: it still runs");
            s.kills(&[(2, 2)]);
            s.f.clock.advance(Duration::from_secs(600));
            pass().await;
            assert_eq!(s.hunts.paid(), [(who(2), 300), (who(1), 200)]);
        } else {
            assert_eq!(s.hunts.paid(), [(who(1), 300), (who(2), 200)]);
        }
        assert_eq!(s.runs.ends().len(), 1);
        assert!(s.runs.ends()[0].1.is_some());
    }
}

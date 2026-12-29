//! The Collection Race Plus in the event service (K391 (1), [`crate::event::collection_race::race`]).
//!
//! - One race runs at a time; a second one that starts beside it is called off.
//! - The instances learn what the race counts ([`RaceWatch`]) and report the kills, gatherings and fish of their
//!   players once a tick; the requests of the race window come here with what the instance knows of the player.
//!   The answers go back to the player's instance.
//! - The state is written at an acceptance and a completion (K171): a completion is one transaction with its
//!   rewards, which wait as pending rewards and reach the bag through the delivery (`crate::reward`). The counters
//!   that changed are written together once a minute and at the end (K393 (6)), and read back when the race goes
//!   on after a restart: a crash costs the last minute of counting.
//! - A race whose scenario is missing is called off.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_content::ItemTable;
use ro_content::event::config::EventConfig;
use ro_db::{CounterRow, EventRunId, RaceCompletion, RaceCounter, RaceRunRow, RewardLineRow};
use ro_protocol::enums::{ECollectionRacePlusResultCode as Code, ItemFlag};
use ro_util::{CharacterId, EventId, ItemId, NpcId};

use super::super::director::{DirectorAction, EndCause, RunTicket};
use super::super::keeper::retried;
use super::EventService;
use super::instances::send;
use crate::event::collection_race::plus::{CollectionRaceRpc, answer_without_race};
use crate::event::collection_race::progress::PARTY_SIZES;
use crate::event::collection_race::race::{Race, RaceSetup, RaceWatch, RacerFacts, TargetSource};
use crate::event::collection_race::wire;
use crate::event::message::{EventInput, RaceDeed, RaceReport};
use crate::event::notice::EventCall;
use crate::instance::InstanceInput;
use crate::reward::lines::{Promise, numbered};
use crate::reward::tell_parked;

/// The minutes of an hour: the rental time of a reward is written in minutes after the receipt.
const MINUTES_PER_HOUR: i32 = 60;

/// A race that runs.
struct Running {
    ticket: RunTicket,
    race: Race,
    watch: Arc<RaceWatch>,
    /// The party size each player last counted with.
    party_sizes: BTreeMap<CharacterId, usize>,
    /// The players whose counters changed since the last write.
    changed: BTreeSet<CharacterId>,
    /// When the changed counters are written next.
    write_at: Instant,
}

/// How often changed counters are written.
const WRITE_CLOCK: Duration = Duration::from_secs(60);

/// The stored form of the counters of `who`.
fn counter_rows(race: &Race, who: CharacterId) -> Vec<CounterRow> {
    let class = race.racer(who).map_or(0, |racer| racer.class);
    let wire = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
    race.counters(who)
        .into_iter()
        .map(|(source, counts)| {
            let [first, second, ..] = counts;
            let counter = match source {
                TargetSource::Kill { rule, npc, .. } => RaceCounter::Kill {
                    rule,
                    npc: npc.0,
                    counts: counts.map(wire),
                },
                TargetSource::Gather { rule, object } => RaceCounter::Gather {
                    rule,
                    object,
                    count: wire(first),
                },
                TargetSource::Fish { rule } => RaceCounter::Fish {
                    rule,
                    catches: wire(first),
                    escapes: wire(second),
                },
                TargetSource::Consume { rule, item } => RaceCounter::Consume {
                    rule,
                    item: item.0,
                    count: wire(first),
                },
            };
            CounterRow {
                character: who,
                class,
                counter,
            }
        })
        .collect()
}

/// The target a stored counter names, with its counts in the race's form.
fn stored_counter(row: &CounterRow) -> (TargetSource, [u32; PARTY_SIZES]) {
    let count = |value: i32| u32::try_from(value).unwrap_or(0);
    let mut counts = [0; PARTY_SIZES];
    let source = match row.counter {
        RaceCounter::Kill {
            rule,
            npc,
            counts: stored,
        } => {
            counts = stored.map(count);
            TargetSource::Kill {
                rule,
                npc: NpcId(npc),
                is_bowl_only: false,
            }
        }
        RaceCounter::Gather {
            rule,
            object,
            count: gathered,
        } => {
            counts[0] = count(gathered);
            TargetSource::Gather { rule, object }
        }
        RaceCounter::Fish {
            rule,
            catches,
            escapes,
        } => {
            counts[0] = count(catches);
            counts[1] = count(escapes);
            TargetSource::Fish { rule }
        }
        RaceCounter::Consume {
            rule,
            item,
            count: used,
        } => {
            counts[0] = count(used);
            TargetSource::Consume {
                rule,
                item: ItemId(item),
            }
        }
    };
    (source, counts)
}

/// The race that runs, if one does.
#[derive(Default)]
pub(super) struct Racing {
    running: Option<Running>,
}

impl Racing {
    /// What the instances count; `None` = no race runs.
    pub(super) fn watch(&self) -> Option<Arc<RaceWatch>> {
        self.running
            .as_ref()
            .map(|running| Arc::clone(&running.watch))
    }
}

/// The pending reward lines of the drawn reward lines. Rental hours become minutes after the receipt.
fn reward_rows(
    lines: &[ro_content::collection_race::RewardLine],
    items: &ItemTable,
) -> Vec<RewardLineRow> {
    let promises: Vec<Promise> = lines
        .iter()
        .filter_map(|line| {
            Some(Promise {
                item: line.item,
                amount: u32::try_from(line.count).ok().filter(|count| *count > 0)?,
                duration: 0,
                remaining_rental_time: 0,
                expiration_time: line.duration_hours.saturating_mul(MINUTES_PER_HOUR).max(0),
                flag: u8::try_from(line.flag)
                    .ok()
                    .and_then(|flag| ItemFlag::try_from(flag).ok())
                    .unwrap_or(ItemFlag::ItemFlagNone),
            })
        })
        .collect();
    numbered(&promises, items)
}

impl EventService {
    pub(super) fn is_race(&self, event: EventId) -> bool {
        self.deps
            .content
            .events
            .definition(event)
            .is_some_and(|definition| matches!(definition.config, EventConfig::CollectionRace(_)))
    }

    /// The race of an occurrence begins, or goes on with its stored acceptances after a restart.
    pub(super) async fn begin_race(
        &mut self,
        ticket: RunTicket,
        event: EventId,
    ) -> Vec<DirectorAction> {
        let Some(run) = self.live.get(&ticket).map(|live| live.run) else {
            return Vec::new();
        };
        let scenario = self
            .deps
            .content
            .events
            .definition(event)
            .and_then(|definition| match definition.config {
                EventConfig::CollectionRace(config) => Some(config.scenario_id),
                _ => None,
            })
            .and_then(|id| self.deps.content.collection_races.get(id).cloned());
        let (Some(scenario), Ok(serial)) = (scenario, i32::try_from(run.0)) else {
            tracing::error!(
                event_id = event.0,
                run_id = run.0,
                "a collection race without its scenario is cancelled"
            );
            return self.director.stop(ticket, EndCause::Cancelled);
        };
        if self.racing.running.is_some() {
            tracing::error!(event_id = event.0, "a second collection race is cancelled");
            return self.director.stop(ticket, EndCause::Cancelled);
        }
        if !scenario.has_rules() {
            tracing::warn!(
                scenario_id = scenario.id(),
                "the collection race asks for nothing: nobody finishes it"
            );
        }
        let starts_at = self.wall().as_second();
        let expires_at = self.end_of(ticket).map_or_else(
            || starts_at.saturating_add(i64::from(scenario.header.duration_seconds)),
            |end| end.as_second(),
        );
        let header = &scenario.header;
        let row = RaceRunRow {
            serial,
            run: EventRunId(run.0),
            scenario: header.id,
            title: header.title.clone(),
            maximum_completions: header.maximum_completions,
            per_user_limit: header.per_user_limit,
            count_per_completion: header.count_per_completion,
        };
        let Some(stored) =
            retried("state of a collection race", || self.deps.races.open(&row)).await
        else {
            tracing::error!(
                run_id = run.0,
                "a collection race whose state cannot be read counts nothing"
            );
            return Vec::new();
        };
        let mut race = Race::new(RaceSetup {
            scenario,
            serial,
            starts_at,
            expires_at,
        });
        race.restore(
            stored.completed_total,
            stored
                .racers
                .iter()
                .map(|racer| (racer.character, racer.accepted_at, racer.completed)),
        );
        for row in &stored.counters {
            let (key, counts) = stored_counter(row);
            race.restore_counter(row.character, row.class, key, counts);
        }
        let watch = Arc::new(race.watch());
        tracing::info!(run_id = run.0, serial, "collection race began");
        self.racing.running = Some(Running {
            ticket,
            race,
            watch,
            party_sizes: BTreeMap::new(),
            changed: BTreeSet::new(),
            write_at: crate::deadline::lock_until(self.deps.clock.now(), WRITE_CLOCK),
        });
        self.tell_instances().await;
        Vec::new()
    }

    /// The occurrence of the race ends: its last counters are written, and the instances stop counting with the
    /// next comparison.
    pub(super) async fn end_race(&mut self, ticket: RunTicket) {
        if self
            .racing
            .running
            .as_ref()
            .is_some_and(|r| r.ticket == ticket)
        {
            self.write_race_counters().await;
            self.racing.running = None;
            tracing::info!("collection race ended");
        }
    }

    /// Once a second: the counters that changed, when their minute is over.
    pub(super) async fn write_race_when_due(&mut self) {
        let now = self.deps.clock.now();
        if let Some(running) = self.racing.running.as_mut().filter(|r| now >= r.write_at) {
            running.write_at = crate::deadline::lock_until(now, WRITE_CLOCK);
            // What fails goes out with the next minute.
            self.write_race_counters().await;
        }
    }

    /// Writes the counters that changed; a failure keeps them for the next time.
    async fn write_race_counters(&mut self) {
        let Some(running) = &mut self.racing.running else {
            return;
        };
        if running.changed.is_empty() {
            return;
        }
        let changed = std::mem::take(&mut running.changed);
        let rows: Vec<CounterRow> = changed
            .iter()
            .flat_map(|who| counter_rows(&running.race, *who))
            .collect();
        let serial = running.race.setup().serial;
        if let Err(error) = self.deps.races.write_counters(serial, &rows).await {
            tracing::warn!(serial, %error, "counters of the collection race not written");
            if let Some(running) = &mut self.racing.running {
                running.changed.extend(changed);
            }
        }
    }

    /// What an instance reports of the race.
    pub(super) async fn race_report(&mut self, report: RaceReport) {
        match report {
            RaceReport::Request {
                character,
                request,
                facts,
            } => self.race_request(character, request, &facts).await,
            RaceReport::Did(deeds) => {
                for deed in deeds {
                    self.race_deed(deed).await;
                }
            }
        }
    }

    async fn race_request(
        &mut self,
        character: CharacterId,
        request: CollectionRaceRpc,
        facts: &RacerFacts,
    ) {
        let at = self.wall().as_second();
        let Some(running) = &mut self.racing.running else {
            if let Some(answer) = answer_without_race(request) {
                self.tell_racer(character, answer).await;
            }
            return;
        };
        match request {
            CollectionRaceRpc::Status => {
                let call = wire::status(&running.race, character);
                self.tell_racer(character, call).await;
            }
            CollectionRaceRpc::Accept => {
                let code = running.race.accept(character, facts, at);
                let serial = running.race.setup().serial;
                let answer = wire::accepted(&running.race, code);
                let status = wire::status(&running.race, character);
                if code == Code::Success
                    && let Err(error) = self.deps.races.accept(serial, character, at).await
                {
                    // It plays on: a restart forgets the acceptance, nothing more.
                    tracing::warn!(character_id = character.0, %error, "acceptance of a collection race not written");
                }
                self.tell_racer(character, answer).await;
                self.tell_racer(character, status).await;
            }
            CollectionRaceRpc::Complete => self.race_complete(character).await,
        }
    }

    async fn race_complete(&mut self, character: CharacterId) {
        let Some(running) = &mut self.racing.running else {
            return;
        };
        // On a copy: the race changes only once the completion is written.
        let mut next = running.race.clone();
        let done = match next.complete(character, &mut *self.deps.rng) {
            Ok(done) => done,
            Err(code) => {
                let answer = wire::completed(&running.race, code, &[]);
                self.tell_racer(character, answer).await;
                return;
            }
        };
        let header = &next.setup().scenario.header;
        let completion = RaceCompletion {
            serial: next.setup().serial,
            character,
            number: done.number,
            count: header.count_per_completion.max(1),
            lines: reward_rows(&done.rewards, &self.deps.content.items),
        };
        let at = self.wall();
        let written = self.deps.races.complete(&completion, at).await;
        let is_paid = matches!(written, Ok(true)) && !completion.lines.is_empty();
        let Some(running) = &mut self.racing.running else {
            return;
        };
        let answer = match written {
            Ok(true) => {
                running.race = next;
                // Its counters start again: the stored ones follow with the next write.
                running.changed.insert(character);
                tracing::info!(
                    character_id = character.0,
                    total = done.total,
                    "collection race completed"
                );
                wire::completed(&running.race, Code::Success, &done.rewards)
            }
            Ok(false) => wire::completed(&running.race, Code::MaxCompletionsReached, &[]),
            Err(error) => {
                tracing::warn!(character_id = character.0, %error, "completion of a collection race not written");
                wire::completed(&running.race, Code::ServiceUnavailable, &[])
            }
        };
        let status = wire::status(&running.race, character);
        self.tell_racer(character, answer).await;
        self.tell_racer(character, status).await;
        if is_paid {
            tell_parked(&self.deps.world, &[character]).await;
        }
    }

    async fn race_deed(&mut self, deed: RaceDeed) {
        let Some(running) = &mut self.racing.running else {
            return;
        };
        let accepted = running
            .race
            .racer(deed.character)
            .is_some_and(|racer| racer.accepted_at.is_some());
        if !accepted {
            return;
        }
        let mut calls = Vec::new();
        let size = deed.party_size.max(1);
        let before = running.party_sizes.insert(deed.character, size);
        if before.is_some_and(|before| before != size) {
            calls.push(wire::party_size(&running.race, deed.character, size));
        }
        let changes = running.race.record(deed.character, deed.event, size);
        if !changes.is_empty() {
            running.changed.insert(deed.character);
        }
        for change in changes {
            if let Some(call) = wire::counter(&running.race, deed.character, &change) {
                calls.push(call);
            }
        }
        for call in calls {
            self.tell_racer(deed.character, call).await;
        }
    }

    /// Hands `call` to the instance of `character`; one that is not in the game reads the state when it asks again.
    async fn tell_racer(&mut self, character: CharacterId, call: EventCall) {
        if let Ok(Some(instance)) = self.deps.world.instance_of(character).await {
            let input = EventInput::RaceTell {
                character,
                call: Box::new(call),
            };
            send(&instance, InstanceInput::Event(input)).await;
        }
    }
}

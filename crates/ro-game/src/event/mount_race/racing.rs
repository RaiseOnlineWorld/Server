//! The mount race as an event module (K390 (3), `docs/phase-9/mount-race-plan.md`): the room's run gives the
//! preparation, the gate (the start of the fight) and the time limit; this module judges the riders' steps
//! against the finish box ([`super::Race`]), ends the race when every rider is through, and pays the places.
//!
//! - **Who rides.** Every member of the room; a rider joins the race where it stands when it first moves after
//!   the gate opened. One that never moves takes no place and gets nothing.
//! - **The ranking** goes out as `ClientUpdateRaceRank` when its order changed, at most once a second
//!   ([`RANK_INTERVAL`], guessed), and once more at the end.
//! - **The result.** The first finisher still inside wins; the finishers still inside get the reward of their place
//!   (`ResultKey::Placement`), the others nothing. Without a course in the content the race cannot be judged and
//!   ends at its start, paying nobody.
//! - **Check points** (`GiftBox_C`, RE c1cc5c485 and fcd31dc66: the official server sees the overlap itself): a
//!   step that comes within a box's radius gives the rider one of its items ([`EventAction::Gift`]), once per box
//!   and rider in a race (guessed); every box is back for the next race (guessed).
//! - **Who may cast and be hit** ([`EventModule::side_of`]): nobody at the gate before it opens (PN 3.2.2), every rider
//!   on its way against every other one whatever the nation (PN 11.0.4), nobody through the finish, who is no target
//!   either (PN 5.0.3).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::event::config::{GiftBox, MountRaceConfig, RaceBox};
use ro_content::event::reward::ResultKey;
use ro_util::CharacterId;

use super::{Race, RaceCourse, RaceProgress, RaceStep, TriggerBox};
use crate::event::module::{EventAction, EventModule};
use crate::event::run::{EventRun, RunPlayer};
use crate::event::script::Winner;
use crate::event::side::EventSide;
use crate::reward::choice::Participant;

/// How often the ranking may go out at most (guessed: no recording of a race; the death match's board goes out
/// once a second too).
pub const RANK_INTERVAL: Duration = Duration::from_secs(1);

/// The box of `finish` in world units.
fn trigger_box(finish: RaceBox) -> TriggerBox {
    let [x, y, z] = finish.center_cm;
    let [width, depth, height] = finish.half_extent_cm.map(|cm| f32::from(cm.get()));
    TriggerBox {
        center: Vec3::new(x as f32, y as f32, z as f32),
        half_extent: Vec3::new(width, depth, height),
    }
}

/// The course of a race from the content: its finish box and the run's length.
pub fn course_of(config: &MountRaceConfig, limit: Option<Duration>) -> Option<RaceCourse> {
    RaceCourse::new(trigger_box(config.finish?), limit?)
}

/// Whether the step from `from` to `to` comes within `radius` of `center`.
fn passes_by(from: Vec3, to: Vec3, center: Vec3, radius: f32) -> bool {
    let way = to - from;
    let length = way.length_squared();
    let part = if length > 0.0 {
        ((center - from).dot(way) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (from + way * part).distance_squared(center) <= radius * radius
}

/// One mount race in its room.
#[derive(Debug)]
pub struct Racing {
    course: Option<RaceCourse>,
    race: Option<Race>,
    /// The check points: their middles and radii.
    gift_boxes: Vec<(Vec3, f32)>,
    /// Who took which check point in this race.
    taken: BTreeSet<(CharacterId, u16)>,
    /// The order the clients were told last, and when.
    shown: Vec<CharacterId>,
    shown_at: Option<Instant>,
    /// The end was asked for.
    is_ending: bool,
}

impl Racing {
    /// The race of `config`, lasting `limit`.
    pub fn new(config: &MountRaceConfig, limit: Option<Duration>) -> Self {
        let gift_boxes = config
            .gift_boxes
            .iter()
            .map(
                |GiftBox {
                     center_cm,
                     radius_cm,
                 }| {
                    let [x, y, z] = *center_cm;
                    (
                        Vec3::new(x as f32, y as f32, z as f32),
                        f32::from(radius_cm.get()),
                    )
                },
            )
            .collect();
        Self {
            course: course_of(config, limit),
            race: None,
            gift_boxes,
            taken: BTreeSet::new(),
            shown: Vec::new(),
            shown_at: None,
            is_ending: false,
        }
    }

    /// The order of the riders, first place first: the racers, then the members that have not moved yet.
    fn order(&self, run: &EventRun) -> Vec<CharacterId> {
        let mut order: Vec<CharacterId> = self
            .race
            .as_ref()
            .map(|race| {
                race.standings()
                    .into_iter()
                    .map(|standing| standing.character)
                    .collect()
            })
            .unwrap_or_default();
        for member in run.members() {
            if !order.contains(&member.player.character) {
                order.push(member.player.character);
            }
        }
        order
    }

    /// Whether every member that is inside crossed the finish.
    fn everybody_is_through(&self, run: &EventRun) -> bool {
        let Some(race) = &self.race else {
            return false;
        };
        let mut inside = run.members().filter(|member| member.away_since.is_none());
        let mut any = false;
        let all = inside.all(|member| {
            any = true;
            race.has_finished(member.player.character)
        });
        any && all
    }
}

impl EventModule for Racing {
    /// The gate opens.
    fn on_start(&mut self, run: &EventRun, now: Instant) -> Vec<EventAction> {
        let Some(course) = self.course else {
            tracing::error!(event = %run.setup().code, "a mount race without a course: it does not take place");
            return vec![EventAction::Finish(Winner::Nobody)];
        };
        self.race = Some(Race::new(
            course,
            std::iter::empty::<(CharacterId, Vec3)>(),
            now,
        ));
        Vec::new()
    }

    fn on_tick(&mut self, run: &EventRun, _now: Instant) -> Vec<EventAction> {
        if self.is_ending || !self.everybody_is_through(run) {
            return Vec::new();
        }
        self.is_ending = true;
        vec![EventAction::Finish(self.decide(run))]
    }

    fn on_player_leave(&mut self, _run: &EventRun, player: &RunPlayer, _now: Instant) {
        if let Some(race) = &mut self.race {
            race.leave(player.character);
        }
    }

    /// At the gate before it opens nobody casts (PN 3.2.2); on the way every rider may hit every other one, of its own
    /// nation too (PN 11.0.4); a rider through the finish neither casts nor can be targeted (PN 5.0.3). After the end
    /// nobody fights.
    fn side_of(&self, run: &EventRun, player: &RunPlayer, _now: Instant) -> Option<EventSide> {
        let state = run.state();
        if state.is_over() {
            return Some(EventSide::Peace);
        }
        let is_through = self
            .race
            .as_ref()
            .is_some_and(|race| race.has_finished(player.character));
        Some(if !state.is_running() || is_through {
            EventSide::Out
        } else {
            EventSide::Free
        })
    }

    fn on_player_step(
        &mut self,
        run: &EventRun,
        character: CharacterId,
        step: &RaceStep,
    ) -> Vec<EventAction> {
        let Some(race) = &mut self.race else {
            return Vec::new();
        };
        if run.member(character).is_none() {
            return Vec::new();
        }
        race.join(character, step.from);
        let mut actions = Vec::new();
        for (number, (center, radius)) in (0_u16..).zip(&self.gift_boxes) {
            if passes_by(step.from, step.to, *center, *radius)
                && self.taken.insert((character, number))
            {
                actions.push(EventAction::Gift {
                    character,
                    gift_box: number,
                });
            }
        }
        match race.step(character, step) {
            RaceProgress::TooFast => actions.push(EventAction::TooFast(character)),
            RaceProgress::Finished(time) => {
                tracing::info!(
                    character_id = character.0,
                    time_ms = time.as_millis(),
                    "a rider crossed the finish"
                );
            }
            RaceProgress::OnTheWay | RaceProgress::Ignored => {}
        }
        actions
    }

    fn decide(&self, _run: &EventRun) -> Winner {
        self.race
            .as_ref()
            .and_then(Race::first)
            .map_or(Winner::Nobody, Winner::Player)
    }

    fn participants(&self, run: &EventRun, _winner: Winner) -> Vec<Participant> {
        let Some(race) = &self.race else {
            return Vec::new();
        };
        race.rewarded()
            .into_iter()
            .filter_map(|(character, place)| {
                let member = run.member(character)?;
                let place = u16::try_from(place).ok()?;
                Some(Participant {
                    character,
                    reached: ResultKey::Placement(place),
                    place: Some(place),
                    team: None,
                    is_inside: member.away_since.is_none(),
                    draws_from_pool: true,
                })
            })
            .collect()
    }

    fn race_rank_due(&mut self, run: &EventRun, now: Instant) -> Option<Vec<CharacterId>> {
        self.race.as_ref()?;
        let order = self.order(run);
        let is_due = self
            .shown_at
            .is_none_or(|at| now.saturating_duration_since(at) >= RANK_INTERVAL);
        if order == self.shown || !is_due {
            return None;
        }
        self.shown.clone_from(&order);
        self.shown_at = Some(now);
        Some(order)
    }
}

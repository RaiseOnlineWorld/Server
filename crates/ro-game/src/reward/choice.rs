//! What an event pays to whom (K67, K69). One table pays an event, never two:
//! - an event with rows in `content.event_completion_reward` is paid from them, also when the client's
//!   calendar promises something else;
//! - an event without them is paid from the gifts of its calendar rows, with the operator's places and
//!   chances;
//! - the lucky draw is paid by neither: its rounds have prizes of their own.
//!
//! The rows of the result and of the place are given, not drawn. Only the operator's chance and the pool of
//! a room ([`super::pool`]) are drawn, here, once, before anything is written: whoever fails to write the
//! result draws again and nobody has seen the first draw.

use rand::RngExt;
use ro_content::ItemTable;
use ro_content::event::EventTable;
use ro_content::event::config::EventConfig;
use ro_content::event::reward::{CERTAIN_BASIS_POINTS, CalendarList, MatchResult, ResultKey};
use ro_db::{EventPayment, RewardBasis};
use ro_util::{CharacterId, EventId};

use super::lines::{Promise, numbered};
use super::pool;

/// The table that pays an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayingTable {
    /// `content.event_completion_reward`.
    Completion,
    /// `content.event_calendar_reward`.
    Calendar,
    /// Neither: the event has no reward here.
    None,
}

/// The one table that pays `event`.
pub fn paying_table(events: &EventTable, event: EventId) -> PayingTable {
    let is_lucky_draw = events
        .definition(event)
        .is_some_and(|definition| matches!(definition.config, EventConfig::LuckyDraw));
    if is_lucky_draw {
        PayingTable::None
    } else if events.rewards().pays(event) {
        PayingTable::Completion
    } else if [
        CalendarList::Winner,
        CalendarList::Loser,
        CalendarList::Draw,
    ]
    .into_iter()
    .any(|list| !events.calendar_rewards().for_event(event, list).is_empty())
    {
        PayingTable::Calendar
    } else {
        PayingTable::None
    }
}

/// Somebody who took part to the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Participant {
    /// Who.
    pub character: CharacterId,
    /// The side's result, or the own place.
    pub reached: ResultKey,
    /// The place inside the event, for calendar gifts that ask for one; 1 = first.
    pub place: Option<u16>,
    /// The team, 1 or 2.
    pub team: Option<i16>,
    /// Connected and inside at the end. Who lost the connection a moment ago is paid the same result later,
    /// but takes no part in the draw of the pool (`guessed`).
    pub is_inside: bool,
    /// It takes part in the draw of the pool when it is inside; `false` for a Deathmatch player below the room's
    /// kills (PN 12.0.0).
    pub draws_from_pool: bool,
}

/// What a finished event pays.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Payments {
    /// Paid with the end.
    pub now: Vec<EventPayment>,
    /// Kept for who comes back in time (K226 (3)).
    pub late: Vec<EventPayment>,
}

/// Whether the operator's chance, in basis points, comes true. A certain one draws nothing.
fn comes_true(chance: u16, rng: &mut dyn rand::Rng) -> bool {
    chance >= CERTAIN_BASIS_POINTS || rng.random_range(0..CERTAIN_BASIS_POINTS) < chance
}

/// The gifts of `event` for one participant, without the pool.
fn promises(
    events: &EventTable,
    event: EventId,
    who: &Participant,
    rng: &mut dyn rand::Rng,
) -> Vec<Promise> {
    match paying_table(events, event) {
        PayingTable::None => Vec::new(),
        PayingTable::Completion => events
            .rewards()
            .for_result(event, &who.reached)
            .iter()
            .map(Promise::from)
            .collect(),
        PayingTable::Calendar => {
            let (list, place) = match who.reached {
                ResultKey::Match { result, .. } => (
                    match result {
                        MatchResult::Win => CalendarList::Winner,
                        MatchResult::Lose => CalendarList::Loser,
                        MatchResult::Draw => CalendarList::Draw,
                    },
                    who.place,
                ),
                ResultKey::Placement(place) => (CalendarList::Winner, Some(place)),
            };
            let mut gifts = Vec::new();
            for gift in events.calendar_rewards().for_event(event, list) {
                let is_for_place = gift.ranks.is_none_or(|(best, worst)| {
                    place.is_some_and(|place| (best..=worst).contains(&place))
                });
                if is_for_place && comes_true(gift.chance_basis_points, rng) {
                    gifts.push(Promise::from(gift));
                }
            }
            gifts
        }
    }
}

fn basis(who: &Participant) -> RewardBasis {
    let (placement, group) = match who.reached {
        ResultKey::Placement(place) => (Some(place), None),
        ResultKey::Match { gift_group, .. } => (who.place, gift_group.map(i16::from)),
    };
    RewardBasis {
        team: who.team,
        placement: placement.map(i32::from),
        group,
    }
}

/// What the end of `event` pays to `participants`: the rows of each one's result or place, and for the
/// people inside the room's draws from the pool. One payment per person, so the result and the pool are one
/// claim. Who gets nothing is not in the answer.
pub fn payments(
    events: &EventTable,
    items: &ItemTable,
    event: EventId,
    participants: &[Participant],
    rng: &mut dyn rand::Rng,
) -> Payments {
    let inside: Vec<CharacterId> = participants
        .iter()
        .filter(|who| who.is_inside && who.draws_from_pool)
        .map(|who| who.character)
        .collect();
    let draws = events
        .definition(event)
        .and_then(|definition| definition.config.completion_reward_count())
        .map_or(0, std::num::NonZeroU8::get);
    let drawn = pool::draw(events.rewards().pool(event), &inside, draws, rng);
    let mut payments = Payments::default();
    for who in participants {
        let mut gifts = promises(events, event, who, rng);
        gifts.extend(
            drawn
                .iter()
                .filter(|(character, _)| *character == who.character)
                .map(|(_, line)| Promise::from(&line.line)),
        );
        let lines = numbered(&gifts, items);
        if lines.is_empty() {
            continue;
        }
        let payment = EventPayment {
            character: who.character,
            basis: basis(who),
            lines,
        };
        if who.is_inside {
            payments.now.push(payment);
        } else {
            payments.late.push(payment);
        }
    }
    payments
}

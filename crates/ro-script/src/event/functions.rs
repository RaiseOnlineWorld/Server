//! The functions of `ev`, one row each.

use std::collections::BTreeMap;
use std::sync::Arc;

use ro_content::event::definition::PlainSetting;
use ro_game::event::script::{EventHook, EventRequest, EventText, EventView, MOST_POINTS, Winner};

use super::event_hook_name;
use crate::api::arguments::Args;
use crate::api::{ApiError, Param, ParamKind};

/// The longest event code, group, text key, setting, value or timer name, in characters (ours).
pub(crate) const NAME_CHARS: usize = 80;
/// The most numbers a notice puts into its text. `guessed`: ours.
const MOST_NUMBERS: usize = 4;
/// The longest timer, seconds: a day. `guessed`: ours.
const LONGEST_TIMER: i64 = 86_400;
/// The largest number a script keeps: every whole number up to it is exact in Lua.
const LARGEST_VALUE: i64 = 9_007_199_254_740_991;

const ALL: &[EventHook] = &EventHook::ALL;
/// After the end only notices go out.
const BEFORE_THE_END: &[EventHook] = &[
    EventHook::Started,
    EventHook::Stage,
    EventHook::Timer,
    EventHook::PlayerEntered,
    EventHook::PlayerLeft,
    EventHook::UnitKilled,
    EventHook::Decide,
];

const fn name(name: &'static str) -> Param {
    Param {
        name,
        kind: ParamKind::Text { most: NAME_CHARS },
        default: None,
    }
}

const fn whole(name: &'static str, from: i64, to: i64) -> Param {
    Param {
        name,
        kind: ParamKind::Whole { from, to },
        default: None,
    }
}

const TEAM: Param = whole("team", 1, 2);
const STAGE: Param = whole("number", 0, i16::MAX as i64);

/// What a function gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventReturns {
    /// Nothing: a request.
    Nothing,
    /// A whole number.
    Number,
    /// A whole number, or `nil`.
    MaybeNumber,
    /// A text.
    Text,
    /// A number, a text or a switch of the event's configuration, or `nil`.
    Setting,
}

/// What a call gave back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum EventReply {
    Nothing,
    Nil,
    Number(i64),
    Text(String),
    Switch(bool),
}

/// One function of `ev`.
pub struct EventFunction {
    /// Its name.
    pub name: &'static str,
    /// Its arguments, checked before it runs.
    pub params: &'static [Param],
    /// How many whole numbers may follow them.
    pub numbers: usize,
    /// What it gives back.
    pub returns: EventReturns,
    /// The hooks that may call it.
    pub hooks: &'static [EventHook],
    /// What a call costs of `ScriptLimits::call_cost`.
    pub cost: u32,
    /// One line for the script writer.
    pub about: &'static str,
    run: fn(&mut EventCall, &Args) -> Result<EventReply, ApiError>,
}

/// A text of `event.define`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ScriptText {
    pub(crate) english: Arc<str>,
    /// By the code of the language.
    pub(crate) others: Arc<BTreeMap<String, String>>,
}

/// The texts of one event, by key.
pub(crate) type Texts = BTreeMap<String, ScriptText>;

/// One hook in progress: what it reads and what it asked for.
pub(crate) struct EventCall {
    pub(crate) hook: EventHook,
    pub(crate) code: String,
    pub(crate) view: EventView,
    pub(crate) texts: Arc<Texts>,
    pub(crate) requests: Vec<EventRequest>,
    pub(crate) cost_left: u32,
    pub(crate) most_requests: usize,
}

impl EventCall {
    /// Checks that `function` may run now, pays for it and runs it.
    pub(crate) fn call(
        &mut self,
        function: &EventFunction,
        args: &Args,
    ) -> Result<EventReply, ApiError> {
        if !function.hooks.contains(&self.hook) {
            return Err(ApiError::WrongHook {
                function: function.name,
                hook: event_hook_name(self.hook),
            });
        }
        self.cost_left = self
            .cost_left
            .checked_sub(function.cost)
            .ok_or(ApiError::TooManyCalls)?;
        (function.run)(self, args)
    }

    fn request(&mut self, request: EventRequest) -> Result<EventReply, ApiError> {
        if self.requests.len() >= self.most_requests {
            return Err(ApiError::TooManyRequests {
                most: self.most_requests,
            });
        }
        self.requests.push(request);
        Ok(EventReply::Nothing)
    }

    /// The living monsters of a group of this event; another name is an error, so a typing mistake shows.
    fn group(&self, group: &str) -> Result<u32, ApiError> {
        self.view
            .alive
            .get(group)
            .copied()
            .ok_or_else(|| ApiError::UnknownGroup(group.to_owned()))
    }

    fn notice(
        &mut self,
        team: Option<u8>,
        key: &str,
        numbers: Vec<i64>,
    ) -> Result<EventReply, ApiError> {
        let text = self
            .texts
            .get(key)
            .ok_or_else(|| ApiError::UnknownText(key.to_owned()))?;
        let text = EventText {
            english: Arc::clone(&text.english),
            others: Arc::clone(&text.others),
            numbers,
        };
        self.request(EventRequest::Notice { team, text })
    }
}

/// The team of a checked argument; 0 = none.
fn team(args: &Args, place: usize) -> u8 {
    u8::try_from(args.whole(place)).unwrap_or(0)
}

/// The place of a team in a pair.
fn side(args: &Args) -> usize {
    usize::from(team(args, 0) == 2)
}

fn number(value: Option<impl Into<i64>>) -> EventReply {
    value.map_or(EventReply::Nil, |value| EventReply::Number(value.into()))
}

/// Every function of `ev`, in the order of the documentation.
pub fn event_functions() -> &'static [EventFunction] {
    &FUNCTIONS
}

static FUNCTIONS: [EventFunction; 19] = [
    EventFunction {
        name: "code",
        params: &[],
        numbers: 0,
        returns: EventReturns::Text,
        hooks: ALL,
        cost: 1,
        about: "The event's code.",
        run: |call, _| Ok(EventReply::Text(call.code.clone())),
    },
    EventFunction {
        name: "stage",
        params: &[],
        numbers: 0,
        returns: EventReturns::MaybeNumber,
        hooks: ALL,
        cost: 1,
        about: "The number of the running stage; nil for an event without stages.",
        run: |call, _| Ok(number(call.view.stage)),
    },
    EventFunction {
        name: "time_left",
        params: &[],
        numbers: 0,
        returns: EventReturns::MaybeNumber,
        hooks: ALL,
        cost: 1,
        about: "Seconds until the end; nil for an event without a fixed length.",
        run: |call, _| {
            Ok(number(
                call.view
                    .seconds_left
                    .map(|seconds| i64::try_from(seconds).unwrap_or(i64::MAX)),
            ))
        },
    },
    EventFunction {
        name: "score",
        params: &[TEAM],
        numbers: 0,
        returns: EventReturns::Number,
        hooks: ALL,
        cost: 1,
        about: "The score of a team as the hook began.",
        run: |call, args| Ok(number(call.view.scores.get(side(args)).copied())),
    },
    EventFunction {
        name: "players",
        params: &[Param {
            name: "team",
            kind: ParamKind::Whole { from: 0, to: 2 },
            default: Some(0),
        }],
        numbers: 0,
        returns: EventReturns::Number,
        hooks: ALL,
        cost: 1,
        about: "The players inside: of a team, or all of them for 0.",
        run: |call, args| {
            let place = usize::from(team(args, 0));
            Ok(number(call.view.players.get(place).copied()))
        },
    },
    EventFunction {
        name: "alive",
        params: &[name("group")],
        numbers: 0,
        returns: EventReturns::Number,
        hooks: ALL,
        cost: 2,
        about: "The living monsters of a spawn group of the event.",
        run: |call, args| Ok(EventReply::Number(call.group(args.text(0))?.into())),
    },
    EventFunction {
        name: "config",
        params: &[name("key")],
        numbers: 0,
        returns: EventReturns::Setting,
        hooks: ALL,
        cost: 2,
        about: "A number, text or switch of the event's configuration; nil when it is not set.",
        run: |call, args| {
            Ok(match call.view.settings.get(args.text(0)) {
                None => EventReply::Nil,
                Some(PlainSetting::Number(value)) => EventReply::Number(*value),
                Some(PlainSetting::Text(value)) => EventReply::Text(value.clone()),
                Some(PlainSetting::Switch(value)) => EventReply::Switch(*value),
            })
        },
    },
    EventFunction {
        name: "get",
        params: &[name("name")],
        numbers: 0,
        returns: EventReturns::Number,
        hooks: ALL,
        cost: 1,
        about: "A number kept with ev:set in this run; 0 when none was.",
        run: |call, args| {
            let kept = call.view.values.get(args.text(0)).copied();
            Ok(EventReply::Number(kept.unwrap_or(0)))
        },
    },
    EventFunction {
        name: "set",
        params: &[name("name"), whole("n", -LARGEST_VALUE, LARGEST_VALUE)],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 5,
        about: "Keeps a number for this run, up to 32 of them. An event of a zone has it again after a restart.",
        run: |call, args| {
            let (name, value) = (args.text(0).to_owned(), args.whole(1));
            call.view.values.insert(name.clone(), value);
            call.request(EventRequest::SetValue { name, value })
        },
    },
    EventFunction {
        name: "add_score",
        params: &[TEAM, whole("n", -(MOST_POINTS as i64), MOST_POINTS as i64)],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 5,
        about: "Adds to the score of a team, or takes from it; it never falls below 0.",
        run: |call, args| {
            call.request(EventRequest::AddScore {
                team: team(args, 0),
                points: i32::try_from(args.whole(1)).unwrap_or(0),
            })
        },
    },
    EventFunction {
        name: "set_stage",
        params: &[STAGE],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 10,
        about: "Goes to a stage of the event.",
        run: |call, args| {
            let stage = i16::try_from(args.whole(0)).unwrap_or(i16::MAX);
            call.request(EventRequest::SetStage(stage))
        },
    },
    EventFunction {
        name: "timer",
        params: &[name("name"), whole("seconds", 1, LONGEST_TIMER)],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 5,
        about: "Calls the hook timer after so many seconds, up to 16 timers at once. The same name starts again.",
        run: |call, args| {
            call.request(EventRequest::Timer {
                name: args.text(0).to_owned(),
                seconds: u32::try_from(args.whole(1)).unwrap_or(1),
            })
        },
    },
    EventFunction {
        name: "spawn",
        params: &[name("group")],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 20,
        about: "Brings a spawn group of the event.",
        run: |call, args| {
            call.group(args.text(0))?;
            call.request(EventRequest::Spawn(args.text(0).to_owned()))
        },
    },
    EventFunction {
        name: "despawn",
        params: &[name("group")],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 20,
        about: "Takes a spawn group of the event away, without loot.",
        run: |call, args| {
            call.group(args.text(0))?;
            call.request(EventRequest::Despawn(args.text(0).to_owned()))
        },
    },
    EventFunction {
        name: "notice",
        params: &[name("key")],
        numbers: MOST_NUMBERS,
        returns: EventReturns::Nothing,
        hooks: ALL,
        cost: 10,
        about: "Shows a text of the event to everybody in it. The numbers stand in the places {1}, {2} of the text.",
        run: |call, args| call.notice(None, args.text(0), args.numbers_from(1)),
    },
    EventFunction {
        name: "notice_team",
        params: &[TEAM, name("key")],
        numbers: MOST_NUMBERS,
        returns: EventReturns::Nothing,
        hooks: ALL,
        cost: 10,
        about: "Shows a text of the event to one team.",
        run: |call, args| call.notice(Some(team(args, 0)), args.text(1), args.numbers_from(2)),
    },
    EventFunction {
        name: "win_team",
        params: &[TEAM],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 10,
        about: "Ends the run: the team won. The first result counts; what it pays stands in the tables.",
        run: |call, args| call.request(EventRequest::Finish(Winner::Team(team(args, 0)))),
    },
    EventFunction {
        name: "win_player",
        params: &[Param {
            name: "who",
            kind: ParamKind::Player,
            default: None,
        }],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 10,
        about: "Ends the run: the player won.",
        run: |call, args| match args.player(0) {
            Some(who) => call.request(EventRequest::Finish(Winner::Player(who.character))),
            None => Ok(EventReply::Nothing),
        },
    },
    EventFunction {
        name: "draw",
        params: &[],
        numbers: 0,
        returns: EventReturns::Nothing,
        hooks: BEFORE_THE_END,
        cost: 10,
        about: "Ends the run: nobody was better.",
        run: |call, _| call.request(EventRequest::Finish(Winner::Draw)),
    },
];

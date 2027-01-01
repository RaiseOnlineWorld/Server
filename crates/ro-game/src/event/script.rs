//! The border between a running event and its Lua script (K226 (2), plan decision D2), the pattern of
//! [`crate::quest::script`].
//!
//! The instance knows only [`EventScripts`]; `ro-script` implements it with Luau and [`DataOnlyEvents`]
//! answers without any script. A plain event (`event.simple`) has no hook: its module runs it from the
//! tables and no Lua runs.
//!
//! **What a script can do is [`EventRequest`]**, a closed list, and nothing in it gives an item, gold,
//! points, experience or a claim (R-ARCH-11): a script may say who won, and the tables say what that pays.
//! The apply phase checks every request again: a group must be one of the event's own, a winner somebody who
//! is there, and after the end nothing counts any more.

use std::collections::BTreeMap;
use std::sync::Arc;

use ro_content::event::definition::PlainSetting;
use ro_content::{Nation, PlayerClass};
use ro_util::{CharacterId, NpcId};

/// The numbers a script may keep for a run.
pub const MOST_VALUES: usize = 32;
/// The timers a run may have at once.
pub const MOST_TIMERS: usize = 16;
/// The most points one request adds or takes.
pub const MOST_POINTS: i32 = 1_000;

/// The moment of a run at which its script may speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EventHook {
    /// The fight begins, or the event was attached.
    Started,
    /// A stage began.
    Stage,
    /// A timer of the script is up.
    Timer,
    /// A player came in.
    PlayerEntered,
    /// A player left, or lost the connection.
    PlayerLeft,
    /// A unit died, once for each death.
    UnitKilled,
    /// The time is up or the score is reached: who won. Without an answer the module decides by the data.
    Decide,
    /// The end is written and paid. Notices only.
    Ended,
}

impl EventHook {
    /// Every hook, in the order of the documentation.
    pub const ALL: [Self; 8] = [
        Self::Started,
        Self::Stage,
        Self::Timer,
        Self::PlayerEntered,
        Self::PlayerLeft,
        Self::UnitKilled,
        Self::Decide,
        Self::Ended,
    ];
}

/// Who won.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Winner {
    /// Team 1 (A) or 2 (B); in a dungeon the group is team 1.
    Team(u8),
    /// One player.
    Player(CharacterId),
    /// Nobody more than the other.
    Draw,
    /// The event was lost: nobody is paid.
    Nobody,
}

/// A player as a script sees it: no name, no account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptPlayer {
    /// The character, for the answer; the script never sees the number.
    pub character: CharacterId,
    /// Its team; `None` = it has none.
    pub team: Option<u8>,
    /// Its class.
    pub class: PlayerClass,
    /// Its level.
    pub level: i32,
    /// Its nation.
    pub nation: Nation,
}

/// A monster as a script sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptUnit {
    /// What it is.
    pub npc: NpcId,
    /// Whether a boss spawner placed it.
    pub is_boss: bool,
    /// The spawn group it stands in.
    pub group: String,
    /// What destroying it is worth to its destroyer's team: the `KillPoint` of its event-room point (a crystal of
    /// Crystal Fortress War, a monument of Blood Valley); 0 = nothing.
    pub kill_point: u32,
    /// The team it belongs to, whose members make nothing by it; `None` = nobody's.
    pub owner_team: Option<u8>,
    /// The spawn point it stands at (`slot_object_name`); empty without one.
    pub point: String,
}

/// What a hook is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// Nothing further ([`EventHook::Started`], [`EventHook::Decide`]).
    Run,
    /// The stage that began.
    Stage(i16),
    /// The name of the timer that is up.
    Timer(String),
    /// The player that came or left.
    Player(ScriptPlayer),
    /// The monster that died, and the player that killed it.
    Unit {
        /// The dead monster.
        unit: ScriptUnit,
        /// `None` = no player did.
        killer: Option<ScriptPlayer>,
    },
    /// How it ended.
    Result(Winner),
}

/// The copies a script reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventView {
    /// The stage; `None` = the event has none.
    pub stage: Option<i16>,
    /// Seconds until the end; `None` = it has no fixed length.
    pub seconds_left: Option<u64>,
    /// The scores of team 1 and 2.
    pub scores: [u32; 2],
    /// The players inside: all, team 1, team 2.
    pub players: [u32; 3],
    /// The living monsters of each spawn group of the event.
    pub alive: BTreeMap<String, u32>,
    /// The plain settings of the event.
    pub settings: Arc<BTreeMap<String, PlainSetting>>,
    /// The numbers the script kept.
    pub values: BTreeMap<String, i64>,
    /// What the hook is about.
    pub subject: Subject,
}

/// A text of an event in the languages it is written in. A script names it by its key; it is written in the
/// script's own `texts`, never put together from what a player wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventText {
    /// The English text: every text has one.
    pub english: Arc<str>,
    /// The other languages, by their code.
    pub others: Arc<BTreeMap<String, String>>,
    /// The whole numbers in the places `{1}`, `{2}` ….
    pub numbers: Vec<i64>,
}

impl EventText {
    /// The text for a player who reads `language` (`tr`); `None` = the server does not know. The English one
    /// stands in for a language the text is not written in.
    pub fn in_language(&self, language: Option<&str>) -> String {
        let mut text = language
            .and_then(|code| self.others.get(code))
            .map_or(&*self.english, String::as_str)
            .to_owned();
        for (place, number) in self.numbers.iter().enumerate() {
            text = text.replace(
                &format!("{{{}}}", place.saturating_add(1)),
                &number.to_string(),
            );
        }
        text
    }
}

/// What a script asks the server to do (module documentation).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventRequest {
    /// Keep a number for this run.
    SetValue {
        /// Its name.
        name: String,
        /// The number.
        value: i64,
    },
    /// Change the score of a team, never below 0.
    AddScore {
        /// 1 or 2.
        team: u8,
        /// -[`MOST_POINTS`] to [`MOST_POINTS`].
        points: i32,
    },
    /// Go to a stage of the event.
    SetStage(i16),
    /// Call [`EventHook::Timer`] after so many seconds; a timer of the same name starts again.
    Timer {
        /// Its name.
        name: String,
        /// 1 or more.
        seconds: u32,
    },
    /// Bring a spawn group of the event.
    Spawn(String),
    /// Take a spawn group of the event away, without loot.
    Despawn(String),
    /// Show a text to everybody, or to one team.
    Notice {
        /// `None` = everybody.
        team: Option<u8>,
        /// The text.
        text: EventText,
    },
    /// End the run with this result. The first one counts.
    Finish(Winner),
}

/// Why a script gave no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventScriptError {
    /// The script failed (it was logged where it failed) or its host is being rebuilt. The run goes on.
    #[error("the event script failed")]
    Failed,
    /// The script time of this tick is used up: ask again in the next tick.
    #[error("the script time of this tick is used up")]
    OverBudget,
}

/// Builds a fresh host after an error that left the old one unusable, off the tick; `None` when the build
/// failed.
pub type EventRebuild = Box<dyn FnOnce() -> Option<Box<dyn EventScripts>> + Send>;

/// The event scripts of one instance.
pub trait EventScripts: Send {
    /// A new tick starts: its script time is there again.
    fn begin_tick(&mut self);

    /// Whether the script of the event `code` has `hook`. When not, nothing is called.
    fn handles(&self, code: &str, hook: EventHook) -> bool;

    /// Asks the script of `code`.
    ///
    /// # Errors
    /// [`EventScriptError`]; nothing it asked for before it failed is kept.
    fn call(
        &mut self,
        code: &str,
        hook: EventHook,
        view: &EventView,
    ) -> Result<Vec<EventRequest>, EventScriptError>;

    /// The work that replaces this host, once after an error made it unusable.
    fn take_rebuild(&mut self) -> Option<EventRebuild> {
        None
    }
}

/// Makes the event scripts of an instance; one source for all of them, shared by the server's wiring.
pub trait EventScriptSource: Send + Sync {
    /// The scripts for one more instance.
    fn scripts(&self) -> Box<dyn EventScripts>;
}

/// No scripts at all: every event runs from its data.
#[derive(Debug, Clone, Copy, Default)]
pub struct DataOnlyEvents;

impl EventScripts for DataOnlyEvents {
    fn begin_tick(&mut self) {}

    fn handles(&self, _code: &str, _hook: EventHook) -> bool {
        false
    }

    fn call(
        &mut self,
        _code: &str,
        _hook: EventHook,
        _view: &EventView,
    ) -> Result<Vec<EventRequest>, EventScriptError> {
        Ok(Vec::new())
    }
}

impl EventScriptSource for DataOnlyEvents {
    fn scripts(&self) -> Box<dyn EventScripts> {
        Box::new(Self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written out variant by variant: a new request does not compile here until somebody has decided that
    /// it pays nothing.
    fn pays(request: &EventRequest) -> bool {
        match request {
            EventRequest::SetValue { .. }
            | EventRequest::AddScore { .. }
            | EventRequest::SetStage(_)
            | EventRequest::Timer { .. }
            | EventRequest::Spawn(_)
            | EventRequest::Despawn(_)
            | EventRequest::Notice { .. }
            | EventRequest::Finish(_) => false,
        }
    }

    #[test]
    fn no_event_request_pays_anything() {
        let text = EventText {
            english: "Wave {1}".into(),
            others: Arc::default(),
            numbers: vec![1],
        };
        let every = [
            EventRequest::SetValue {
                name: "n".to_owned(),
                value: 1,
            },
            EventRequest::AddScore { team: 1, points: 1 },
            EventRequest::SetStage(1),
            EventRequest::Timer {
                name: "t".to_owned(),
                seconds: 1,
            },
            EventRequest::Spawn("g".to_owned()),
            EventRequest::Despawn("g".to_owned()),
            EventRequest::Notice { team: None, text },
            EventRequest::Finish(Winner::Draw),
        ];
        assert_eq!(every.len(), 8, "vacuum guard: one of each");
        assert!(every.iter().all(|request| !pays(request)));
    }

    #[test]
    fn a_text_comes_in_the_players_language_or_in_english() {
        let text = EventText {
            english: "Wave {1} of {2}".into(),
            others: Arc::new([("tr".to_owned(), "{2} dalgadan {1}.".to_owned())].into()),
            numbers: vec![3, 5],
        };
        assert_eq!(text.in_language(None), "Wave 3 of 5");
        assert_eq!(text.in_language(Some("de")), "Wave 3 of 5");
        assert_eq!(text.in_language(Some("tr")), "5 dalgadan 3.");
    }
}

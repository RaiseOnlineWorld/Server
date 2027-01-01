//! The skill bar profiles of the H menu's Save/Load window on the clan socket (`character-shortcuts`; F 20690; RE-3.1
//! and its follow-ups, `docs/phase-11/re-p11-re31-*.md` on phase-4-item).
//!
//! The window (`SaveSkillProfil_C`, `SaveSkillLoadInfo_C`) keeps four profiles 1# to 4# of the socket's character on
//! the server. Its requests carry `action` `skillbar` and the operation in `type`: `save` stores `data` (one object
//! per filled shortcut, `Colum` / `slot` / `SkillID` as texts) as the profile `index`, `load` asks for every saved
//! profile, which the window lists and of which the player applies one, `delete` removes the profile `slot`. The
//! answer is the clan socket's `message` with `event` `character-shortcuts`, `type` `success` and the request's
//! `self` (`saveskillbar`, `loadskillbar` with the profiles in `results`, `skillbarremove`), or `type` `Error`, which
//! the client shows as its generic error.
//!
//! A load is the step that applies a profile: the server refuses one within 10 minutes of the last (F 20690; the
//! client has no timer, RE-3.1). The limit, the ranges and the store are the server's [`SkillBarDesk`] (ro-social owns
//! no game state, R-ARCH-5). The same event carries the stat presets (`action` `stats`, K415 (3)): a verified socket's
//! such request goes to [`crate::stat_preset`] at the same seat, its pace and its turn.
//!
//! The character is always the socket's verified one, never a key of the client.

use std::sync::{Arc, OnceLock, PoisonError};

use futures::future::BoxFuture;
use ro_protocol::socketio::{
    CharacterShortcuts, CharacterShortcutsError, CharacterShortcutsProfiles,
    CharacterShortcutsRemoved, CharacterShortcutsSaved,
};
use ro_util::Clock;
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;
use tokio::sync::Mutex;

use crate::actor::ClanCharacter;
use crate::chat::limit::{ChatLimits, Limiter};
use crate::sio::{self, SioTap};
use crate::stat_preset::{self, StatPresetDesk, StatPresetSlot};
use crate::violation::SocialViolation;

const SERVICE: &str = "clan";

/// The `action` of the skill bar window (`ActionValue`, and the literal of `Delete`).
pub(crate) const SKILL_BAR_ACTION: &str = "skillbar";

/// The `type` and `self` of a save (`FuncSaveShorcutsEmit`).
pub(crate) const SAVE_TYPE: &str = "save";
pub(crate) const SAVE_ROUTE: &str = "saveskillbar";

/// The `type` and `self` of a load (`Load`).
pub(crate) const LOAD_TYPE: &str = "load";
pub(crate) const LOAD_ROUTE: &str = "loadskillbar";

/// The `type` and `self` of a delete (`Delete`).
pub(crate) const DELETE_TYPE: &str = "delete";
pub(crate) const DELETE_ROUTE: &str = "skillbarremove";

/// The keys of one shortcut of `data` (`CreateShortCutObject`): the bar, the place in it, the skill.
const BAR_KEY: &str = "Colum";
const PLACE_KEY: &str = "slot";
const SKILL_KEY: &str = "SkillID";

/// `SkillID` of an empty place (`SKILLSHOTCUT.SkillID` 0): not stored.
pub(crate) const EMPTY_SKILL: i32 = 0;

/// One shortcut of a profile, as the client named it. The ranges are the desk's to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillBarShortcut {
    /// The bar (`Colum`).
    pub bar: u8,
    /// The place in the bar (`slot`).
    pub place: u8,
    /// The skill (`SkillID`), never [`EMPTY_SKILL`].
    pub skill: i32,
}

/// One saved profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillBarProfile {
    /// The profile, 1 to 4.
    pub profile: u8,
    /// Its shortcuts.
    pub shortcuts: Vec<SkillBarShortcut>,
}

/// Why the server's desk refused a request. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillBarRefusal {
    /// A load within 10 minutes of the last one (F 20690).
    TooSoon,
    /// A profile, bar or place outside the window's, too many shortcuts or one place twice.
    OutOfRange,
    /// A shortcut names a skill the build does not have.
    UnknownSkill,
    /// The profiles could not be read or written now (the server logs why).
    Unavailable,
}

impl SkillBarRefusal {
    /// The log label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TooSoon => "too_soon",
            Self::OutOfRange => "out_of_range",
            Self::UnknownSkill => "unknown_skill",
            Self::Unavailable => "unavailable",
        }
    }
}

/// What the skill bar window asks of the server (implemented by `ro_server::skill_bar_desk::SkillBarProfiles`). The
/// character is the socket's verified one.
pub trait SkillBarDesk: Send + Sync + 'static {
    /// The saved profiles of `character`, by profile: the load, which the desk refuses too soon after the last.
    fn load(&self, character: i64) -> BoxFuture<'_, Result<Vec<SkillBarProfile>, SkillBarRefusal>>;

    /// Stores `shortcuts` as the profile `profile` of `character`, in place of what it held.
    fn save(
        &self,
        character: i64,
        profile: u8,
        shortcuts: Vec<SkillBarShortcut>,
    ) -> BoxFuture<'_, Result<(), SkillBarRefusal>>;

    /// Removes the profile `profile` of `character`.
    fn remove(&self, character: i64, profile: u8) -> BoxFuture<'_, Result<(), SkillBarRefusal>>;
}

/// Where the server puts its [`SkillBarDesk`] (`SocialServer::open_skill_bars`); empty until then.
pub(crate) type SkillBarSlot = Arc<OnceLock<Arc<dyn SkillBarDesk>>>;

/// What a request asks, once judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Store a profile.
    Save {
        /// The profile as the client named it.
        profile: u8,
        /// Its filled shortcuts.
        shortcuts: Vec<SkillBarShortcut>,
    },
    /// The saved profiles.
    Load,
    /// Remove a profile.
    Remove(u8),
}

impl Ask {
    /// The `self` of the answer.
    pub(crate) fn route(&self) -> &'static str {
        match self {
            Self::Save { .. } => SAVE_ROUTE,
            Self::Load => LOAD_ROUTE,
            Self::Remove(_) => DELETE_ROUTE,
        }
    }
}

/// Why a request of the window is not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The socket has no verified character.
    Unbound,
    /// Not the skill bar window (the stat presets among them), or a `type` and `self` it does not send together.
    ActionUnresolved,
    /// A save or delete whose profile, or a save whose `data`, is not the window's form; answered as an error to the
    /// request's `self`.
    Malformed(&'static str),
    /// The server has not opened the desk; answered as an error.
    Closed(&'static str),
    /// The desk refused it; answered as an error.
    Desk(&'static str, SkillBarRefusal),
}

impl Refusal {
    /// The log label.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::ActionUnresolved => "action_unresolved",
            Self::Malformed(_) => "malformed",
            Self::Closed(_) => "desk_closed",
            Self::Desk(_, refusal) => refusal.as_str(),
        }
    }

    /// The `self` of the error answer; `None` for a request that gets no answer.
    pub(crate) fn route(self) -> Option<&'static str> {
        match self {
            Self::Unbound | Self::ActionUnresolved => None,
            Self::Malformed(route) | Self::Closed(route) | Self::Desk(route, _) => Some(route),
        }
    }
}

/// Whether `event` is this module's.
pub(crate) fn takes(event: &str) -> bool {
    event == CharacterShortcuts::EVENT
}

/// A profile number as the client writes it: a text of a byte.
fn profile_of(text: Option<&str>) -> Option<u8> {
    text?.parse().ok()
}

/// The filled shortcuts of `data`: each element an object of three texts; `None` for any other form.
pub(crate) fn shortcuts_of(data: &[Value]) -> Option<Vec<SkillBarShortcut>> {
    let mut shortcuts = Vec::with_capacity(data.len());
    for element in data {
        let text = |key: &str| element.get(key).and_then(Value::as_str);
        let bar = text(BAR_KEY)?.parse().ok()?;
        let place = text(PLACE_KEY)?.parse().ok()?;
        let skill: i32 = text(SKILL_KEY)?.parse().ok()?;
        if skill != EMPTY_SKILL {
            shortcuts.push(SkillBarShortcut { bar, place, skill });
        }
    }
    Some(shortcuts)
}

/// What `request` from a socket verified for `bound` asks.
pub(crate) fn judge(
    request: &CharacterShortcuts,
    bound: Option<&ClanCharacter>,
) -> Result<Ask, Refusal> {
    if bound.is_none() {
        return Err(Refusal::Unbound);
    }
    if request.action != SKILL_BAR_ACTION {
        return Err(Refusal::ActionUnresolved);
    }
    match (request.operation.as_str(), request.route.as_str()) {
        (SAVE_TYPE, SAVE_ROUTE) => {
            let profile = profile_of(request.index.as_deref());
            match (profile, shortcuts_of(&request.shortcuts)) {
                (Some(profile), Some(shortcuts)) => Ok(Ask::Save { profile, shortcuts }),
                _ => Err(Refusal::Malformed(SAVE_ROUTE)),
            }
        }
        (LOAD_TYPE, LOAD_ROUTE) => Ok(Ask::Load),
        (DELETE_TYPE, DELETE_ROUTE) => profile_of(request.slot.as_deref())
            .map(Ask::Remove)
            .ok_or(Refusal::Malformed(DELETE_ROUTE)),
        _ => Err(Refusal::ActionUnresolved),
    }
}

/// The `results` of a load: one object per saved profile, the shortcuts as the client sends them.
pub(crate) fn load_results(profiles: &[SkillBarProfile]) -> Vec<Value> {
    profiles
        .iter()
        .map(|profile| {
            let data: Vec<Value> = profile
                .shortcuts
                .iter()
                .map(|s| {
                    json!({
                        BAR_KEY: s.bar.to_string(),
                        PLACE_KEY: s.place.to_string(),
                        SKILL_KEY: s.skill.to_string(),
                    })
                })
                .collect();
            json!({
                "self": LOAD_ROUTE,
                "slot": profile.profile,
                "data": data,
            })
        })
        .collect()
}

/// The requests of a socket (ours, `guessed`, as the tickets' P9-595): 2 a second on average, bursts of 12. Only the
/// rate fields are used.
const RATE: ChatLimits = ChatLimits {
    messages_per_s: 2,
    burst: 12,
    max_text_chars: 0,
};

/// A clan socket's place at the skill bar desk.
pub(crate) struct SkillBarSeat {
    /// The server's desk, once it opened it.
    desk: SkillBarSlot,
    /// The server's stat preset desk, once it opened it.
    presets: StatPresetSlot,
    /// The socket's requests are served one after the other.
    turn: Mutex<()>,
    /// The pace of the socket's requests: each one reads or writes the database.
    pace: std::sync::Mutex<Limiter>,
    /// The time of the pace (R-ARCH-8: injected, never read from the system here).
    clock: Arc<dyn Clock>,
}

impl SkillBarSeat {
    /// The seat of a new socket at `desk` and `presets`, its pace timed by `clock`.
    pub(crate) fn new(desk: SkillBarSlot, presets: StatPresetSlot, clock: Arc<dyn Clock>) -> Self {
        Self {
            desk,
            presets,
            turn: Mutex::new(()),
            pace: std::sync::Mutex::new(Limiter::new(&RATE, clock.now())),
            clock,
        }
    }

    /// Whether the socket's next request comes within [`RATE`] now.
    fn paced(&self) -> bool {
        self.pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(&RATE, self.clock.now())
    }

    /// Whether the socket's next request comes within [`RATE`]; a flood is recorded.
    pub(crate) fn in_time(&self, socket: &SocketRef) -> bool {
        let is_in_time = self.paced();
        if !is_in_time {
            SocialViolation::Flood.record(SERVICE, &socket.id, "skill bar requests");
        }
        is_in_time
    }
}

/// Handles a `character-shortcuts` request of `socket`, verified for `bound`, at `seat`.
pub(crate) async fn on_event(
    tap: &SioTap,
    socket: &SocketRef,
    payload: Value,
    bound: Option<&ClanCharacter>,
    seat: &SkillBarSeat,
) {
    let Some(request) =
        sio::decode::<CharacterShortcuts>(tap, SERVICE, CharacterShortcuts::EVENT, payload)
    else {
        return;
    };
    if request.action == stat_preset::STATS_ACTION
        && let Some(character) = bound
    {
        let _turn = seat.turn.lock().await;
        let desk: Option<&dyn StatPresetDesk> = seat.presets.get().map(|desk| &**desk);
        stat_preset::serve(tap, socket, &request, character.id, desk).await;
        return;
    }
    let (ask, character) = match (judge(&request, bound), bound) {
        (Ok(ask), Some(character)) => (ask, character),
        (judged, _) => {
            let refusal = judged.err().unwrap_or(Refusal::Unbound);
            if refusal == Refusal::Unbound {
                SocialViolation::Unbound.record(
                    SERVICE,
                    &socket.id,
                    "character-shortcuts of a socket without a verified character",
                );
            }
            refuse(tap, socket, refusal);
            return;
        }
    };
    let route = ask.route();
    let Some(desk) = seat.desk.get() else {
        refuse(tap, socket, Refusal::Closed(route));
        return;
    };
    let desk: &dyn SkillBarDesk = &**desk;
    let _turn = seat.turn.lock().await;
    let done = match ask {
        Ask::Save { profile, shortcuts } => {
            desk.save(character.id, profile, shortcuts).await.map(|()| {
                let reply = CharacterShortcutsSaved::new();
                sio::emit(tap, socket, SERVICE, CharacterShortcutsSaved::EVENT, &reply);
            })
        }
        Ask::Load => desk.load(character.id).await.map(|profiles| {
            let reply = CharacterShortcutsProfiles::new(load_results(&profiles));
            sio::emit(
                tap,
                socket,
                SERVICE,
                CharacterShortcutsProfiles::EVENT,
                &reply,
            );
        }),
        Ask::Remove(profile) => desk.remove(character.id, profile).await.map(|()| {
            let reply = CharacterShortcutsRemoved::new();
            sio::emit(
                tap,
                socket,
                SERVICE,
                CharacterShortcutsRemoved::EVENT,
                &reply,
            );
        }),
    };
    if let Err(refusal) = done {
        refuse(tap, socket, Refusal::Desk(route, refusal));
    }
}

/// Logs `refusal` and answers it as an error to its `self`, if it gets an answer.
fn refuse(tap: &SioTap, socket: &SocketRef, refusal: Refusal) {
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        event = CharacterShortcuts::EVENT,
        refusal = refusal.as_str(),
        "skill bar request refused"
    );
    if let Some(route) = refusal.route() {
        let reply = CharacterShortcutsError::new(route.to_owned());
        sio::emit(tap, socket, SERVICE, CharacterShortcutsError::EVENT, &reply);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::panic, reason = "tests")]

    use ro_protocol::socketio::CharacterShortcuts;
    use serde_json::{Value, json};

    use super::{
        Ask, Refusal, SkillBarProfile, SkillBarShortcut, judge, load_results, shortcuts_of, takes,
    };
    use crate::actor::ClanCharacter;

    fn tester() -> ClanCharacter {
        ClanCharacter {
            id: 4242,
            user_id: 77,
            name: "Tester".to_owned(),
            level: 60,
            loyalty: 0,
            loyalty_monthly: 0,
            clan_id: -1,
            nation: 1,
            class: 101,
            race: 1,
            awake_level: 0,
        }
    }

    fn request(payload: Value) -> CharacterShortcuts {
        serde_json::from_value(payload).unwrap()
    }

    fn shortcut(bar: u8, place: u8, skill: i32) -> SkillBarShortcut {
        SkillBarShortcut { bar, place, skill }
    }

    /// The three requests of the window, as its Blueprints build them (RE-3.1 follow-ups).
    #[test]
    fn the_windows_requests_are_judged() {
        let me = tester();
        assert!(takes("character-shortcuts"));
        let save = request(json!({
            "action": "skillbar", "type": "save", "index": "2", "self": "saveskillbar",
            "data": [
                {"Colum": "0", "slot": "3", "SkillID": "101001"},
                {"Colum": "4", "slot": "9", "SkillID": "0"},
                {"Colum": "7", "slot": "0", "SkillID": "101002"},
            ],
        }));
        assert_eq!(
            judge(&save, Some(&me)),
            Ok(Ask::Save {
                profile: 2,
                shortcuts: vec![shortcut(0, 3, 101_001), shortcut(7, 0, 101_002)],
            }),
            "an empty place is not kept"
        );
        let load = request(json!({"action": "skillbar", "type": "load", "self": "loadskillbar"}));
        assert_eq!(judge(&load, Some(&me)), Ok(Ask::Load));
        let delete = request(json!({
            "action": "skillbar", "type": "delete", "slot": "4", "self": "skillbarremove",
        }));
        assert_eq!(judge(&delete, Some(&me)), Ok(Ask::Remove(4)));
        assert_eq!(judge(&load, None), Err(Refusal::Unbound));
    }

    /// The stat presets (served by `stat_preset` before the skill bar judges), a pair the window does not send and a
    /// form that is not the window's.
    #[test]
    fn other_requests_are_refused() {
        let me = tester();
        let stats = request(json!({
            "action": "stats", "type": "load", "self": "statsload", "slot": "1",
        }));
        assert_eq!(judge(&stats, Some(&me)), Err(Refusal::ActionUnresolved));
        assert_eq!(Refusal::ActionUnresolved.route(), None, "no answer");
        let crossed =
            request(json!({"action": "skillbar", "type": "load", "self": "saveskillbar"}));
        assert_eq!(judge(&crossed, Some(&me)), Err(Refusal::ActionUnresolved));
        let no_index = request(json!({
            "action": "skillbar", "type": "save", "self": "saveskillbar", "data": [],
        }));
        assert_eq!(
            judge(&no_index, Some(&me)),
            Err(Refusal::Malformed("saveskillbar"))
        );
        let number = request(json!({
            "action": "skillbar", "type": "save", "index": "1", "self": "saveskillbar",
            "data": [{"Colum": 0, "slot": "3", "SkillID": "101001"}],
        }));
        assert_eq!(
            judge(&number, Some(&me)),
            Err(Refusal::Malformed("saveskillbar"))
        );
        let bad_slot = request(json!({
            "action": "skillbar", "type": "delete", "slot": "x", "self": "skillbarremove",
        }));
        assert_eq!(
            judge(&bad_slot, Some(&me)),
            Err(Refusal::Malformed("skillbarremove"))
        );
        assert_eq!(
            Refusal::Malformed("skillbarremove").route(),
            Some("skillbarremove")
        );
        assert_eq!(
            shortcuts_of(&[json!({"Colum": "300", "slot": "1", "SkillID": "5"})]),
            None
        );
    }

    /// The load's `results`: one object per saved profile, the shortcuts as texts, as the save sent them.
    #[test]
    fn the_load_answers_every_saved_profile() {
        let profiles = [
            SkillBarProfile {
                profile: 1,
                shortcuts: vec![shortcut(0, 3, 101_001)],
            },
            SkillBarProfile {
                profile: 4,
                shortcuts: vec![shortcut(7, 0, 101_002), shortcut(7, 1, 101_003)],
            },
        ];
        assert_eq!(
            load_results(&profiles),
            [
                json!({"self": "loadskillbar", "slot": 1, "data": [
                    {"Colum": "0", "slot": "3", "SkillID": "101001"},
                ]}),
                json!({"self": "loadskillbar", "slot": 4, "data": [
                    {"Colum": "7", "slot": "0", "SkillID": "101002"},
                    {"Colum": "7", "slot": "1", "SkillID": "101003"},
                ]}),
            ]
        );
    }

    /// social-desks-4 (R-ARCH-8): the pace of a seat runs on the injected clock, so it can be driven: a burst of
    /// [`super::RATE`], then one request each 500 ms (2 a second).
    #[test]
    fn the_pace_of_a_seat_follows_its_clock() {
        use std::sync::{Arc, OnceLock};
        use std::time::Duration;

        use ro_util::ManualClock;

        let clock = Arc::new(ManualClock::new(0));
        let seat = super::SkillBarSeat::new(
            Arc::new(OnceLock::new()),
            Arc::new(OnceLock::new()),
            clock.clone(),
        );
        let burst = usize::try_from(super::RATE.burst).unwrap();
        assert_eq!(
            (0..burst).filter(|_| seat.paced()).count(),
            burst,
            "vacuum guard: the burst passes"
        );
        assert!(!seat.paced(), "the burst is used up");
        clock.advance(Duration::from_millis(499));
        assert!(!seat.paced(), "not before 500 ms of the clock");
        clock.advance(Duration::from_millis(1));
        assert!(seat.paced(), "one more after 500 ms of the clock");
    }
}

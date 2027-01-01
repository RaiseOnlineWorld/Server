//! The stat presets of the H menu's Save/Load window on the clan socket (`character-shortcuts` with `action` `stats`;
//! K415 (3); RE A3 `docs/phase-11/re-p11-a3-stats-preset-form.md` and `re-p11-batch17b-shortcuts-reply-shape.md`
//! on phase-4-item, 629f3ae50 and af8fe7df3).
//!
//! The window (`SaveLoadProfil_C`, `SaveLoadInfo_C`) keeps four presets 1# to 4# of the socket's character on the
//! server. `type` `save` stores the one allocation of `data` (`str`, `sta`, `dex`, `cha`, `int` as texts) as the
//! preset `index`, with the fixed `self` `save`; `loads` asks for every saved preset; `delete` removes the preset
//! `slot`. Load and delete pass a `self` of their caller, which the answer writes back. The answers are the clan
//! socket's `message` with `event` `character-shortcuts`, `type` `success` and that `self` (the load's with the
//! presets in `results`, an entry per saved preset only: the client loops over the real length), or `type` `Error`.
//!
//! The server keeps the values as they came: it does not judge a preset when it is stored, only the ordinary stat
//! commit does when the player applies one. No load limit is known for the presets (the 10 minutes of F 20690 are the
//! skill bar's). The limits and the store are the server's [`StatPresetDesk`] (ro-social owns no game state,
//! R-ARCH-5); the requests share the skill bar's seat, its pace and its turn ([`crate::skill_bar`]).
//!
//! The character is always the socket's verified one, never a key of the client.

use std::sync::{Arc, OnceLock};

use futures::future::BoxFuture;
use ro_protocol::socketio::{
    CharacterShortcuts, CharacterShortcutsError, CharacterShortcutsPresetRemoved,
    CharacterShortcutsPresetSaved, CharacterShortcutsPresets,
};
use serde_json::{Value, json};
use socketioxide::extract::SocketRef;

use crate::sio::{self, SioTap};

const SERVICE: &str = "clan";

/// The `action` of the stat preset window (`ActionValue` `stats`).
pub(crate) const STATS_ACTION: &str = "stats";

/// The `type` and the fixed `self` of a save (`FuncShortcustDataEmit`).
pub(crate) const SAVE_TYPE: &str = "save";
pub(crate) const SAVE_ROUTE: &str = "save";

/// The `type` of a load (`FuncShorcutsLoadsEmit`): plural, unlike the skill bar's `load`.
pub(crate) const LOAD_TYPE: &str = "loads";

/// The `type` of a delete (`Delete`).
pub(crate) const DELETE_TYPE: &str = "delete";

/// The keys of the allocation, in the window's order: strength, stamina, dexterity, charisma, intelligence.
const STAT_KEYS: [&str; 5] = ["str", "sta", "dex", "cha", "int"];

/// The longest `self` the server writes back (ours, `guessed`: the window's own values are short words). A longer one
/// is not the window's and gets no answer.
pub(crate) const ROUTE_MAX_CHARS: usize = 64;

/// The five values of a preset, as the client sent them (at least 0 each).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetStats {
    /// `str`.
    pub strength: i16,
    /// `sta`.
    pub stamina: i16,
    /// `dex`.
    pub dexterity: i16,
    /// `cha`.
    pub charisma: i16,
    /// `int`.
    pub intelligence: i16,
}

impl PresetStats {
    /// The values in the order of [`STAT_KEYS`].
    fn in_key_order(self) -> [i16; 5] {
        [
            self.strength,
            self.stamina,
            self.dexterity,
            self.charisma,
            self.intelligence,
        ]
    }
}

/// One stat preset of a character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatPreset {
    /// The preset as the client named it; the desk checks it is 1 to 4.
    pub profile: u8,
    /// Its values.
    pub stats: PresetStats,
}

/// Why the server's desk refused a request. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetRefusal {
    /// A preset outside 1 to 4, or a value below 0.
    OutOfRange,
    /// The presets could not be read or written now (the server logs why).
    Unavailable,
}

impl PresetRefusal {
    /// The log label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutOfRange => "out_of_range",
            Self::Unavailable => "unavailable",
        }
    }
}

/// What the stat preset window asks of the server (implemented by `ro_server::stat_preset_desk::StatPresets`). The
/// character is the socket's verified one.
pub trait StatPresetDesk: Send + Sync + 'static {
    /// The saved presets of `character`, by preset.
    fn load(&self, character: i64) -> BoxFuture<'_, Result<Vec<StatPreset>, PresetRefusal>>;

    /// Stores `preset` for `character`, in place of what its preset held.
    fn save(&self, character: i64, preset: StatPreset) -> BoxFuture<'_, Result<(), PresetRefusal>>;

    /// Removes the preset `profile` of `character`.
    fn remove(&self, character: i64, profile: u8) -> BoxFuture<'_, Result<(), PresetRefusal>>;
}

/// Where the server puts its [`StatPresetDesk`] (`SocialServer::open_stat_presets`); empty until then.
pub(crate) type StatPresetSlot = Arc<OnceLock<Arc<dyn StatPresetDesk>>>;

/// What a request asks, once judged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ask {
    /// Store a preset.
    Save(StatPreset),
    /// The saved presets; the `self` to write back.
    Load(String),
    /// Remove a preset; the `self` to write back.
    Remove(u8, String),
}

impl Ask {
    /// The `self` of the answer.
    fn route(&self) -> String {
        match self {
            Self::Save(_) => SAVE_ROUTE.to_owned(),
            Self::Load(route) | Self::Remove(_, route) => route.clone(),
        }
    }
}

/// Why a request of the window is not carried out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A `type` the window does not send, a save with another `self`, or a `self` that is empty or too long: no
    /// answer.
    NotTheWindows,
    /// A save whose preset or `data`, or a delete whose preset, is not the window's form; answered as an error to the
    /// request's `self`.
    Malformed(String),
    /// The server has not opened the desk; answered as an error.
    Closed(String),
    /// The desk refused it; answered as an error.
    Desk(String, PresetRefusal),
}

impl Refusal {
    /// The log label.
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::NotTheWindows => "not_the_windows",
            Self::Malformed(_) => "malformed",
            Self::Closed(_) => "desk_closed",
            Self::Desk(_, refusal) => refusal.as_str(),
        }
    }

    /// The `self` of the error answer; `None` for a request that gets no answer.
    pub(crate) fn route(&self) -> Option<&str> {
        match self {
            Self::NotTheWindows => None,
            Self::Malformed(route) | Self::Closed(route) | Self::Desk(route, _) => Some(route),
        }
    }
}

/// A preset number as the client writes it: a text of a byte.
fn profile_of(text: Option<&str>) -> Option<u8> {
    text?.parse().ok()
}

/// The allocation of `data`: exactly one object of the five texts, each a whole number of at least 0; `None` for
/// any other form.
pub(crate) fn stats_of(data: &[Value]) -> Option<PresetStats> {
    let [element] = data else {
        return None;
    };
    let value = |key: &str| -> Option<i16> {
        let number: i16 = element.get(key)?.as_str()?.parse().ok()?;
        (number >= 0).then_some(number)
    };
    let [strength, stamina, dexterity, charisma, intelligence] = STAT_KEYS;
    Some(PresetStats {
        strength: value(strength)?,
        stamina: value(stamina)?,
        dexterity: value(dexterity)?,
        charisma: value(charisma)?,
        intelligence: value(intelligence)?,
    })
}

/// What `request` (`action` [`STATS_ACTION`]) asks.
pub(crate) fn judge(request: &CharacterShortcuts) -> Result<Ask, Refusal> {
    let route = request.route.as_str();
    if route.is_empty() || route.chars().count() > ROUTE_MAX_CHARS {
        return Err(Refusal::NotTheWindows);
    }
    match request.operation.as_str() {
        SAVE_TYPE if route == SAVE_ROUTE => {
            let profile = profile_of(request.index.as_deref());
            match (profile, stats_of(&request.shortcuts)) {
                (Some(profile), Some(stats)) => Ok(Ask::Save(StatPreset { profile, stats })),
                _ => Err(Refusal::Malformed(route.to_owned())),
            }
        }
        LOAD_TYPE => Ok(Ask::Load(route.to_owned())),
        DELETE_TYPE => profile_of(request.slot.as_deref())
            .map(|profile| Ask::Remove(profile, route.to_owned()))
            .ok_or_else(|| Refusal::Malformed(route.to_owned())),
        _ => Err(Refusal::NotTheWindows),
    }
}

/// The `results` of a load: one object per saved preset, the values as texts, as the save sent them.
pub(crate) fn load_results(presets: &[StatPreset], route: &str) -> Vec<Value> {
    presets
        .iter()
        .map(|preset| {
            let data: serde_json::Map<String, Value> = STAT_KEYS
                .iter()
                .zip(preset.stats.in_key_order())
                .map(|(key, value)| ((*key).to_owned(), Value::String(value.to_string())))
                .collect();
            json!({
                "self": route,
                "slot": preset.profile,
                "data": data,
            })
        })
        .collect()
}

/// Serves `request` (`action` [`STATS_ACTION`]) of `socket`, verified for `character`, at `desk` (`None`: the server
/// has not opened it). The caller holds the socket's turn.
pub(crate) async fn serve(
    tap: &SioTap,
    socket: &SocketRef,
    request: &CharacterShortcuts,
    character: i64,
    desk: Option<&dyn StatPresetDesk>,
) {
    let ask = match judge(request) {
        Ok(ask) => ask,
        Err(refusal) => {
            refuse(tap, socket, &refusal);
            return;
        }
    };
    let route = ask.route();
    let Some(desk) = desk else {
        refuse(tap, socket, &Refusal::Closed(route));
        return;
    };
    let done = match ask {
        Ask::Save(preset) => desk.save(character, preset).await.map(|()| {
            let reply = CharacterShortcutsPresetSaved::new();
            sio::emit(
                tap,
                socket,
                SERVICE,
                CharacterShortcutsPresetSaved::EVENT,
                &reply,
            );
        }),
        Ask::Load(echo) => desk.load(character).await.map(|presets| {
            let results = load_results(&presets, &echo);
            let reply = CharacterShortcutsPresets::new(echo, results);
            sio::emit(
                tap,
                socket,
                SERVICE,
                CharacterShortcutsPresets::EVENT,
                &reply,
            );
        }),
        Ask::Remove(profile, echo) => desk.remove(character, profile).await.map(|()| {
            let reply = CharacterShortcutsPresetRemoved::new(echo);
            sio::emit(
                tap,
                socket,
                SERVICE,
                CharacterShortcutsPresetRemoved::EVENT,
                &reply,
            );
        }),
    };
    if let Err(refusal) = done {
        refuse(tap, socket, &Refusal::Desk(route, refusal));
    }
}

/// Logs `refusal` and answers it as an error to its `self`, if it gets an answer.
fn refuse(tap: &SioTap, socket: &SocketRef, refusal: &Refusal) {
    tracing::debug!(
        service = SERVICE,
        sid = %socket.id,
        event = CharacterShortcuts::EVENT,
        refusal = refusal.as_str(),
        "stat preset request refused"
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
        Ask, PresetStats, ROUTE_MAX_CHARS, Refusal, StatPreset, judge, load_results, stats_of,
    };

    fn request(payload: Value) -> CharacterShortcuts {
        serde_json::from_value(payload).unwrap()
    }

    const STATS: PresetStats = PresetStats {
        strength: 150,
        stamina: 60,
        dexterity: 45,
        charisma: 0,
        intelligence: 20,
    };

    fn allocation() -> Value {
        json!([{"str": "150", "sta": "60", "dex": "45", "cha": "0", "int": "20"}])
    }

    /// The three requests of the window, as its Blueprints build them (RE A3, af8fe7df3): the save's fixed `self`
    /// `save`, the load's plural `type` and the caller's `self` of the load and the delete.
    // covers: socketio:clan.c2s.character_shortcuts
    #[test]
    fn the_windows_requests_are_judged() {
        let save = request(json!({
            "action": "stats", "type": "save", "index": "3", "self": "save", "data": allocation(),
        }));
        assert_eq!(
            judge(&save),
            Ok(Ask::Save(StatPreset {
                profile: 3,
                stats: STATS
            }))
        );
        let load = request(json!({"action": "stats", "type": "loads", "self": "statsload"}));
        assert_eq!(judge(&load), Ok(Ask::Load("statsload".to_owned())));
        let delete = request(json!({
            "action": "stats", "type": "delete", "slot": "2", "self": "statsdelete",
        }));
        assert_eq!(judge(&delete), Ok(Ask::Remove(2, "statsdelete".to_owned())));
    }

    /// A pair the window does not send and the forms it does not build: the skill bar's singular `load`, a save to
    /// another `self`, an echo too long, an allocation of numbers, of two objects, with a key missing or below 0.
    #[test]
    fn other_requests_are_refused() {
        for (what, payload) in [
            (
                "singular load",
                json!({"action": "stats", "type": "load", "self": "x"}),
            ),
            (
                "save to another self",
                json!({"action": "stats", "type": "save", "index": "1", "self": "saveskillbar", "data": allocation()}),
            ),
            (
                "an empty self",
                json!({"action": "stats", "type": "loads", "self": ""}),
            ),
            (
                "a self too long",
                json!({"action": "stats", "type": "loads", "self": "x".repeat(ROUTE_MAX_CHARS + 1)}),
            ),
        ] {
            assert_eq!(
                judge(&request(payload)),
                Err(Refusal::NotTheWindows),
                "{what}"
            );
        }
        assert_eq!(Refusal::NotTheWindows.route(), None, "no answer");
        let longest = request(json!({
            "action": "stats", "type": "loads", "self": "x".repeat(ROUTE_MAX_CHARS),
        }));
        assert!(judge(&longest).is_ok(), "vacuum guard: the longest echo");
        let no_index = request(json!({
            "action": "stats", "type": "save", "self": "save", "data": allocation(),
        }));
        assert_eq!(judge(&no_index), Err(Refusal::Malformed("save".to_owned())));
        let bad_slot = request(json!({
            "action": "stats", "type": "delete", "slot": "x", "self": "statsdelete",
        }));
        assert_eq!(
            judge(&bad_slot),
            Err(Refusal::Malformed("statsdelete".to_owned()))
        );
        assert_eq!(
            Refusal::Malformed("statsdelete".to_owned()).route(),
            Some("statsdelete")
        );
        let full = json!({"str": "1", "sta": "2", "dex": "3", "cha": "4", "int": "5"});
        assert!(
            stats_of(std::slice::from_ref(&full)).is_some(),
            "vacuum guard"
        );
        for (what, data) in [
            ("none", vec![]),
            ("two", vec![full.clone(), full.clone()]),
            (
                "a number",
                vec![json!({"str": 1, "sta": "2", "dex": "3", "cha": "4", "int": "5"})],
            ),
            (
                "a key missing",
                vec![json!({"str": "1", "sta": "2", "dex": "3", "cha": "4"})],
            ),
            (
                "below 0",
                vec![json!({"str": "-1", "sta": "2", "dex": "3", "cha": "4", "int": "5"})],
            ),
            (
                "too big",
                vec![json!({"str": "40000", "sta": "2", "dex": "3", "cha": "4", "int": "5"})],
            ),
        ] {
            assert_eq!(stats_of(&data), None, "{what}");
        }
    }

    /// The load's `results`: one object per saved preset with the request's `self`, the preset as a number and the
    /// values as texts in an object (af8fe7df3: `GetObjectField("data")`, `GetNumberField("slot")`).
    // covers: socketio:clan.s2c.character_shortcuts_presets
    #[test]
    fn the_load_answers_every_saved_preset() {
        let presets = [
            StatPreset {
                profile: 1,
                stats: STATS,
            },
            StatPreset {
                profile: 4,
                stats: PresetStats {
                    strength: 255,
                    ..STATS
                },
            },
        ];
        assert_eq!(
            load_results(&presets, "statsload"),
            [
                json!({"self": "statsload", "slot": 1, "data": {
                    "str": "150", "sta": "60", "dex": "45", "cha": "0", "int": "20",
                }}),
                json!({"self": "statsload", "slot": 4, "data": {
                    "str": "255", "sta": "60", "dex": "45", "cha": "0", "int": "20",
                }}),
            ]
        );
        assert!(load_results(&[], "statsload").is_empty(), "nothing saved");
    }
}

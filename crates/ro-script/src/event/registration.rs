//! `event.simple` and `event.define`: the entry of an event, which works twice like the entry of a quest
//! (`crate::api::registration`): it registers the event while the files are loaded, and hands its function
//! over when a hook runs.

use std::collections::BTreeMap;
use std::sync::Arc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use ro_game::event::script::EventHook;

use super::event_hook_name;
use super::functions::{
    EventCall, EventFunction, EventReply, NAME_CHARS, ScriptText, Texts, event_functions,
};
use crate::api::arguments::{Args, text_of};
use crate::api::{ApiError, add_constants};
use crate::library::close;
use crate::stage::StageCell;

/// The field of a definition with the texts.
const TEXTS: &str = "texts";
/// The language every text has.
const ENGLISH: &str = "en";
/// The most texts of an event. `guessed`: ours.
const MOST_TEXTS: usize = 64;
/// The longest text, in characters. `guessed`: ours, no source has a limit.
const TEXT_CHARS: usize = 200;

/// The hooks a script defines, one bit each.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct EventHooks(u8);

impl EventHooks {
    const fn bit(hook: EventHook) -> u8 {
        match hook {
            EventHook::Started => 1,
            EventHook::Stage => 1 << 1,
            EventHook::Timer => 1 << 2,
            EventHook::PlayerEntered => 1 << 3,
            EventHook::PlayerLeft => 1 << 4,
            EventHook::UnitKilled => 1 << 5,
            EventHook::Decide => 1 << 6,
            EventHook::Ended => 1 << 7,
        }
    }

    pub(crate) const fn contains(self, hook: EventHook) -> bool {
        self.0 & Self::bit(hook) != 0
    }
}

/// What `event.define` declared.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EventDefinition {
    pub(crate) hooks: EventHooks,
    pub(crate) texts: Arc<Texts>,
}

/// One `event.simple` or `event.define` of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EventRegistration {
    pub(crate) code: String,
    /// `None` for an event without hooks.
    pub(crate) special: Option<EventDefinition>,
}

/// The work in progress in the VM of the events.
#[derive(Default)]
pub(crate) enum EventStage {
    /// None.
    #[default]
    Idle,
    /// A file is loaded: its registrations are collected.
    Registering(Vec<EventRegistration>),
    /// An event's file runs again: `event.define` of that event hands its function over.
    Entering {
        code: String,
        hook: EventHook,
        found: Option<Function>,
    },
    /// A hook runs.
    Running(EventCall),
}

/// Adds the constants and `event` to the environment and returns `ev`, which only a hook gets.
pub(crate) fn install(
    lua: &Lua,
    environment: &Table,
    stage: &Arc<StageCell<EventStage>>,
) -> mlua::Result<Table> {
    add_constants(lua, environment)?;
    let event = lua.create_table()?;
    let cell = Arc::clone(stage);
    event.raw_set(
        "simple",
        lua.create_function(move |_, values: MultiValue| {
            simple(&cell, &values).map_err(mlua::Error::external)
        })?,
    )?;
    let cell = Arc::clone(stage);
    event.raw_set(
        "define",
        lua.create_function(move |_, values: MultiValue| {
            define(&cell, &values).map_err(mlua::Error::external)
        })?,
    )?;
    close(lua, &event, "event")?;
    environment.raw_set("event", event)?;

    let ev = lua.create_table()?;
    for function in event_functions() {
        let cell = Arc::clone(stage);
        ev.raw_set(
            function.name,
            lua.create_function(move |lua, values: MultiValue| {
                let reply = call(function, &cell, &values).map_err(mlua::Error::external)?;
                Ok(match reply {
                    EventReply::Nothing | EventReply::Nil => Value::Nil,
                    EventReply::Number(value) => Value::Integer(value),
                    EventReply::Switch(value) => Value::Boolean(value),
                    EventReply::Text(text) => Value::String(lua.create_string(text)?),
                })
            })?,
        )?;
    }
    close(lua, &ev, "ev")?;
    Ok(ev)
}

fn call(
    function: &EventFunction,
    stage: &StageCell<EventStage>,
    values: &MultiValue,
) -> Result<EventReply, ApiError> {
    let args = Args::read(
        ("ev", function.name),
        function.params,
        function.numbers,
        values,
    )?;
    match &mut *stage.lock() {
        EventStage::Running(run) => run.call(function, &args),
        _ => Err(ApiError::OutsideHook {
            function: function.name,
        }),
    }
}

fn simple(stage: &StageCell<EventStage>, values: &MultiValue) -> Result<(), ApiError> {
    let code = code_of("simple", values.front())?;
    if values.len() > 1 {
        return Err(ApiError::TooManyArguments {
            function: "simple",
            most: 1,
        });
    }
    match &mut *stage.lock() {
        EventStage::Registering(found) => {
            found.push(EventRegistration {
                code,
                special: None,
            });
            Ok(())
        }
        // Another event of the file: a plain one never enters the VM for itself.
        EventStage::Entering { .. } => Ok(()),
        EventStage::Idle | EventStage::Running(_) => Err(ApiError::InsideHook {
            table: "event",
            function: "simple",
        }),
    }
}

fn define(stage: &StageCell<EventStage>, values: &MultiValue) -> Result<(), ApiError> {
    let code = code_of("define", values.front())?;
    let (Some(Value::Table(definition)), 2) = (values.get(1), values.len()) else {
        return Err(bad(&code, "takes the event code and one table"));
    };
    match &mut *stage.lock() {
        EventStage::Registering(found) => {
            let special = Some(read(&code, definition)?);
            found.push(EventRegistration { code, special });
            Ok(())
        }
        EventStage::Entering {
            code: wanted,
            hook,
            found,
        } => {
            // The definition was checked when the file was loaded: here only the one function counts.
            if *wanted == code {
                *found = definition.raw_get::<Function>(event_hook_name(*hook)).ok();
            }
            Ok(())
        }
        EventStage::Idle | EventStage::Running(_) => Err(ApiError::InsideHook {
            table: "event",
            function: "define",
        }),
    }
}

fn code_of(function: &'static str, value: Option<&Value>) -> Result<String, ApiError> {
    let code = match value {
        Some(Value::String(text)) => text_of(text, NAME_CHARS),
        _ => None,
    };
    code.ok_or_else(|| ApiError::BadArgument {
        function,
        argument: "code",
        expected: format!("an event code of 1 to {NAME_CHARS} characters"),
    })
}

fn bad(code: &str, problem: impl Into<String>) -> ApiError {
    ApiError::BadDefinition {
        table: "event",
        key: code.to_owned(),
        problem: problem.into(),
    }
}

/// Reads a definition and refuses every field it does not know.
fn read(code: &str, table: &Table) -> Result<EventDefinition, ApiError> {
    let mut definition = EventDefinition::default();
    for pair in table.pairs::<Value, Value>() {
        let (name, value) = pair.map_err(|_| bad(code, "cannot be read"))?;
        let Value::String(name) = &name else {
            return Err(bad(code, "a field without a name"));
        };
        let name = name.to_string_lossy();
        if name == TEXTS {
            let Value::Table(texts) = &value else {
                return Err(bad(code, "texts must be a table"));
            };
            definition.texts = Arc::new(read_texts(code, texts)?);
            continue;
        }
        let hook = EventHook::ALL
            .into_iter()
            .find(|hook| event_hook_name(*hook) == name)
            .ok_or_else(|| bad(code, format!("there is no field {name:?}")))?;
        if !matches!(value, Value::Function(_)) {
            return Err(bad(code, format!("{name} must be a function")));
        }
        definition.hooks.0 |= EventHooks::bit(hook);
    }
    if definition.hooks == EventHooks::default() {
        return Err(bad(code, "has no hook; use event.simple"));
    }
    Ok(definition)
}

/// `texts = { wave = { en = "Wave {1}", tr = "{1}. dalga" } }`.
fn read_texts(code: &str, table: &Table) -> Result<Texts, ApiError> {
    let mut texts = Texts::new();
    for pair in table.pairs::<Value, Value>() {
        let (key, value) = pair.map_err(|_| bad(code, "texts cannot be read"))?;
        let (Value::String(key), Value::Table(languages)) = (&key, &value) else {
            return Err(bad(code, "a text is a key and a table of languages"));
        };
        let key = text_of(key, NAME_CHARS)
            .ok_or_else(|| bad(code, format!("a text key has 1 to {NAME_CHARS} characters")))?;
        let mut others = BTreeMap::new();
        for pair in languages.pairs::<Value, Value>() {
            let (language, text) =
                pair.map_err(|_| bad(code, format!("text {key} cannot be read")))?;
            let (Value::String(language), Value::String(text)) = (&language, &text) else {
                return Err(bad(code, format!("text {key} holds language = \"text\"")));
            };
            let language = language.to_string_lossy();
            if language.len() != 2 || !language.bytes().all(|b| b.is_ascii_lowercase()) {
                return Err(bad(
                    code,
                    format!("text {key}: a language is two small letters, like en"),
                ));
            }
            let text = text_of(text, TEXT_CHARS).ok_or_else(|| {
                bad(
                    code,
                    format!("text {key}: {language} has 1 to {TEXT_CHARS} characters"),
                )
            })?;
            others.insert(language, text);
        }
        let english = others
            .remove(ENGLISH)
            .ok_or_else(|| bad(code, format!("text {key} has no English line (en)")))?;
        if texts.len() >= MOST_TEXTS {
            return Err(bad(code, format!("has more than {MOST_TEXTS} texts")));
        }
        texts.insert(
            key,
            ScriptText {
                english: english.into(),
                others: Arc::new(others),
            },
        );
    }
    Ok(texts)
}

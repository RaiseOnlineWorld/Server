//! `quest.simple` and `quest.define`: the entry of a quest.
//!
//! They work twice. While the files are loaded they register the quest. At an accept or a turn-in the
//! quest's file runs again, and the entry of that quest hands it over to the data-driven Rust function
//! ([`Stage::Entering`]); the entries of the other quests of the file do nothing.

use std::sync::Arc;

use mlua::{Function, Lua, MultiValue, Table, Value};
use ro_game::quest::script::QuestHook;
use ro_util::ItemId;

use super::arguments::text_of;
use super::ctx::KEY_CHARS;
use super::{ApiError, hook_name};
use crate::library::close;
use crate::stage::{Definition, Registration, Stage, StageCell};

/// The field of a definition that lists what the hooks ask about.
const NEEDS: &str = "needs";
/// The longest list in `needs`. `guessed`: ours; the instance copies each entry on every call.
const MOST_NEEDS: usize = 16;

/// The table `quest`.
pub(super) fn table(lua: &Lua, stage: &Arc<StageCell>) -> mlua::Result<Table> {
    let quest = lua.create_table()?;
    let cell = Arc::clone(stage);
    quest.raw_set(
        "simple",
        lua.create_function(move |_, values: MultiValue| {
            simple(&cell, &values).map_err(mlua::Error::external)
        })?,
    )?;
    let cell = Arc::clone(stage);
    quest.raw_set(
        "define",
        lua.create_function(move |_, values: MultiValue| {
            define(&cell, &values).map_err(mlua::Error::external)
        })?,
    )?;
    close(lua, &quest, "quest")?;
    Ok(quest)
}

fn simple(stage: &StageCell, values: &MultiValue) -> Result<(), ApiError> {
    let key = key_of("simple", values.front())?;
    if values.len() > 1 {
        return Err(ApiError::TooManyArguments {
            function: "simple",
            most: 1,
        });
    }
    match &mut *stage.lock() {
        Stage::Registering(found) => {
            found.push(Registration { key, special: None });
            Ok(())
        }
        Stage::Entering {
            key: wanted,
            handed_over,
            ..
        } => {
            *handed_over |= *wanted == key;
            Ok(())
        }
        Stage::Idle | Stage::Running(_) => Err(ApiError::InsideHook {
            table: "quest",
            function: "simple",
        }),
    }
}

fn define(stage: &StageCell, values: &MultiValue) -> Result<(), ApiError> {
    let key = key_of("define", values.front())?;
    let (Some(Value::Table(definition)), 2) = (values.get(1), values.len()) else {
        return Err(bad(&key, "takes the quest key and one table"));
    };
    match &mut *stage.lock() {
        Stage::Registering(found) => {
            let special = Some(read(&key, definition)?);
            found.push(Registration { key, special });
            Ok(())
        }
        Stage::Entering {
            key: wanted,
            hook,
            handed_over,
            found,
        } => {
            // The definition was checked when the file was loaded: here only the one function counts.
            if *wanted == key {
                *handed_over = true;
                *found = definition.raw_get::<Function>(hook_name(*hook)).ok();
            }
            Ok(())
        }
        Stage::Idle | Stage::Running(_) => Err(ApiError::InsideHook {
            table: "quest",
            function: "define",
        }),
    }
}

fn key_of(function: &'static str, value: Option<&Value>) -> Result<String, ApiError> {
    let key = match value {
        Some(Value::String(text)) => text_of(text, KEY_CHARS),
        _ => None,
    };
    key.ok_or_else(|| ApiError::BadArgument {
        function,
        argument: "key",
        expected: format!("a quest key of 1 to {KEY_CHARS} characters"),
    })
}

fn bad(key: &str, problem: impl Into<String>) -> ApiError {
    ApiError::BadDefinition {
        table: "quest",
        key: key.to_owned(),
        problem: problem.into(),
    }
}

/// Reads a definition and refuses every field it does not know.
fn read(key: &str, table: &Table) -> Result<Definition, ApiError> {
    let mut definition = Definition::default();
    for pair in table.pairs::<Value, Value>() {
        let (name, value) = pair.map_err(|_| bad(key, "cannot be read"))?;
        let Value::String(name) = &name else {
            return Err(bad(key, "a field without a name"));
        };
        let name = name.to_string_lossy();
        if name == NEEDS {
            let Value::Table(needs) = &value else {
                return Err(bad(key, "needs must be a table"));
            };
            read_needs(key, needs, &mut definition)?;
            continue;
        }
        let hook = QuestHook::ALL
            .into_iter()
            .find(|hook| hook_name(*hook) == name)
            .ok_or_else(|| bad(key, format!("there is no field {name:?}")))?;
        if !matches!(value, Value::Function(_)) {
            return Err(bad(key, format!("{name} must be a function")));
        }
        definition.hooks.insert(hook);
    }
    if definition.hooks.is_empty() {
        return Err(bad(key, "has no hook; use quest.simple"));
    }
    Ok(definition)
}

fn read_needs(key: &str, needs: &Table, definition: &mut Definition) -> Result<(), ApiError> {
    for pair in needs.pairs::<Value, Value>() {
        let (name, list) = pair.map_err(|_| bad(key, "needs cannot be read"))?;
        let (Value::String(name), Value::Table(list)) = (&name, &list) else {
            return Err(bad(key, "needs holds the lists items and quests"));
        };
        match name.to_string_lossy().as_str() {
            "items" => {
                definition.items = entries(key, "items", list, |value| match value {
                    Value::Integer(id) => i32::try_from(*id).ok().filter(|id| *id > 0).map(ItemId),
                    _ => None,
                })?;
            }
            "quests" => {
                definition.quests = entries(key, "quests", list, |value| match value {
                    Value::String(text) => text_of(text, KEY_CHARS),
                    _ => None,
                })?;
            }
            other => return Err(bad(key, format!("needs has no field {other:?}"))),
        }
    }
    Ok(())
}

/// The entries of a list without gaps and without other fields.
fn entries<T>(
    key: &str,
    list: &'static str,
    table: &Table,
    read: impl Fn(&Value) -> Option<T>,
) -> Result<Vec<T>, ApiError> {
    let wrong = || {
        bad(
            key,
            format!("needs.{list} is not a plain list of valid entries"),
        )
    };
    let length = table.raw_len();
    if length > MOST_NEEDS {
        return Err(bad(
            key,
            format!("needs.{list} has more than {MOST_NEEDS} entries"),
        ));
    }
    if table.pairs::<Value, Value>().take(length + 1).count() != length {
        return Err(wrong());
    }
    (1..=length)
        .map(|place| {
            let value: Value = table.raw_get(place).map_err(|_| wrong())?;
            read(&value).ok_or_else(wrong)
        })
        .collect()
}

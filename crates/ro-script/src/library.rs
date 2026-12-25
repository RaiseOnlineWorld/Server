//! The part of the Luau library a script sees.
//!
//! An allow list, because an unknown function is an unknown risk. Left out on purpose:
//! - `pcall`, `xpcall`, coroutines: they could catch the stop of an endless loop and hide errors;
//! - `setmetatable`, `getmetatable`, `raw*`, `newproxy`: without metatables no operator and no `#` runs
//!   script code, and the library tables cannot be reached;
//! - `getfenv`, `setfenv`, `loadstring`, `require`, `_G`: ways out of the environment (`mlua` adds a
//!   `require` that reads files);
//! - `collectgarbage`, `gcinfo`, `print`, `os`, `debug`: not a script's business;
//! - `math.random`, `math.noise`: chance comes from the server's random source (R-ARCH-8);
//! - string patterns (`find`, `match`, `gmatch`, `gsub`), `string.split`, `string.pack`: work that
//!   grows faster than the text;
//! - `table.create`, `table.move`, `table.maxn`, `foreach`, `buffer`, `utf8`, `bit32`, `vector`: no use.
//!
//! What stays is linear in data that one call's memory bounds, except `string.rep` and `table.sort`,
//! which are wrapped.

use mlua::{Function, Lua, LuaString, StdLib, Table, Value};

use crate::api::ApiError;

/// The libraries that are opened at all (the base functions always are).
pub(crate) const OPENED: [StdLib; 3] = [StdLib::TABLE, StdLib::STRING, StdLib::MATH];

/// The base functions a script sees.
const GLOBALS: [&str; 9] = [
    "assert", "error", "ipairs", "next", "pairs", "select", "tonumber", "tostring", "type",
];

/// The library tables a script sees, with the names that stay.
const LIBRARIES: [(&str, &[&str]); 3] = [
    (
        "math",
        &[
            "abs", "ceil", "clamp", "floor", "fmod", "huge", "max", "min", "modf", "pi", "round",
            "sign", "sqrt",
        ],
    ),
    (
        "string",
        &[
            "byte", "char", "format", "len", "lower", "rep", "sub", "upper",
        ],
    ),
    (
        "table",
        &[
            "clone", "concat", "find", "insert", "remove", "sort", "unpack",
        ],
    ),
];

/// The longest result of `string.rep`, in bytes.
pub(crate) const REPEAT_BYTES: usize = 4_096;
/// The longest table `table.sort` takes: without a comparison function the interrupt never runs in it.
pub(crate) const SORT_ELEMENTS: usize = 256;

/// `table.sort` behind its bound. `...` is the original function and the bound.
const BOUNDED_SORT: &str = r#"
local sort, most = ...
return function(list, less)
    if #list > most then
        error("table.sort: more than " .. most .. " elements", 2)
    end
    sort(list, less)
end
"#;

/// Cuts the library tables down in place, so that `("x"):rep(9)` meets the same bounds as
/// `string.rep`, and returns the environment of the scripts. The caller adds the API and closes it with
/// [`close`]. `extra` names further base functions to keep; only tests use it.
pub(crate) fn environment(lua: &Lua, extra: &[&str]) -> mlua::Result<Table> {
    let globals = lua.globals();
    let environment = lua.create_table()?;
    for name in GLOBALS.iter().chain(extra) {
        environment.raw_set(*name, globals.raw_get::<Value>(*name)?)?;
    }
    for (library, kept) in LIBRARIES {
        let table: Table = globals.raw_get(library)?;
        let mut dropped = Vec::new();
        for pair in table.pairs::<String, Value>() {
            let (name, _) = pair?;
            if !kept.contains(&name.as_str()) {
                dropped.push(name);
            }
        }
        for name in dropped {
            table.raw_set(name, Value::Nil)?;
        }
        environment.raw_set(library, table)?;
    }

    let string: Table = environment.raw_get("string")?;
    string.raw_set("rep", lua.create_function(repeat)?)?;
    let table: Table = environment.raw_get("table")?;
    let sort: Function = table.raw_get("sort")?;
    let sort: Function = lua
        .load(BOUNDED_SORT)
        .set_name("=table.sort")
        .call((sort, SORT_ELEMENTS))?;
    table.raw_set("sort", sort)?;

    for (library, _) in LIBRARIES {
        environment.raw_get::<Table>(library)?.set_readonly(true);
    }
    if let Some(strings) = lua.type_metatable::<LuaString>() {
        strings.set_readonly(true);
    }
    Ok(environment)
}

/// `string.rep` with a bounded result.
fn repeat(lua: &Lua, (text, count): (LuaString, i64)) -> mlua::Result<LuaString> {
    let bytes = text.as_bytes();
    let count = usize::try_from(count).unwrap_or(0);
    match bytes.len().checked_mul(count) {
        Some(length) if length <= REPEAT_BYTES => lua.create_string(bytes.repeat(count)),
        _ => Err(mlua::Error::external(ApiError::RepeatTooLong)),
    }
}

/// Makes `table` read-only, and reading a name it does not have an error that says so: a typing error
/// shows at once instead of being `nil`.
pub(crate) fn close(lua: &Lua, table: &Table, name: &'static str) -> mlua::Result<()> {
    let metatable = lua.create_table()?;
    metatable.raw_set(
        "__index",
        lua.create_function(move |_, (_, key): (Value, Value)| -> mlua::Result<Value> {
            let key = match &key {
                Value::String(text) => text.to_string_lossy().chars().take(64).collect(),
                other => format!("a {}", other.type_name()),
            };
            Err(mlua::Error::external(ApiError::UnknownName {
                table: name,
                key,
            }))
        })?,
    )?;
    metatable.set_readonly(true);
    table.set_metatable(Some(metatable))?;
    table.set_readonly(true);
    Ok(())
}

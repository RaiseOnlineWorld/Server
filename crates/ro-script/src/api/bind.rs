//! Puts the API into a VM.

use std::sync::Arc;

use mlua::{Lua, MultiValue, Table, Value};

use super::arguments::Args;
use super::{ApiError, ApiFunction, ApiTable, Reply, constants, functions, registration};
use crate::library::close;
use crate::stage::{Stage, StageCell};

/// Adds the constant tables to the environment.
pub(crate) fn add_constants(lua: &Lua, environment: &Table) -> mlua::Result<()> {
    for constants in constants::tables() {
        let table = lua.create_table()?;
        for (name, value) in constants.values {
            table.raw_set(name, value)?;
        }
        close(lua, &table, constants.name)?;
        environment.raw_set(constants.name, table)?;
    }
    Ok(())
}

/// Adds the constant tables and `quest` to the environment and returns `ctx`, which only a hook gets.
pub(crate) fn install(
    lua: &Lua,
    environment: &Table,
    stage: &Arc<StageCell>,
) -> mlua::Result<Table> {
    add_constants(lua, environment)?;
    environment.raw_set("quest", registration::table(lua, stage)?)?;
    table_of(lua, ApiTable::Ctx, "ctx", stage)
}

/// The Lua table with every function of `table`.
fn table_of(
    lua: &Lua,
    table: ApiTable,
    name: &'static str,
    stage: &Arc<StageCell>,
) -> mlua::Result<Table> {
    let bound = lua.create_table()?;
    for function in functions().iter().filter(|row| row.table == table) {
        let stage = Arc::clone(stage);
        bound.raw_set(
            function.name,
            lua.create_function(move |lua, values: MultiValue| {
                let reply = call(function, &stage, &values).map_err(mlua::Error::external)?;
                to_lua(lua, reply)
            })?,
        )?;
    }
    close(lua, &bound, name)?;
    Ok(bound)
}

fn call(function: &ApiFunction, stage: &StageCell, values: &MultiValue) -> Result<Reply, ApiError> {
    let args = Args::read(("ctx", function.name), function.params, 0, values)?;
    match &mut *stage.lock() {
        Stage::Running(run) => run.call(function, &args),
        _ => Err(ApiError::OutsideHook {
            function: function.name,
        }),
    }
}

fn to_lua(lua: &Lua, reply: Reply) -> mlua::Result<Value> {
    Ok(match reply {
        Reply::Nothing => Value::Nil,
        Reply::Boolean(value) => Value::Boolean(value),
        Reply::Number(value) => Value::Integer(value),
        Reply::Text(text) => Value::String(lua.create_string(text)?),
    })
}

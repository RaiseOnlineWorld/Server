//! The scripts of the events (Phase 7 Task 6, plan decision D2): `event.simple` and `event.define` register
//! an event, `ev` is the running event of a hook. Built like the quests ([`crate::api`]) with a table, a
//! stage and a VM of their own, so that an event that goes wrong costs the quests nothing.
//!
//! | Part | Content |
//! |---|---|
//! | [`functions`] | the table of the functions of `ev`: Lua side, argument checks, types and documentation come from it |
//! | `registration` | `event.simple`, `event.define` and its texts |
//! | [`host`] | the scripts of one instance (`ro_game::event::script::EventScripts`) |
//! | [`desk`] | the script folder of the server: load, check, reload |
//! | [`docs`] | the files for script writers |
//!
//! **Nothing here pays.** A function can only push one of the requests of
//! `ro_game::event::script::EventRequest`, and none of them gives anything to anybody.
//!
//! **Adding a function:** one row in [`functions`], then
//! `cargo run -p ro-script --example script_api_files`.

use mlua::{UserData, UserDataMethods};
use ro_content::PlayerClass;
use ro_game::event::script::{EventHook, ScriptPlayer, ScriptUnit};

pub mod desk;
pub mod docs;
pub mod functions;
pub mod host;
mod registration;

pub use desk::{EventReport, EventScriptDesk, LuaEventSource};
pub use host::LuaEvents;

/// The field of `event.define` that holds a hook.
pub const fn event_hook_name(hook: EventHook) -> &'static str {
    match hook {
        EventHook::Started => "started",
        EventHook::Stage => "stage",
        EventHook::Timer => "timer",
        EventHook::PlayerEntered => "player_entered",
        EventHook::PlayerLeft => "player_left",
        EventHook::UnitKilled => "unit_killed",
        EventHook::Decide => "decide",
        EventHook::Ended => "ended",
    }
}

/// The number of a class in the constant table `Class`.
fn class_number(class: PlayerClass) -> u8 {
    class.into()
}

/// `who`: a player of a hook, without a name or an account.
pub(crate) struct Who(pub(crate) ScriptPlayer);

impl UserData for Who {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("team", |_, who, ()| Ok(who.0.team));
        methods.add_method("class", |_, who, ()| Ok(class_number(who.0.class)));
        methods.add_method("level", |_, who, ()| Ok(who.0.level));
        methods.add_method("nation", |_, who, ()| Ok(u8::from(who.0.nation)));
    }
}

/// `unit`: the monster of a hook.
pub(crate) struct Unit(pub(crate) ScriptUnit);

impl UserData for Unit {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("id", |_, unit, ()| Ok(unit.0.npc.0));
        methods.add_method("is_boss", |_, unit, ()| Ok(unit.0.is_boss));
        methods.add_method("group", |_, unit, ()| Ok(unit.0.group.clone()));
    }
}

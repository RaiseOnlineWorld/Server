//! The functions a script may call: one table, [`functions`], from which the Lua side, its argument
//! checks, the editor types (`scripts/lua/types/quest.d.luau`) and the page
//! `docs/tools/script-functions.md` are made.
//!
//! **Adding a function:** one row in the file of its table ([`ctx`] today) with name, arguments, hooks,
//! cost and one line of text, and the Rust function it runs. Then write the two files again with
//! `cargo run -p ro-script --example script_api_files`; a test fails until that is done.
//!
//! **Rules for a function (R-ARCH-1, R-ARCH-11):** its work is bounded and small; it reads only the
//! [`QuestContext`] copies and the catalog index; what it wants changed it pushes as a request, which the
//! apply phase checks again. No loop over players, no database, no waiting, no call back into Lua.
//!
//! `ctx` is the player of the call, `quest` registers quests. The tables `world` and `event` are
//! reserved for zones and events (Phase 7, K226): a new [`ApiTable`] variant with its rows, and for the
//! registration of events a table beside `registration`.

mod arguments;
mod bind;
mod constants;
mod ctx;
mod docs;
mod error;
mod registration;

use std::sync::Arc;

use ro_game::quest::script::{QuestAction, QuestContext, QuestHook};

use arguments::Args;
pub use arguments::{Param, ParamKind};
pub(crate) use bind::install;
pub use docs::{function_page, type_file};
pub use error::ApiError;

use crate::index::QuestIndex;

/// The Lua table a function stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiTable {
    /// `ctx:<name>(...)`: the player of this call.
    Ctx,
}

/// What a function gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    /// Nothing: a request.
    Nothing,
    /// `true` or `false`.
    Boolean,
    /// A whole number.
    Number,
    /// One of these texts.
    OneOf(&'static [&'static str]),
}

/// The value a function gave back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reply {
    Nothing,
    Boolean(bool),
    Number(i64),
    Text(&'static str),
}

/// One function of the API.
pub struct ApiFunction {
    /// Where it stands.
    pub table: ApiTable,
    /// Its name.
    pub name: &'static str,
    /// Its arguments, checked before it runs.
    pub params: &'static [Param],
    /// What it gives back.
    pub returns: Returns,
    /// The hooks that may call it.
    pub hooks: &'static [QuestHook],
    /// What a call costs of `ScriptLimits::call_cost`.
    pub cost: u32,
    /// One line for the script writer.
    pub about: &'static str,
    run: fn(&mut HookRun, &Args) -> Result<Reply, ApiError>,
}

/// Every function of the API, in the order of the documentation.
pub fn functions() -> &'static [ApiFunction] {
    &ctx::FUNCTIONS
}

/// The field of `quest.define` that holds a hook.
pub const fn hook_name(hook: QuestHook) -> &'static str {
    match hook {
        QuestHook::CanAccept => "can_accept",
        QuestHook::Accepted => "accepted",
        QuestHook::Killed => "killed",
        QuestHook::CanTurnIn => "can_turn_in",
        QuestHook::TurnedIn => "turned_in",
    }
}

/// One hook in progress: what it reads and what it asked for.
pub(crate) struct HookRun {
    pub(crate) hook: QuestHook,
    pub(crate) context: QuestContext,
    pub(crate) index: Arc<QuestIndex>,
    pub(crate) actions: Vec<QuestAction>,
    pub(crate) refusal: Option<String>,
    pub(crate) cost_left: u32,
    pub(crate) most_actions: usize,
}

impl HookRun {
    /// Checks that `function` may run now, pays for it and runs it.
    fn call(&mut self, function: &ApiFunction, args: &Args) -> Result<Reply, ApiError> {
        if !function.hooks.contains(&self.hook) {
            return Err(ApiError::WrongHook {
                function: function.name,
                hook: hook_name(self.hook),
            });
        }
        self.cost_left = self
            .cost_left
            .checked_sub(function.cost)
            .ok_or(ApiError::TooManyCalls)?;
        (function.run)(self, args)
    }

    /// Keeps a request.
    fn request(&mut self, action: QuestAction) -> Result<Reply, ApiError> {
        if self.actions.len() >= self.most_actions {
            return Err(ApiError::TooManyRequests {
                most: self.most_actions,
            });
        }
        self.actions.push(action);
        Ok(Reply::Nothing)
    }
}

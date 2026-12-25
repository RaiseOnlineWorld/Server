//! What a script did wrong, in words for its author.

/// An error the host raises in a script.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ApiError {
    /// `ctx.level()` instead of `ctx:level()`.
    #[error("{function}: call it with a colon, ctx:{function}(...)")]
    NoSelf {
        /// The function.
        function: &'static str,
    },
    /// More arguments than the function has.
    #[error("{function}: takes at most {most} arguments")]
    TooManyArguments {
        /// The function.
        function: &'static str,
        /// How many it has.
        most: usize,
    },
    /// An argument is missing, has the wrong type or is out of range.
    #[error("{function}: argument {argument} must be {expected}")]
    BadArgument {
        /// The function.
        function: &'static str,
        /// The argument's name.
        argument: &'static str,
        /// What it must be.
        expected: String,
    },
    /// The function is not for this hook.
    #[error("{function}: not allowed in {hook}")]
    WrongHook {
        /// The function.
        function: &'static str,
        /// The hook that runs.
        hook: &'static str,
    },
    /// A `ctx` function was called outside a hook.
    #[error("{function}: only inside a hook")]
    OutsideHook {
        /// The function.
        function: &'static str,
    },
    /// `quest.simple` or `quest.define` was called in a hook.
    #[error("quest.{function}: only at the top of a file, not inside a hook")]
    InsideHook {
        /// The function.
        function: &'static str,
    },
    /// The hook used up its API cost.
    #[error("too many API calls in one hook")]
    TooManyCalls,
    /// The hook asked for too much.
    #[error("more than {most} requests in one hook")]
    TooManyRequests {
        /// The limit.
        most: usize,
    },
    /// The item is not in the catalog.
    #[error("there is no item {0}")]
    UnknownItem(i32),
    /// No quest has the key.
    #[error("there is no quest {0:?}")]
    UnknownQuest(String),
    /// The quest does not name the item and `needs` does not declare it.
    #[error("item {0} is neither in this quest's data nor in needs.items")]
    UndeclaredItem(i32),
    /// The quest does not name the other quest and `needs` does not declare it.
    #[error("quest {0:?} is neither in this quest's data nor in needs.quests")]
    UndeclaredQuest(String),
    /// The quest has no kill task with this number.
    #[error("this quest has no kill task {0}")]
    NoKillTask(i64),
    /// The quest has no task with this number.
    #[error("this quest has no task {0}")]
    NoTask(i64),
    /// A definition is wrong.
    #[error("quest.define {key:?}: {problem}")]
    BadDefinition {
        /// The quest key.
        key: String,
        /// What is wrong.
        problem: String,
    },
    /// The file did not reach the quest's entry this time.
    #[error("the file no longer registers {0:?}: an entry must not depend on a condition")]
    NoEntry(String),
    /// A name that does not exist was read.
    #[error("{table} has no {key}")]
    UnknownName {
        /// The table.
        table: &'static str,
        /// The name.
        key: String,
    },
    /// `string.rep` would make too long a text.
    #[error(
        "string.rep: the result is longer than {} bytes",
        crate::library::REPEAT_BYTES
    )]
    RepeatTooLong,
    /// A limit of the host ended the script.
    #[error("{0}")]
    Stopped(&'static str),
}

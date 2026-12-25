//! `ctx`: the player of the call.

use ro_content::quest::TaskIndex;
use ro_game::quest::script::{QuestAction, QuestHook, ScriptQuestState};
use ro_util::ItemId;

use super::arguments::{Args, Param, ParamKind};
use super::{ApiError, ApiFunction, ApiTable, HookRun, Reply, Returns};

/// The longest text shown to a player, in characters. `guessed`: ours, no source has a limit.
const MESSAGE_CHARS: usize = 200;
/// The longest quest key, in characters (the data's longest has under 80).
pub(super) const KEY_CHARS: usize = 200;
/// The largest item count a script asks about.
const MOST_HELD: i64 = 1_000_000;
/// The most pieces one request gives or takes. `guessed`: ours; the transaction checks stack and weight.
const MOST_MOVED: i64 = 9_999;
/// The most progress one request adds. `guessed`: ours; the counter stops at its target anyway.
const MOST_PROGRESS: i64 = 10_000;

const ALL: &[QuestHook] = &QuestHook::ALL;
const IN_TRANSACTION: &[QuestHook] = &[QuestHook::Accepted, QuestHook::TurnedIn];
const WHILE_ACCEPTED: &[QuestHook] = &[QuestHook::Accepted, QuestHook::Killed];
const AFTER_THE_CHECK: &[QuestHook] =
    &[QuestHook::Accepted, QuestHook::Killed, QuestHook::TurnedIn];
const CHECKS: &[QuestHook] = &[QuestHook::CanAccept, QuestHook::CanTurnIn];

const ITEM: Param = Param {
    name: "id",
    kind: ParamKind::Whole {
        from: 1,
        to: i32::MAX as i64,
    },
    default: None,
};
/// The `task_number` of the data. The range only bounds the number: whether the quest has the task is
/// checked against the quest.
const TASK: Param = Param {
    name: "task",
    kind: ParamKind::Whole { from: 0, to: 99 },
    default: None,
};
const TEXT: Param = Param {
    name: "text",
    kind: ParamKind::Text {
        most: MESSAGE_CHARS,
    },
    default: None,
};
const PIECES: Param = Param {
    name: "count",
    kind: ParamKind::Whole {
        from: 1,
        to: MOST_MOVED,
    },
    default: Some(1),
};

/// The rows of `ctx`.
pub(super) static FUNCTIONS: [ApiFunction; 12] = [
    ApiFunction {
        table: ApiTable::Ctx,
        name: "level",
        params: &[],
        returns: Returns::Number,
        hooks: ALL,
        cost: 1,
        about: "The player's level.",
        run: |run, _| Ok(Reply::Number(run.context.level.into())),
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "class",
        params: &[],
        returns: Returns::Number,
        hooks: ALL,
        cost: 1,
        about: "The player's class, a value of Class.",
        run: |run, _| Ok(Reply::Number(u8::from(run.context.class).into())),
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "nation",
        params: &[],
        returns: Returns::Number,
        hooks: ALL,
        cost: 1,
        about: "The player's nation, a value of Nation.",
        run: |run, _| Ok(Reply::Number(u8::from(run.context.nation).into())),
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "has_item",
        params: &[
            ITEM,
            Param {
                name: "count",
                kind: ParamKind::Whole {
                    from: 1,
                    to: MOST_HELD,
                },
                default: Some(1),
            },
        ],
        returns: Returns::Boolean,
        hooks: ALL,
        cost: 5,
        about: "Whether the inventory holds at least that many of the item.",
        run: has_item,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "quest_state",
        params: &[Param {
            name: "key",
            kind: ParamKind::Text { most: KEY_CHARS },
            default: None,
        }],
        returns: Returns::OneOf(&["none", "accepted", "completed"]),
        hooks: ALL,
        cost: 5,
        about: "The state of a quest.",
        run: quest_state,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "progress",
        params: &[TASK],
        returns: Returns::Number,
        hooks: ALL,
        cost: 2,
        about: "The counter of a kill task of this quest; the first task is 0.",
        run: progress,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "give_item",
        params: &[ITEM, PIECES],
        returns: Returns::Nothing,
        hooks: IN_TRANSACTION,
        cost: 10,
        about: "Gives an item with the accept (only if the player holds none) or the turn-in. If it does not fit, neither happens.",
        run: give_item,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "take_item",
        params: &[ITEM, PIECES],
        returns: Returns::Nothing,
        hooks: IN_TRANSACTION,
        cost: 10,
        about: "Takes an item with the accept or the turn-in. If the player holds fewer, neither happens.",
        run: take_item,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "add_progress",
        params: &[
            TASK,
            Param {
                name: "n",
                kind: ParamKind::Whole {
                    from: 1,
                    to: MOST_PROGRESS,
                },
                default: None,
            },
        ],
        returns: Returns::Nothing,
        hooks: WHILE_ACCEPTED,
        cost: 10,
        about: "Raises the counter of a kill task of this quest, up to its target.",
        run: add_progress,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "waive_task",
        params: &[TASK],
        returns: Returns::Nothing,
        hooks: &[QuestHook::CanTurnIn],
        cost: 10,
        about: "Counts a task of this quest as done for this turn-in; its item is not taken.",
        run: waive_task,
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "say",
        params: &[TEXT],
        returns: Returns::Nothing,
        hooks: AFTER_THE_CHECK,
        cost: 10,
        about: "Sends the player a system message.",
        run: |run, args| run.request(QuestAction::Say(args.text(0).to_owned())),
    },
    ApiFunction {
        table: ApiTable::Ctx,
        name: "refuse",
        params: &[TEXT],
        returns: Returns::Nothing,
        hooks: CHECKS,
        cost: 10,
        about: "Refuses the accept or the turn-in and tells the player why; the first call counts.",
        run: refuse,
    },
];

/// The item argument at `place`; the range of [`ITEM`] fits the id.
fn item(args: &Args, place: usize) -> ItemId {
    ItemId(i32::try_from(args.whole(place)).unwrap_or(i32::MAX))
}

fn has_item(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let item = item(args, 0);
    let held = run
        .context
        .items
        .iter()
        .find(|(listed, _)| *listed == item)
        .map(|(_, count)| *count)
        .ok_or(ApiError::UndeclaredItem(item.0))?;
    Ok(Reply::Boolean(i64::from(held) >= args.whole(1)))
}

fn quest_state(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let key = args.text(0);
    let quest = run
        .index
        .quest(key)
        .ok_or_else(|| ApiError::UnknownQuest(key.to_owned()))?;
    let state = run
        .context
        .quests
        .iter()
        .find(|(listed, _)| *listed == quest)
        .map(|(_, state)| *state)
        .ok_or_else(|| ApiError::UndeclaredQuest(key.to_owned()))?;
    Ok(Reply::Text(match state {
        ScriptQuestState::None => "none",
        ScriptQuestState::Accepted => "accepted",
        ScriptQuestState::Completed => "completed",
    }))
}

/// The kill task a script named and its counter.
fn kill_task(run: &HookRun, args: &Args) -> Result<(TaskIndex, i32), ApiError> {
    let number = args.whole(0);
    run.context
        .progress
        .iter()
        .find(|(task, _)| i64::from(task.0) == number)
        .copied()
        .ok_or(ApiError::NoKillTask(number))
}

fn progress(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let (_, counter) = kill_task(run, args)?;
    Ok(Reply::Number(counter.into()))
}

/// The item of the catalog and the count of a request; the range of [`PIECES`] fits the number.
fn pieces(run: &HookRun, args: &Args) -> Result<(ItemId, u32), ApiError> {
    let item = item(args, 0);
    if !run.index.has_item(item) {
        return Err(ApiError::UnknownItem(item.0));
    }
    Ok((item, u32::try_from(args.whole(1)).unwrap_or(1)))
}

fn give_item(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let (item, count) = pieces(run, args)?;
    run.request(QuestAction::GiveItem { item, count })
}

fn take_item(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let (item, count) = pieces(run, args)?;
    run.request(QuestAction::TakeItem { item, count })
}

fn add_progress(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let (task, _) = kill_task(run, args)?;
    let amount = i32::try_from(args.whole(1)).unwrap_or(1);
    run.request(QuestAction::AddProgress { task, amount })
}

fn waive_task(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    let number = args.whole(0);
    let task = u8::try_from(number)
        .ok()
        .filter(|task| *task < run.context.tasks)
        .ok_or(ApiError::NoTask(number))?;
    run.request(QuestAction::WaiveTask {
        task: TaskIndex(task),
    })
}

fn refuse(run: &mut HookRun, args: &Args) -> Result<Reply, ApiError> {
    if run.refusal.is_none() {
        run.refusal = Some(args.text(0).to_owned());
    }
    Ok(Reply::Nothing)
}

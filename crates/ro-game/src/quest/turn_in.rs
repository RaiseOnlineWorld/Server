//! The turn-in (Phase 5 Task 11), read-only: whether an accepted quest may be finished now, and the one
//! transaction that takes what it asks for, gives what it promises and marks it finished.
//!
//! **The order** is the one of the official body: the quest is accepted, the player has not outgrown it, and
//! it is in time ([`may_turn_in`]); every task is done; the reward can be chosen; it fits. Who may be asked,
//! an NPC or none for a quest with auto complete, is the instance's part, as are the two calls of the
//! quest's script. A party turns in one by one: nothing here looks at it.
//!
//! **Paid once.** Items, gold and the finished mark are one transaction ([`ro_db::QuestCompletion`]). The
//! experience and the battle points stand in the same row as owed and are cleared by the save that holds
//! them, so they are neither lost nor given twice.
//!
//! **Experience turned off.** The client can turn its gain off (`Server_SetDisableXPGain`). That is asked
//! once, here: the quest gives its items and gold, nothing is owed, and the experience does not come later
//! either (decided, K239 (5)). What a row does owe is given whatever the switch says by then.

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_content::quest::{Quest, QuestCatalog, RewardClass, RewardItem, TaskIndex};
use ro_content::{Content, PlayerClass};
use ro_db::{OwedPoints, QuestCompletion, QuestWrite};
use ro_protocol::enums::{EQuestTurnStatus, ItemFlag};
use ro_util::ItemId;

use super::items::{Gift, all_pieces, exchange};
use super::log::{AcceptedQuest, TurnInState};
use super::schedule::{is_expired, repeatable_at};
use super::script::QuestAction;
use crate::item::request::{TxnError, TxnLimits};
use crate::item::txn::{Counterpart, ItemTxn};
use crate::player::Player;

/// The saves a turn-in that waits for the clearing of its quest's owed points queues itself before it gives
/// up (`guessed`, ours: the official server has no such wait). A mark that this many confirmed or lost saves
/// did not clear will not clear (its completion's row is gone or holds another count): the turn-in is
/// dropped with [`TurnInRefusal::NotWritten`] and logged as an error instead of queueing saves for as long as
/// the player stays.
pub const MOST_CLEARING_SAVES: u8 = 3;

/// Why a quest is not turned in. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TurnInRefusal {
    /// It is not accepted: never, or finished a moment ago.
    #[error("the quest is not accepted")]
    NotAccepted,
    /// It is being turned in or reset already.
    #[error("the quest is being turned in already")]
    UnderWay,
    /// The points of its last completion are not saved yet: ask again.
    #[error("the points of the last completion are not saved yet")]
    Owed,
    /// The player is dead or occupied.
    #[error("the player is busy")]
    NotNow,
    /// The operator disabled it.
    #[error("the quest is disabled")]
    Disabled,
    /// The player has outgrown the level range of the quest ([`has_outgrown`]).
    #[error("the level is above the range of the quest")]
    Level,
    /// Its time is over, or its next time has not come.
    #[error("the quest cannot be finished at this time")]
    Time,
    /// A task is not done, or the items are not there.
    #[error("a task of the quest is not done")]
    Tasks,
    /// The chosen reward does not exist or is for another class.
    #[error("the reward cannot be chosen")]
    RewardSelect,
    /// No free slot for the rewards.
    #[error("the bag is full")]
    BagFull,
    /// The rewards are too heavy.
    #[error("the rewards are too heavy")]
    TooHeavy,
    /// The gold would pass the carry cap.
    #[error("the gold carry cap would be passed")]
    GoldCap,
    /// The planner refused it for a reason the data or a script is to blame for.
    #[error("the items of the quest cannot move: {0}")]
    Item(TxnError),
    /// The transaction was not started or not written.
    #[error("the turn-in was not written")]
    NotWritten,
}

impl TurnInRefusal {
    /// The official status (`EQuestTurnStatus`, output of `QuestGiveItemPlayer`). No record carries the
    /// number, [`Self::told`] says what the player reads for it.
    pub fn status(self) -> EQuestTurnStatus {
        match self {
            Self::BagFull => EQuestTurnStatus::QuestInvFullFailed,
            Self::TooHeavy => EQuestTurnStatus::QuestWeightFailed,
            Self::RewardSelect => EQuestTurnStatus::QuestRewardSelectFailed,
            Self::Disabled => EQuestTurnStatus::QuestHasBeenDisabled,
            Self::Level | Self::Time | Self::Tasks => EQuestTurnStatus::QuestRequirementFailed,
            Self::NotAccepted
            | Self::UnderWay
            | Self::Owed
            | Self::NotNow
            | Self::GoldCap
            | Self::Item(_)
            | Self::NotWritten => EQuestTurnStatus::QuestUnkNowFailed,
        }
    }

    /// What the player reads. The official server writes a line to the combat log for the statuses 1 to 5
    /// (`docs/phase-5/re-turn-in-refusal.md`). Its line for status 6 is empty, and a busy player and the
    /// gold cap have no status of their own: a system message of ours tells those (`guessed`). `None` for
    /// a request that came twice, which has its answer already.
    pub fn told(self) -> Option<Told> {
        Some(match self {
            Self::NotAccepted | Self::UnderWay | Self::Owed => return None,
            Self::BagFull => Told::Official(&BAG_FULL),
            Self::TooHeavy => Told::Official(&TOO_HEAVY),
            Self::Item(_) | Self::NotWritten => Told::Official(&FAILED),
            Self::RewardSelect => Told::Official(&REWARD_SELECT),
            Self::Disabled => Told::Official(&DISABLED),
            Self::NotNow => Told::Ours("You are busy right now!"),
            Self::GoldCap => Told::Ours("You cannot carry that much Gold."),
            Self::Level => Told::Ours("Your level is too high to complete this quest."),
            Self::Time | Self::Tasks => {
                Told::Ours("You have not met the requirements of this quest.")
            }
        })
    }
}

/// How a refused turn-in is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// A line of the official server in the combat log (`AddInfoLogWindow`).
    Official(&'static OfficialLine),
    /// A system message with a text of ours.
    Ours(&'static str),
}

/// A text literal of the official turn-in body (`MMOPlayerCharacter.uexp` 0x33a2b to 0x33c9b), spelled as
/// there. The client finds its translation by the key.
#[derive(Debug, PartialEq, Eq)]
pub struct OfficialLine {
    /// The key; the namespace is empty.
    pub key: &'static str,
    /// The English text.
    pub text: &'static str,
}

/// Status 1.
static BAG_FULL: OfficialLine = OfficialLine {
    key: "F6F1EB9344437A16F277668DFFFD3040",
    text: "Quest could not be completed. (Your inventory was full)",
};
/// Status 2.
static TOO_HEAVY: OfficialLine = OfficialLine {
    key: "C66DFDF8424CCD7ADB2639B8F85A6491",
    text: "Your inventory weight has maximum exceeded.",
};
/// Status 3.
static FAILED: OfficialLine = OfficialLine {
    key: "417C54F24B01518FF57E69957637A2DF",
    text: "An error has been occured during the quest complete process. Please try again.",
};
/// Status 4.
static REWARD_SELECT: OfficialLine = OfficialLine {
    key: "BBFF30A24F9C509F0DFEC5994FF882CF",
    text: "Quest could not be completed. (Invalid reward selection)",
};
/// Status 5.
static DISABLED: OfficialLine = OfficialLine {
    key: "FF22137541CB7CEE4FF8309D41E10F7B",
    text: "This quest is currently deactivated and cannot be completed.",
};

impl From<TxnError> for TurnInRefusal {
    fn from(error: TxnError) -> Self {
        match error {
            TxnError::NoRoom => Self::BagFull,
            TxnError::Overweight => Self::TooHeavy,
            TxnError::GoldCap => Self::GoldCap,
            other => Self::Item(other),
        }
    }
}

/// What the script of the quest asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnInAnswer {
    /// The tasks that count as done (`CanTurnIn`); their items are not taken.
    pub waived: Vec<TaskIndex>,
    /// The items to give and take besides (`TurnedIn`); other requests are the instance's.
    pub requests: Vec<QuestAction>,
}

/// What a turn-in needs to know beside the player and the quest.
#[derive(Debug, Clone, Copy)]
pub struct TurnInTerms<'a> {
    /// `RewardIndex` of the request.
    pub reward: i32,
    /// The client lets its experience grow.
    pub gains_experience: bool,
    /// The earliest next spin, for a quest of the wheel.
    pub next_spin: Option<Timestamp>,
    /// The NPC, or none.
    pub counterpart: Counterpart,
    /// The limits the instance applies a transaction against.
    pub limits: &'a TxnLimits,
    /// The time of the turn-in.
    pub now: Timestamp,
}

/// Whether a player of `level` is above the level range of `quest` and can no longer turn it in (official
/// forum, thread 20483, by a moderator: a quest shown with a range such as "74-76" cannot be turned in above
/// it, a quest shown with one level can be done at any higher one). So the eight quests of the data whose
/// lowest and highest level are the same do not count as a range (`guessed`: the source speaks of what the
/// window shows). A level below the range is not asked about: no level is ever lost.
pub fn has_outgrown(quest: &Quest, level: i32) -> bool {
    let range = &quest.conditions.level;
    range.minimum != range.maximum && range.maximum.is_some_and(|highest| level > highest)
}

/// Whether the accepted `quest` may be turned in at `now`, its tasks aside.
///
/// # Errors
/// [`TurnInRefusal`], the first check that fails.
pub fn may_turn_in<'p>(
    player: &'p Player,
    quest: &Quest,
    catalog: &QuestCatalog,
    now: Timestamp,
) -> Result<&'p AcceptedQuest, TurnInRefusal> {
    let log = &player.quests;
    let accepted = log.get(quest.id).ok_or(TurnInRefusal::NotAccepted)?;
    if accepted.turn_in != TurnInState::Open {
        return Err(TurnInRefusal::UnderWay);
    }
    if catalog.is_disabled_hash(quest.hash) {
        return Err(TurnInRefusal::Disabled);
    }
    if has_outgrown(quest, player.level) {
        return Err(TurnInRefusal::Level);
    }
    // `IsHourlyQuestsAndTurnableQuest`: in time, and the wait of the last completion is over.
    let is_over = is_expired(accepted, now);
    let waits = quest.repeat_hours.is_some()
        && accepted
            .before
            .and_then(|before| before.repeatable_at)
            .is_some_and(|at| at > now);
    if is_over || waits {
        return Err(TurnInRefusal::Time);
    }
    if log.is_owed(quest.id) {
        return Err(TurnInRefusal::Owed);
    }
    Ok(accepted)
}

/// Whether every kill task of `quest` is done, but for the waived ones.
fn kills_done(quest: &Quest, accepted: &AcceptedQuest, waived: &[TaskIndex]) -> bool {
    quest.tasks.kill_tasks().all(|(index, task)| {
        let counted = accepted.tasks.get(usize::from(index.0)).copied();
        waived.contains(&index) || counted.is_some_and(|counted| counted >= task.kills)
    })
}

/// Whether a player of `class` gets `reward`.
fn is_for(reward: &RewardItem, class: PlayerClass) -> bool {
    reward.class == RewardClass::All
        || crate::magic::gates::character_class(u8::from(class))
            .is_some_and(|family| reward.class.includes(class, family))
}

/// The reward items of `quest` for a player of `class`: all that fit, or the chosen one. A quest whose list
/// has nothing for the class gives no item, whatever the index says (`guessed`, G-P5-04).
fn rewards_for(
    quest: &Quest,
    class: PlayerClass,
    index: i32,
) -> Result<Vec<&RewardItem>, TurnInRefusal> {
    let rewards = &quest.rewards;
    let mine: Vec<&RewardItem> = rewards
        .items
        .iter()
        .filter(|reward| is_for(reward, class))
        .collect();
    if rewards.gives_all_items || mine.is_empty() {
        return Ok(mine);
    }
    usize::try_from(index)
        .ok()
        .and_then(|index| rewards.items.get(index))
        .filter(|reward| is_for(reward, class))
        .map(|reward| vec![reward])
        .ok_or(TurnInRefusal::RewardSelect)
}

/// The transaction that finishes `quest`, with everything it takes and gives.
///
/// # Errors
/// [`TurnInRefusal`], the first check that fails.
pub fn plan_turn_in(
    player: &Player,
    quest: &Quest,
    answer: &TurnInAnswer,
    terms: &TurnInTerms<'_>,
    content: &Content,
) -> Result<ItemTxn, TurnInRefusal> {
    let now = terms.now;
    let accepted = may_turn_in(player, quest, &content.quests, now)?;
    if !kills_done(quest, accepted, &answer.waived) {
        return Err(TurnInRefusal::Tasks);
    }
    let mut taken: BTreeMap<ItemId, u32> = BTreeMap::new();
    let mut take = |item: ItemId, count: u32| {
        let sum = taken.entry(item).or_default();
        *sum = sum.saturating_add(count);
    };
    for (index, task) in (0_u8..).zip(quest.tasks.bring_tasks()) {
        if !answer.waived.contains(&TaskIndex(index)) {
            take(task.item, task.amount);
        }
    }
    let mut gifts: Vec<Gift> = rewards_for(quest, player.class, terms.reward)?
        .into_iter()
        .map(|reward| Gift {
            item: reward.item,
            amount: reward.amount,
            duration: reward.duration,
            flag: reward.flag,
            expiration: reward.expiration,
        })
        .collect();
    for request in &answer.requests {
        match request {
            QuestAction::GiveItem { item, count } => {
                gifts.push(Gift::plain(*item, *count, ItemFlag::ItemFlagNone));
            }
            QuestAction::TakeItem { item, count } => take(*item, *count),
            QuestAction::WaiveTask { .. }
            | QuestAction::AddProgress { .. }
            | QuestAction::Say(_) => {}
        }
    }
    let give = all_pieces(player, &taken, now).map_err(|_| TurnInRefusal::Tasks)?;
    let mut receive = Vec::new();
    for gift in &gifts {
        receive.extend(gift.lots(&content.items, now)?);
    }
    let has_premium = player.premiums.active().is_some();
    let experience = if terms.gains_experience {
        quest.rewards.experience_for(has_premium).0
    } else {
        0
    };
    let done = QuestWrite::Complete(QuestCompletion {
        quest: quest.id,
        hash: accepted.hash.stored,
        accepted_at: accepted.accepted_at,
        count: accepted.count(),
        // A clock set back never dates the end before the accept.
        completed_at: now.max(accepted.accepted_at),
        repeatable_at: repeatable_at(quest, now),
        owed: OwedPoints {
            experience: experience.max(0),
            battle_points: quest.rewards.battle_points.max(0),
        },
        next_spin: terms.next_spin,
    });
    let txn = exchange(
        player,
        give,
        receive,
        quest.rewards.gold.0,
        terms.counterpart,
        &content.items,
        terms.limits,
    )?;
    Ok(match txn {
        Some(txn) => txn.with_quest(done),
        None => ItemTxn::of_quest(player.character, done),
    })
}

//! Who may take which quest now (Phase 5 Task 9a), read-only. The order of the checks is the one of the
//! official `AcceptQuest` body (`docs/phase-4/re-blueprint-server-bodies.md`):
//!
//! 1. the NPC offers the quest in this zone (that the player may use the NPC at all is the gate's answer,
//!    [`crate::npc_interaction::gate`]);
//! 2. [`eligible`]: `IsAcceptQuest`, which is `IsQuestLevel` (0x1455E1D90) and no "accepted already";
//! 3. `HasQuest`: neither the quest nor one that counts as it is accepted;
//! 4. `HasFinishQuestLock`: a quest with the hash of the previous one was finished; its repeat time does
//!    not matter;
//! 5. `HasFinishQuest`: not finished, or its data lets it come again ([`may_come_again`], K228 (1));
//! 6. our own rules: a free place in the list, and its hash is not disabled.
//!
//! The items of a delivery are the instance's next step ([`super::delivery`]).
//!
//! What only the log knows, a reset of the quest under way, is refused by the log when it takes the accept
//! ([`super::log::QuestLog::accept`]).

use std::time::Duration;

use jiff::Timestamp;
use ro_content::quest::{Quest, QuestCatalog};
use ro_util::{NpcId, ZoneId};

use super::log::{CompletedQuest, LogRefusal};
use super::wheel::WheelSettings;
use crate::game_day::DAILY_RESET_MINUTE_UTC;
use crate::item::{Container, SlotRef};
use crate::player::Player;

/// The quest rules of an instance. The server takes them from its settings: `[quest]` (our own rules, every
/// value `guessed`, P9-294), `[quest_wheel]` (K227 (4)) and `daily_reset_minute_utc` (K219 (5), P9-355); the
/// default is what the committed settings hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuestSettings {
    /// The most accepted quests. No client code enforces a limit, but the quest list has the text "You can
    /// have 5 quest at max" (`quest_progress.md`).
    pub maximum_accepted: usize,
    /// How long an accept waits for the scripts of an instance that has no script time left.
    pub script_wait: Duration,
    /// The daily reset, in minutes after midnight UTC ([`crate::game_day`]): the quests' daily reset and the
    /// helper's day.
    pub daily_reset_minute_utc: u16,
    /// The rules of the quest wheel.
    pub wheel: WheelSettings,
}

impl Default for QuestSettings {
    fn default() -> Self {
        Self {
            maximum_accepted: 5,
            script_wait: Duration::from_secs(2),
            daily_reset_minute_utc: DAILY_RESET_MINUTE_UTC,
            wheel: WheelSettings::default(),
        }
    }
}

/// Where a quest is asked for: an NPC the player may use, and its zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AcceptPlace {
    /// The NPC.
    pub npc: NpcId,
    /// The zone it stands in.
    pub zone: ZoneId,
}

/// Why a quest is not accepted. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AcceptRefusal {
    /// The NPC does not start the quest in this zone; a quest that is switched off is offered nowhere.
    #[error("the NPC does not offer the quest here")]
    NotOffered,
    /// It is a quest of the other nation.
    #[error("the quest is for the other nation")]
    Nation,
    /// The level is too low or too high.
    #[error("the level is outside the limits of the quest")]
    Level,
    /// The gear score is too low or too high.
    #[error("the gear score is outside the limits of the quest")]
    GearScore,
    /// Too few or too many action points.
    #[error("the action points are outside the limits of the quest")]
    ActionPoints,
    /// None of the premiums it asks for is active.
    #[error("the active premium is not one the quest asks for")]
    Premium,
    /// A piece of equipment it asks for is not worn.
    #[error("the equipment the quest asks for is not worn")]
    Equipment,
    /// Too few or too many battle points this month.
    #[error("the battle points of the month are outside the limits of the quest")]
    MonthlyBattlePoints,
    /// It, or a quest that counts as it, is accepted already.
    #[error("the quest or its counterpart is accepted already")]
    AlreadyAccepted,
    /// The quest before it is not finished.
    #[error("the previous quest is not finished")]
    PreviousNotFinished,
    /// It was finished and cannot be done again, or not yet.
    #[error("the quest is finished and may not come again now")]
    Finished,
    /// The list is full.
    #[error("the list of accepted quests is full")]
    ListFull,
    /// The operator disabled its hash (`content.quest_disabled_hash`).
    #[error("the quest is disabled")]
    Disabled,
    /// The quest is being reset, or the log refused it for another reason of its own.
    #[error("the quest log refused it: {0:?}")]
    Log(LogRefusal),
}

/// `IsQuestLevel` with every check on, in the order of `EHasQuestLevelErrorCodes`. It is all the wheel asks
/// (Task 14).
///
/// # Errors
/// [`AcceptRefusal`], the first condition that is not met.
pub fn eligible(player: &Player, quest: &Quest) -> Result<(), AcceptRefusal> {
    let conditions = &quest.conditions;
    let active = player.premiums.active().map(|entry| entry.kind.0);
    let has_premium = conditions.premiums.is_empty()
        || conditions
            .premiums
            .iter()
            .any(|wanted| active == Some(u8::from(*wanted)));
    let wears = |(slot, item): &(u8, ro_util::ItemId)| {
        SlotRef::new(Container::Equipment, u16::from(*slot))
            .and_then(|at| player.inventory.get(at))
            .is_some_and(|worn| worn.item == *item)
    };
    let is_equipped = conditions
        .equipment
        .iter()
        .all(|requirement| requirement.any_of.iter().any(wears));
    let monthly = player.loyalty_monthly;
    for (is_met, refusal) in [
        (quest.is_for(player.nation), AcceptRefusal::Nation),
        (conditions.level.allow(player.level), AcceptRefusal::Level),
        (
            conditions.gear_score.allow(player.derived.gear.gear_score),
            AcceptRefusal::GearScore,
        ),
        (
            conditions.action_points.allow(player.action_points),
            AcceptRefusal::ActionPoints,
        ),
        (has_premium, AcceptRefusal::Premium),
        (is_equipped, AcceptRefusal::Equipment),
        (
            conditions.monthly_battle_points.allow(monthly),
            AcceptRefusal::MonthlyBattlePoints,
        ),
    ] {
        if !is_met {
            return Err(refusal);
        }
    }
    Ok(())
}

/// Whether the data of `quest` lets it be taken again after the completion `finished`, which may be one of
/// another quest that counts as it. A completion without a repeat time does not come again by waiting.
pub fn may_come_again(quest: &Quest, finished: &CompletedQuest, now: Timestamp) -> bool {
    quest.is_repeatable
        || (quest.repeat_hours.is_some() && finished.repeatable_at.is_some_and(|at| now >= at))
}

/// Whether `player` may take `quest` at `place` now (module documentation).
///
/// # Errors
/// [`AcceptRefusal`], the first check that fails.
pub fn can_accept(
    player: &Player,
    quest: &Quest,
    place: &AcceptPlace,
    catalog: &QuestCatalog,
    settings: &QuestSettings,
    now: Timestamp,
) -> Result<(), AcceptRefusal> {
    if !catalog
        .offered_by(place.npc, place.zone)
        .contains(&quest.id)
    {
        return Err(AcceptRefusal::NotOffered);
    }
    eligible(player, quest)?;
    let log = &player.quests;
    if log.has_accepted(quest) {
        return Err(AcceptRefusal::AlreadyAccepted);
    }
    // A previous quest without a hash was never an asset: nobody can have finished it.
    let is_open = quest.previous.is_none_or(|previous| {
        previous
            .hash
            .is_some_and(|hash| log.has_finished_hash(hash))
    });
    if !is_open {
        return Err(AcceptRefusal::PreviousNotFinished);
    }
    if !log
        .finished(quest)
        .all(|finished| may_come_again(quest, finished, now))
    {
        return Err(AcceptRefusal::Finished);
    }
    let taken = log
        .accepted()
        .len()
        .saturating_add(log.pending_accepts().len());
    if taken >= settings.maximum_accepted {
        return Err(AcceptRefusal::ListFull);
    }
    if catalog.is_disabled_hash(quest.hash) {
        return Err(AcceptRefusal::Disabled);
    }
    Ok(())
}

/// When `quest`, accepted at `now`, ends unfinished; `None` for one without a time limit.
pub fn expires_at(quest: &Quest, now: Timestamp) -> Option<Timestamp> {
    const SECONDS_PER_MINUTE: i64 = 60;
    let minutes = i64::from(quest.expiration_minutes?);
    let limit = jiff::SignedDuration::from_secs(minutes.saturating_mul(SECONDS_PER_MINUTE));
    // A limit beyond the calendar is the end of the calendar.
    Some(now.checked_add(limit).unwrap_or(Timestamp::MAX))
}

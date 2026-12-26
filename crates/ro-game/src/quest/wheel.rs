//! The quest wheel (Phase 5 Task 14), read-only: whether a player may spin, and which quests the wheel can
//! give it. The instance rolls, and one job writes the quest and the wait ([`ro_db::WheelSpin`]).
//!
//! **The official conditions** (K227 (4), [`WheelSettings`]): level 84, a premium other than Elite, 24 hours
//! after a finished and 48 hours after a failed quest, no other quest against players. A spin is free; the
//! wait is its price, one for the two kinds.
//!
//! **No spin comes early.** The spin itself writes the wait of a failure, counted from the end of the
//! quest. Only a turn-in or an abandon, each in its own transaction, makes it shorter. So whatever is lost
//! after a spin, the wait stands.
//!
//! **A finished quest of the wheel may come again** (`guessed`: otherwise the wheel would be empty after ten
//! quests of a kind). The wheel is its only way: no NPC offers it.

use jiff::{SignedDuration, Timestamp};
use ro_content::quest::{KillTarget, Quest, QuestCatalog};
use ro_protocol::enums::{EPremiumType, EQuestSystemType};
use ro_util::QuestId;

use super::rules::{QuestSettings, eligible};
use crate::player::Player;

/// The rules of the wheel (K227 (4)): the setting `[quest_wheel]` (P9-355), part of
/// [`QuestSettings`]; the default is the official conditions, which the committed settings hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelSettings {
    /// The lowest level that may spin.
    pub minimum_level: i32,
    /// The premium that does not count.
    pub excluded_premium: EPremiumType,
    /// Hours from a turn-in to the next spin.
    pub wait_hours_after_success: u32,
    /// Hours from the end of a quest that was not finished to the next spin.
    pub wait_hours_after_failure: u32,
    /// No spin while another quest against players is accepted.
    pub excludes_player_kill_quest: bool,
}

impl Default for WheelSettings {
    fn default() -> Self {
        Self {
            minimum_level: 84,
            excluded_premium: EPremiumType::ElitePremium,
            wait_hours_after_success: 24,
            wait_hours_after_failure: 48,
            excludes_player_kill_quest: true,
        }
    }
}

/// Why the wheel does not turn. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpinRefusal {
    /// Not the wheel's quest system.
    #[error("another quest system")]
    OtherSystem,
    /// The level is too low.
    #[error("the level is too low")]
    Level,
    /// No premium, or the one that does not count.
    #[error("the active premium does not open the wheel")]
    Premium,
    /// The wait is not over.
    #[error("the next spin has not come yet")]
    Wait,
    /// A quest of the wheel is accepted, or a spin is under way.
    #[error("a quest of the wheel is accepted already")]
    Accepted,
    /// Another quest against players is accepted.
    #[error("a quest against players is accepted")]
    PlayerKillQuest,
    /// The list has no free place.
    #[error("the list of accepted quests is full")]
    ListFull,
    /// The wheel has no quest for this player.
    #[error("the wheel has no quest for the player")]
    Empty,
}

/// Whether `quest` is one of the wheel.
pub fn is_wheel_quest(quest: &Quest) -> bool {
    quest.system == EQuestSystemType::DynamicWheelQuest
}

fn is_against_players(quest: &Quest) -> bool {
    quest.tasks.kill_tasks().any(|(_, task)| {
        task.targets.iter().any(|target| match target {
            KillTarget::LunaskarPlayer | KillTarget::ProteanPlayer => true,
            KillTarget::Monster(_) => false,
        })
    })
}

/// Whether `player` may spin at `now`, whatever the wheel holds for it.
///
/// # Errors
/// [`SpinRefusal`], the first condition that is not met.
pub fn may_spin(
    player: &Player,
    catalog: &QuestCatalog,
    wheel: &WheelSettings,
    quests: &QuestSettings,
    now: Timestamp,
) -> Result<(), SpinRefusal> {
    let log = &player.quests;
    let accepted = || {
        log.accepted()
            .iter()
            .filter_map(move |q| catalog.quest(q.quest))
    };
    let waiting = log.pending_accepts();
    let taken = log.accepted().len().saturating_add(waiting.len());
    let excluded = u8::from(wheel.excluded_premium);
    let has_premium = player
        .premiums
        .active()
        .is_some_and(|entry| entry.kind.0 != excluded);
    let on_the_wheel = accepted()
        .chain(waiting.iter().filter_map(|q| catalog.quest(q.quest)))
        .any(is_wheel_quest);
    for (is_met, refusal) in [
        (player.level >= wheel.minimum_level, SpinRefusal::Level),
        (has_premium, SpinRefusal::Premium),
        (!on_the_wheel, SpinRefusal::Accepted),
        (
            log.next_spin().is_none_or(|at| now >= at),
            SpinRefusal::Wait,
        ),
        (
            !(wheel.excludes_player_kill_quest && accepted().any(is_against_players)),
            SpinRefusal::PlayerKillQuest,
        ),
        (taken < quests.maximum_accepted, SpinRefusal::ListFull),
    ] {
        if !is_met {
            return Err(refusal);
        }
    }
    Ok(())
}

/// The quests of `on_wheel` this player can get, all with the same chance (`guessed`): those it is eligible
/// for and has not accepted.
pub fn candidates(player: &Player, on_wheel: &[QuestId], catalog: &QuestCatalog) -> Vec<QuestId> {
    let fits = |quest: &&Quest| {
        eligible(player, quest).is_ok()
            && !player.quests.has_accepted(quest)
            && !player.quests.is_owed(quest.id)
            && !catalog.is_disabled_hash(quest.hash)
    };
    on_wheel
        .iter()
        .filter_map(|id| catalog.quest(*id))
        .filter(fits)
        .map(|quest| quest.id)
        .collect()
}

/// `hours` after `at`, in whole seconds as the database keeps it; the end of the calendar beyond it.
fn hours_after(at: Timestamp, hours: u32) -> Timestamp {
    let wait = SignedDuration::from_hours(i64::from(hours));
    let end = at.checked_add(wait).unwrap_or(Timestamp::MAX);
    // A part of a second is given to the wait.
    let whole = i64::from(end.subsec_nanosecond() > 0);
    Timestamp::from_second(end.as_second().saturating_add(whole)).unwrap_or(end)
}

impl WheelSettings {
    /// The next spin after a turn-in at `now`.
    pub fn after_success(&self, now: Timestamp) -> Timestamp {
        hours_after(now, self.wait_hours_after_success)
    }

    /// The next spin after a quest that ends unfinished at `now`: its wait counts from the end of its time
    /// when that lies before, so a quest that ran out while its player was away costs no second wait. A spin
    /// asks this too, with the end of the quest it gives.
    pub fn after_failure(&self, now: Timestamp, expires_at: Option<Timestamp>) -> Timestamp {
        let end = expires_at.map_or(now, |expires_at| expires_at.min(now));
        hours_after(end, self.wait_hours_after_failure)
    }
}

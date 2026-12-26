//! Which quests a kill counts for (Phase 5 Task 10), read-only. Who is credited at all is the instance's
//! part (`instance/quest_kill.rs`), as `OnDeathNative_Implementation` (0x1457A2840) decides it.
//!
//! **What counts.** A kill raises, for every credited player, every kill task that names the victim, by one
//! and never above what the task asks for. Two tasks of a quest or two quests that name the same monster both
//! count. Of the quests that ask for **player** kills only the first of the list with a task that is not full
//! counts: "several player-kill quests do not count at the same time" is official (patch notes 7.0.0, 9.3.1
//! and 10.0.0); that it is the first one is `guessed`.
//!
//! **What stops it:**
//! - the quest ran out, or its turn-in is under way;
//! - the kill was not in a zone of `quest_required_zone` (`quest.CheckQuestNeedZone`, 4 quests);
//! - the credited player does not stand in a quest area of the kind `regional_limit` asks for (20 quests);
//! - the hour is outside the task's window;
//! - a **wheel** quest for a party while the player is in none, and one for a single player when only its
//!   party earned the kill (`guessed`, G-P5-03). `is_party` and `is_only_solo` mean nothing on other quests:
//!   there the kills of party members count (official for Death Valley, patch notes 10.0.1).

use glam::Vec3;
use jiff::Timestamp;
use ro_content::quest::{KillTarget, Quest, QuestCatalog, TaskIndex};
use ro_content::{Nation, QuestArea};
use ro_protocol::enums::{EQuestAreaType, EQuestSystemType, EQuestTaskUpValueTypes};
use ro_util::{NpcId, QuestId, ZoneId};

use super::log::{AcceptedQuest, QuestLog, TurnInState};
use super::schedule::is_expired;
use crate::unit::PlayerId;

/// How far from the victim a party member may stand to be credited, metres (inline in 0x1457A2840, linear,
/// the border included).
pub const MEMBER_RANGE_M: f32 = 60.0;
/// The same in a dungeon room (`CurrentRomType` 4). No instance is one before Phase 7.
pub const MEMBER_RANGE_IN_A_DUNGEON_M: f32 = 100.0;

/// Death Valley: the zone of the level `L_IsleOfConquest_Revize` (`content.zone` 6000).
pub const DEATH_VALLEY: ZoneId = ZoneId(6_000);

/// Whether a monster of a zone `zone` instance whose row says `task_up` credits everyone in its damage
/// ledger, not only its top damager. `EveryDamagedUser` does everywhere; in Death Valley every monster does,
/// since patch notes 10.0.0 (25 Dec 2024, official): "in Death Valley one hit before the monster dies is
/// enough for quest credit" (P9-353). The monster rows of Death Valley leave `quest_task_up_type` empty, so
/// the zone decides; that the note means every monster of the zone is our reading.
pub fn credits_every_damager(zone: ZoneId, task_up: EQuestTaskUpValueTypes) -> bool {
    task_up == EQuestTaskUpValueTypes::EveryDamagedUser || zone == DEATH_VALLEY
}

/// Who died.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Victim {
    /// A monster of this template.
    Monster(NpcId),
    /// A player of this nation.
    Player(Nation),
}

impl Victim {
    /// What the kill tasks call it; `None` for a player without a nation.
    fn target(self) -> Option<KillTarget> {
        match self {
            Self::Monster(npc) => Some(KillTarget::Monster(npc)),
            Self::Player(nation) => KillTarget::player_of(nation),
        }
    }
}

/// Where and when the victim died.
#[derive(Debug, Clone, Copy)]
pub struct CreditPlace<'a> {
    /// The zone.
    pub zone: ZoneId,
    /// The quest areas of its level.
    pub areas: &'a [QuestArea],
    /// The moment.
    pub now: Timestamp,
    /// The hour of the server's zone at that moment ([`crate::game_day::server_hour`]).
    pub hour: u8,
}

/// Why a player is credited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditReason {
    /// It did the most damage to the monster: the loot owner.
    TopDamager,
    /// It damaged a monster that credits everyone who did (`EveryDamagedUser`).
    Damager,
    /// It killed the player, or the monster without an owner.
    Attacker,
    /// A member of its party is credited for one of the reasons above.
    PartyMember,
}

/// A player credited with the kill.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuestCredit {
    /// The player.
    pub player: PlayerId,
    /// Why.
    pub by: CreditReason,
    /// Where it stands.
    pub position: Vec3,
    /// Whether it is in a party.
    pub in_party: bool,
}

/// Adds `credit` to the credits of one victim, each player once: a player who earned the kill itself is
/// never listed as a mere party member.
pub fn add_credit(credits: &mut Vec<QuestCredit>, credit: QuestCredit) {
    match credits.iter_mut().find(|held| held.player == credit.player) {
        Some(held) if held.by == CreditReason::PartyMember => *held = credit,
        Some(_) => {}
        None => credits.push(credit),
    }
}

/// Looks up a player's quest log.
pub trait QuestLogs {
    /// The log of `player`; `None` for one that is not here.
    fn log(&self, player: PlayerId) -> Option<&QuestLog>;
}

/// A counter the kill raises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// The player.
    pub player: PlayerId,
    /// Its accepted quest.
    pub quest: QuestId,
    /// The kill task.
    pub task: TaskIndex,
    /// The kills with this one.
    pub new_value: i32,
}

/// Every counter the death of `victim` raises for the players `credited`, each of whom is listed once
/// ([`add_credit`]). By player, then in the order of its list, then by task.
pub fn credit(
    victim: Victim,
    place: &CreditPlace<'_>,
    credited: &[QuestCredit],
    catalog: &QuestCatalog,
    logs: &dyn QuestLogs,
) -> Vec<Progress> {
    let mut progress = Vec::new();
    // Most monsters stand in no quest.
    let Some(target) = victim
        .target()
        .filter(|target| !catalog.killed(*target).is_empty())
    else {
        return progress;
    };
    for who in credited {
        let Some(log) = logs.log(who.player) else {
            continue;
        };
        for accepted in log.accepted() {
            let Some(quest) = catalog.quest(accepted.quest) else {
                continue;
            };
            if !counts_for(quest, accepted, who, place) {
                continue;
            }
            let before = progress.len();
            for (task, asked) in quest.tasks.kill_tasks() {
                let counted = accepted.tasks.get(usize::from(task.0)).copied();
                let Some(counted) = counted.filter(|counted| *counted < asked.kills) else {
                    continue;
                };
                let in_time = asked.hours.is_none_or(|hours| hours.holds(place.hour));
                if in_time && asked.targets.contains(&target) {
                    progress.push(Progress {
                        player: who.player,
                        quest: quest.id,
                        task,
                        new_value: counted.saturating_add(1),
                    });
                }
            }
            if matches!(victim, Victim::Player(_)) && progress.len() > before {
                break;
            }
        }
    }
    progress
}

/// Whether a kill credited to `who` at `place` can count for its accepted quest at all (module
/// documentation).
fn counts_for(
    quest: &Quest,
    accepted: &AcceptedQuest,
    who: &QuestCredit,
    place: &CreditPlace<'_>,
) -> bool {
    if accepted.turn_in != TurnInState::Open || is_expired(accepted, place.now) {
        return false;
    }
    let conditions = &quest.conditions;
    if !conditions.zones.is_empty() && !conditions.zones.contains(&place.zone) {
        return false;
    }
    let mut areas = place.areas.iter();
    if conditions.area != EQuestAreaType::None
        && !areas.any(|area| area.kind == conditions.area && area.contains(who.position))
    {
        return false;
    }
    if quest.system == EQuestSystemType::DynamicWheelQuest {
        let is_lone_party_quest = quest.is_party && !who.in_party;
        let is_shared_solo_quest = quest.is_only_solo && who.by == CreditReason::PartyMember;
        return !is_lone_party_quest && !is_shared_solo_quest;
    }
    true
}

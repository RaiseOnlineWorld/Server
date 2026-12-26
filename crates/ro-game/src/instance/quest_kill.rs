//! What a kill counts for the quests of the players here (Phase 5 Task 10; apply phase).
//! [`crate::quest::progress`] knows which quests count; here stands who is credited, as
//! `OnDeathNative_Implementation` (0x1457A2840) decides it:
//!
//! - **A monster:** its top damager, who is its loot owner ([`Instance::loot_owner`]), not the last hitter;
//!   without one the last player that hit it. A monster whose `quest_task_up_type` is `EveryDamagedUser`,
//!   and every monster of Death Valley ([`credits_every_damager`]), credits everyone in its damage ledger. The ledger names the player whatever hit for it: a swing, a
//!   skill, an over-time effect of a caster that died meanwhile, or the assistant, which plays with the
//!   client's own requests.
//! - **A player:** the attacker, unless the same victim was killed too often in a row
//!   ([`crate::death::pvp::KillStreak`]).
//! - **Their parties:** every member that is alive and within 60 m of the victim, measured from the victim.
//!   Only a player of this instance can be: a member in another zone or channel, or one whose connection is
//!   lost, earns nothing while it is away. What it already counted stays. The party is the one of the moment of
//!   the death, as World last told it.
//!
//! The earner itself needs neither to be near nor alive (`guessed`: only the members' test was read).
//!
//! **No write per kill (K171).** A counter changes in memory and travels with the character's next save; a
//! crash loses the kills since then.
//!
//! **Scripts.** A quest with a `Killed` hook is told after its counters were raised. The kill never waits for
//! the script: an answer that must wait for script time waits in a queue of [`MAXIMUM_WAITING`].

use std::collections::VecDeque;
use std::sync::Arc;

use glam::Vec3;
use ro_content::quest::Quest;
use ro_protocol::enums::EQuestTaskUpValueTypes;
use ro_util::{NpcId, QuestId};
use slotmap::SlotMap;

use super::quest::kills_of;
use super::{Instance, InstancePlayer};
use crate::combat::validate::distance_m;
use crate::game_day::server_hour;
use crate::npc::NpcKey;
use crate::quest::context::script_context;
use crate::quest::log::QuestLog;
use crate::quest::progress::{
    CreditPlace, CreditReason, MEMBER_RANGE_M, Progress, QuestCredit, QuestLogs, Victim,
    add_credit, credit, credits_every_damager,
};
use crate::quest::script::{QuestAction, QuestHook, QuestScriptError, ScriptAnswer};
use crate::quest::wire::QuestCall;
use crate::server_zone::ServerZone;
use crate::unit::{PlayerId, UnitRef};

/// The kills that may wait for script time; one more is dropped, and counted in the log.
const MAXIMUM_WAITING: usize = 256;

/// The kills whose scripts could not be asked yet, oldest first.
#[derive(Debug, Default)]
pub(super) struct KilledScripts {
    waiting: VecDeque<(PlayerId, QuestId)>,
    dropped: u32,
}

impl KilledScripts {
    fn wait(&mut self, player: PlayerId, quest: QuestId) {
        if self.waiting.len() < MAXIMUM_WAITING {
            self.waiting.push_back((player, quest));
        } else {
            self.dropped = self.dropped.saturating_add(1);
        }
    }
}

struct Logs<'a>(&'a SlotMap<PlayerId, InstancePlayer>);

impl QuestLogs for Logs<'_> {
    fn log(&self, player: PlayerId) -> Option<&QuestLog> {
        Some(&self.0.get(player)?.player.quests)
    }
}

impl Instance {
    /// Player `id` alone kills `victim`, which stood where the player stands, between ticks. Test support
    /// only: production counts the deaths of real actors.
    #[doc(hidden)]
    pub fn quest_kill(&mut self, id: PlayerId, victim: Victim) {
        if let Some(at) = self.players.get(id).map(|p| p.player.unit.position) {
            self.credit_quests(victim, at, &[(id, CreditReason::TopDamager)]);
        }
    }

    /// The quest stage of the kill credit of the dead monster `key` of `template` with the loot owner
    /// `owner`, once per body life.
    pub(super) fn quest_credit_of_monster(
        &mut self,
        key: NpcKey,
        template: NpcId,
        owner: Option<PlayerId>,
    ) {
        let content = Arc::clone(&self.session.content);
        if content.quests.killed_by_template(template).is_empty() {
            return;
        }
        let Some(npc) = self.npcs.get(key) else {
            return;
        };
        let task_up = content
            .npc_stats
            .get(template)
            .map_or(EQuestTaskUpValueTypes::DefaultTaskUp, |stat| {
                stat.quest_task_up()
            });
        let credits_everyone = credits_every_damager(self.def.zone, task_up);
        let damagers = npc.ledger.entries().filter_map(|entry| match entry.by {
            UnitRef::Player(id) if self.players.contains_key(id) => Some((id, entry.last_hit.at)),
            _ => None,
        });
        let earned: Vec<(PlayerId, CreditReason)> = if credits_everyone {
            damagers
                .map(|(id, _)| (id, CreditReason::Damager))
                .collect()
        } else {
            let owner = owner.filter(|id| self.players.contains_key(*id));
            let top = owner.map(|id| (id, CreditReason::TopDamager));
            let last = || {
                let (id, _) = damagers.max_by_key(|(_, at)| *at)?;
                Some((id, CreditReason::Attacker))
            };
            top.or_else(last).into_iter().collect()
        };
        let at = npc.unit.position;
        self.credit_quests(Victim::Monster(template), at, &earned);
    }

    /// The quest stage of the kill of the player `victim` by `attacker`, whose reward was not refused.
    pub(super) fn quest_credit_of_player(&mut self, attacker: PlayerId, victim: PlayerId) {
        let Some(dead) = self.players.get(victim).map(|placed| &placed.player) else {
            return;
        };
        let (nation, at) = (dead.nation, dead.unit.position);
        self.credit_quests(
            Victim::Player(nation),
            at,
            &[(attacker, CreditReason::Attacker)],
        );
    }

    /// Counts the death of `victim` at `at` for the players that `earned` it and their parties.
    fn credit_quests(&mut self, victim: Victim, at: Vec3, earned: &[(PlayerId, CreditReason)]) {
        let Some(now) = self.quest_time() else {
            return;
        };
        let mut credited: Vec<QuestCredit> = Vec::new();
        for (id, by) in earned {
            let Some(placed) = self.players.get(*id) else {
                continue;
            };
            let character = placed.player.character;
            add_credit(
                &mut credited,
                QuestCredit {
                    player: *id,
                    by: *by,
                    position: placed.player.unit.position,
                    in_party: self.party_of(character).is_some(),
                },
            );
            for member in self.party_members_here(character) {
                let Some(mate) = self.players.get(member).filter(|_| member != *id) else {
                    continue;
                };
                let position = mate.player.unit.position;
                if mate.player.is_dead() || distance_m(at, position) > MEMBER_RANGE_M {
                    continue;
                }
                add_credit(
                    &mut credited,
                    QuestCredit {
                        player: member,
                        by: CreditReason::PartyMember,
                        position,
                        in_party: true,
                    },
                );
            }
        }
        // The players of one server share its zone (`server_utc_offset_hours`); the first one's is read.
        let zone = earned
            .iter()
            .find_map(|(id, _)| self.players.get(*id))
            .map_or_else(ServerZone::default, |placed| placed.player.server_zone);
        let content = Arc::clone(&self.session.content);
        // The level the instance runs, an event or rotation level too (Phase 4 audit C-7).
        let level = self.player_level().map(str::to_owned);
        let place = CreditPlace {
            zone: self.def.zone,
            areas: level
                .as_deref()
                .map_or(&[], |path| content.quest_areas.areas_in(path)),
            now,
            hour: server_hour(now, zone),
        };
        let logs = Logs(&self.players);
        let progress = credit(victim, &place, &credited, &content.quests, &logs);
        self.count_kills(&progress);
    }

    /// Raises the counters of `progress`, which is ordered by player and quest, tells each client once per
    /// quest and asks the scripts that want to know.
    fn count_kills(&mut self, progress: &[Progress]) {
        let content = Arc::clone(&self.session.content);
        let mut changed: Vec<(PlayerId, QuestId)> = Vec::new();
        for step in progress {
            let quest = content.quests.quest(step.quest);
            let Some(kills) = quest.and_then(|quest| kills_of(quest, step.task)) else {
                continue;
            };
            let Some(placed) = self.players.get_mut(step.player) else {
                continue;
            };
            let log = &mut placed.player.quests;
            // A quest that is being reset takes nothing any more.
            if log.raise(step.quest, step.task, 1, kills).is_none() {
                continue;
            }
            let entry = (step.player, step.quest);
            if changed.last() != Some(&entry) {
                changed.push(entry);
            }
        }
        for (id, quest) in changed {
            let record = self.zone.as_deref().and_then(|zone| {
                let player = &self.players.get(id)?.player;
                player.quest_task_updated(quest, &zone.quest_assets)
            });
            if let Some(record) = record {
                self.quest_call(id, QuestCall::Task(Box::new(record)));
            }
            if self.quest_scripts.handles(quest, QuestHook::Killed) && !self.ask_killed(id, quest) {
                self.killed_scripts.wait(id, quest);
            }
        }
    }

    /// Start of the apply phase, after the accepts that waited: the kills whose scripts had no time.
    pub(super) fn killed_scripts_pass(&mut self) {
        let mut waiting = std::mem::take(&mut self.killed_scripts.waiting);
        // Those of a player whose leave is among the tick's effects wait; the leave ends them.
        let mut later = std::collections::VecDeque::new();
        while let Some((id, quest)) = waiting.pop_front() {
            if self.leaves_in_tick.has(id) {
                later.push_back((id, quest));
                continue;
            }
            if !self.ask_killed(id, quest) {
                waiting.push_front((id, quest));
                break;
            }
        }
        later.append(&mut waiting);
        self.killed_scripts.waiting = later;
        let dropped = std::mem::take(&mut self.killed_scripts.dropped);
        if dropped > 0 {
            tracing::warn!(
                dropped,
                "kills whose quest scripts were not asked: too many wait for script time"
            );
        }
    }

    /// Asks the script of `quest` about a kill that was counted for player `id`, and does what it answers;
    /// `false` when the scripts have no time left in this tick.
    fn ask_killed(&mut self, id: PlayerId, quest: QuestId) -> bool {
        let content = Arc::clone(&self.session.content);
        let (Some(quest), Some(placed)) = (content.quests.quest(quest), self.players.get(id))
        else {
            return true;
        };
        // Given up, finished or reset since the kill.
        if placed.player.quests.get(quest.id).is_none() {
            return true;
        }
        let character_id = placed.player.character.0;
        let needs = self.quest_scripts.needs(quest.id);
        let context = script_context(&placed.player, quest, needs, &content.quests);
        match self
            .quest_scripts
            .ask(QuestHook::Killed, quest.id, &context)
        {
            Ok(ScriptAnswer::Standard(actions)) => self.after_kill(id, quest, &actions),
            Err(QuestScriptError::OverBudget) => return false,
            Ok(ScriptAnswer::Refuse(_)) => tracing::error!(
                character_id,
                quest_id = quest.id.0,
                "a quest script cannot refuse a kill; the kill counts"
            ),
            Err(error) => tracing::error!(
                character_id,
                quest_id = quest.id.0,
                %error,
                "no answer of the quest script to a kill; the kill counts"
            ),
        }
        true
    }

    /// Carries out what the script of `quest` asked for after a kill: progress and texts. With anything else
    /// in it, or with progress that cannot be, nothing of the answer is done.
    fn after_kill(&mut self, id: PlayerId, quest: &Quest, actions: &[QuestAction]) {
        let is_possible = actions.iter().all(|action| match action {
            QuestAction::AddProgress { task, amount } => {
                *amount >= 1 && kills_of(quest, *task).is_some()
            }
            QuestAction::Say(_) => true,
            QuestAction::GiveItem { .. }
            | QuestAction::TakeItem { .. }
            | QuestAction::WaiveTask { .. } => false,
        });
        if !is_possible {
            tracing::error!(
                quest_id = quest.id.0,
                ?actions,
                "a quest script asked for something a kill cannot do; nothing of it is done"
            );
            return;
        }
        let mut is_changed = false;
        for action in actions {
            match action {
                QuestAction::AddProgress { task, amount } => {
                    is_changed |= self.raise_counter(id, quest, *task, *amount);
                }
                QuestAction::Say(text) => self.quest_say(id, text),
                _ => {}
            }
        }
        if is_changed {
            self.tell_quest_entry(id, quest.id);
        }
    }

    /// Raises the counter `task` of `quest` by `amount`, never above what the task asks for; whether it
    /// changed.
    pub(super) fn raise_counter(
        &mut self,
        id: PlayerId,
        quest: &Quest,
        task: ro_content::quest::TaskIndex,
        amount: i32,
    ) -> bool {
        let (Some(kills), Some(placed)) = (kills_of(quest, task), self.players.get_mut(id)) else {
            return false;
        };
        let log = &mut placed.player.quests;
        log.raise(quest.id, task, amount, kills).is_some()
    }

    /// Tells the client of player `id` the present state of its accepted quest `quest`, which changed
    /// without a kill.
    pub(super) fn tell_quest_entry(&mut self, id: PlayerId, quest: QuestId) {
        let record = self.zone.as_deref().and_then(|zone| {
            let player = &self.players.get(id)?.player;
            player.quest_entry_changed(quest, &zone.quest_assets)
        });
        if let Some(record) = record {
            self.quest_call(id, QuestCall::Changed(Box::new(record)));
        }
    }
}

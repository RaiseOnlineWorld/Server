//! Turning quests in, and the quest part of an item transaction's answer (Phase 5 Tasks 9b and 11,
//! [`crate::quest::turn_in`]; apply phase).
//!
//! **A turn-in**, in order: the reference names a quest that is accepted, in time and held by no other job;
//! the NPC gate and the NPC of the quest's end, or auto complete for a request from afar; the script at
//! `CanTurnIn` if it has that hook; the tasks and the rewards ([`plan_turn_in`]); the script at `TurnedIn`,
//! always; then one Exchange. Nothing of the player changes before its commit.
//!
//! **What stops a second payment.** From the start of the Exchange the log holds the quest under the
//! transaction's id, so another request for it, in the same tick too, finds it under way. After the commit
//! it is no longer accepted. The database asks for the same number of completions as memory. After a lost
//! answer the player leaves, no save carries the quest, and the next entry reads what was written.
//!
//! **A turn-in that waits**, one per player, is asked again from the first check in the next ticks: for
//! script time, for another exchange of the player, or for the save that clears the points of the quest's
//! last completion. The first two end after [`crate::quest::rules::QuestSettings::script_wait`]; the last
//! one as soon as the save is confirmed, or after [`MOST_CLEARING_SAVES`] saves of its own cleared nothing.
//! It ends with the player's stay.
//!
//! **After the commit** the quest is finished in the log first, with its owed points; then the battle points
//! and the experience are added and a save is queued, which clears them. A level-up queues one by itself, so
//! the experience comes last.

use std::sync::Arc;
use std::time::Instant;

use ro_content::Quest;
use ro_db::QuestWrite;
use ro_net_ue::NetGuid;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_protocol::ue::ObjectRef;
use ro_util::{Exp, QuestId};

use super::Instance;
use super::quest::{NOT_ACCEPTED_TEXT, items_taken};
use crate::death::DeathCall;
use crate::item::{Counterpart, ItemCall, ItemTxn, TxnLimits, TxnNotice};
use crate::npc_interaction::{InteractionRefusal, NpcActorRef, NpcFunction, gate};
use crate::quest::QuestNotice;
use crate::quest::context::script_context;
use crate::quest::script::{QuestAction, QuestHook, QuestScriptError, ScriptAnswer};
use crate::quest::turn_in::{
    MOST_CLEARING_SAVES, Told, TurnInAnswer, TurnInRefusal, TurnInTerms, may_turn_in, plan_turn_in,
};
use crate::quest::wheel::is_wheel_quest;
use crate::quest::wire::QuestCall;
use crate::shop::wire::GoldChangeKind;
use crate::unit::PlayerId;

/// The line after a turn-in whose experience the client's switch refused (K239 (5); our own text).
const EXPERIENCE_OFF_TEXT: &str =
    "Your experience gain is turned off: the quest gave no experience.";

/// A turn-in as the client asked for it.
#[derive(Debug, Clone)]
struct TurnInAsk {
    quest: QuestId,
    reward: i32,
    /// `None`: from afar.
    npc: Option<NpcActorRef>,
}

/// What a turn-in waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WaitsFor {
    /// Script time.
    Scripts,
    /// The commit of another exchange of the player.
    Exchange,
    /// The save that clears the points of the quest's last completion.
    Save,
}

/// A turn-in that is asked again.
#[derive(Debug, Clone)]
pub(super) struct WaitingTurnIn {
    ask: TurnInAsk,
    reason: WaitsFor,
    /// Since when it waits for this.
    since: Instant,
    /// The saves it queued while it waits for [`WaitsFor::Save`].
    clearing_saves: u8,
}

/// Why a turn-in did not start. Nothing changed.
#[derive(Debug, thiserror::Error)]
enum NotTurnedIn {
    #[error("it has to wait for {0:?}")]
    Wait(WaitsFor),
    #[error("the player is leaving")]
    Leaving,
    #[error("the server clock is out of range")]
    Clock,
    #[error(transparent)]
    Npc(#[from] InteractionRefusal),
    #[error("the quest does not end at this NPC")]
    OtherNpc,
    #[error("the quest cannot be finished from afar")]
    NotRemote,
    #[error(transparent)]
    Refused(#[from] TurnInRefusal),
    #[error("the quest script refused it")]
    Script(String),
    #[error(transparent)]
    NoAnswer(QuestScriptError),
    #[error("the quest script asked for something a turn-in cannot do")]
    Request,
}

/// The tasks the answer of `CanTurnIn` waives.
fn waived(answer: ScriptAnswer) -> Result<TurnInAnswer, NotTurnedIn> {
    let ScriptAnswer::Standard(asked) = answer else {
        return Err(NotTurnedIn::Request);
    };
    let mut tasks = TurnInAnswer::default();
    for action in asked {
        match action {
            QuestAction::WaiveTask { task } => tasks.waived.push(task),
            _ => return Err(NotTurnedIn::Request),
        }
    }
    Ok(tasks)
}

impl Instance {
    /// Apply phase: `TurnInQuest` of the player `id` for `quest`.
    pub(super) fn on_turn_in(
        &mut self,
        id: PlayerId,
        quest: QuestId,
        reward: i32,
        npc: Option<ObjectRef>,
        is_remote: bool,
    ) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.waiting_turn_in.is_some() {
            tracing::debug!(
                character_id = placed.player.character.0,
                quest_id = quest.0,
                "turn-in while another one waits dropped"
            );
            return;
        }
        let nobody = || ObjectRef::new(NetGuid::NULL.0);
        let ask = TurnInAsk {
            quest,
            reward,
            npc: (!is_remote).then(|| NpcActorRef(npc.unwrap_or_else(nobody))),
        };
        self.try_turn_in(id, ask, None);
    }

    /// A turn-in from afar between ticks, for a player without a UDP session. Test support only: production
    /// takes the request from the session, which names the quest by its asset.
    #[doc(hidden)]
    pub fn turn_in_from_afar(&mut self, id: PlayerId, quest: QuestId, reward: i32) {
        self.on_turn_in(id, quest, reward, None, true);
    }

    /// Asks the turn-ins that wait again, the longest waiting first; one whose time is over is dropped.
    pub(super) fn turn_in_pass(&mut self) {
        let leaves = &self.leaves_in_tick;
        let mut waiting: Vec<(Instant, PlayerId)> = self
            .players
            .iter()
            .filter(|(id, _)| !leaves.has(*id))
            .filter_map(|(id, placed)| Some((placed.waiting_turn_in.as_ref()?.since, id)))
            .collect();
        waiting.sort_by_key(|(since, _)| *since);
        for (since, id) in waiting {
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            let Some(waiting) = placed.waiting_turn_in.take() else {
                continue;
            };
            let waited = self.tick_at.saturating_duration_since(since);
            if waiting.reason != WaitsFor::Save && waited >= self.quest_settings.script_wait {
                tracing::warn!(
                    character_id = placed.player.character.0,
                    quest_id = waiting.ask.quest.0,
                    reason = ?waiting.reason,
                    ?waited,
                    "turn-in dropped: it waited too long"
                );
                self.tell_turn_in_refused(id, TurnInRefusal::NotNow);
                continue;
            }
            let before = (waiting.reason, since, waiting.clearing_saves);
            self.try_turn_in(id, waiting.ask, Some(before));
        }
    }

    /// Judges `ask` and starts it, keeps it for the next tick or drops it. `before` is what it waited for
    /// until now, since when, and the clearing saves it queued.
    fn try_turn_in(
        &mut self,
        id: PlayerId,
        ask: TurnInAsk,
        before: Option<(WaitsFor, Instant, u8)>,
    ) {
        let refusal = match self.judge_turn_in(id, &ask) {
            Ok((txn, notice)) => return self.start_turn_in(id, txn, notice),
            Err(refusal) => refusal,
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        let quest_id = ask.quest.0;
        match refusal {
            NotTurnedIn::Wait(reason) => {
                let (since, saves) = before
                    .filter(|(old, _, _)| *old == reason)
                    .map_or((self.tick_at, 0), |(_, since, saves)| (since, saves));
                // The save that would clear the points was dropped, or none was queued yet.
                let needs_save = reason == WaitsFor::Save && placed.save_words.is_empty();
                if needs_save && saves >= MOST_CLEARING_SAVES {
                    tracing::error!(
                        character_id,
                        quest_id,
                        saves,
                        "turn-in dropped: its saves did not clear the owed points of the last completion"
                    );
                    self.tell_turn_in_refused(id, TurnInRefusal::NotWritten);
                    return;
                }
                let clearing_saves = if needs_save {
                    saves.saturating_add(1)
                } else {
                    saves
                };
                placed.waiting_turn_in = Some(WaitingTurnIn {
                    ask,
                    reason,
                    since,
                    clearing_saves,
                });
                if needs_save {
                    self.save_progression(id);
                }
            }
            NotTurnedIn::Refused(refusal) => {
                if let TurnInRefusal::Item(error) = refusal {
                    tracing::error!(character_id, quest_id, %error, "quest not turned in");
                } else {
                    tracing::debug!(character_id, quest_id, %refusal, "quest not turned in");
                }
                self.tell_turn_in_refused(id, refusal);
            }
            NotTurnedIn::Script(text) => {
                tracing::debug!(character_id, quest_id, "turn-in refused by its script");
                self.quest_say(id, &text);
            }
            NotTurnedIn::NoAnswer(_) | NotTurnedIn::Request | NotTurnedIn::Clock => {
                tracing::error!(character_id, quest_id, %refusal, "quest not turned in");
                self.tell_turn_in_refused(id, TurnInRefusal::NotWritten);
            }
            // The client offers none of these (`guessed`: it hears nothing, as at an accept); only a player too
            // far from the NPC hears the client's own line, as at a shop (P9-344).
            NotTurnedIn::Leaving
            | NotTurnedIn::Npc(_)
            | NotTurnedIn::OtherNpc
            | NotTurnedIn::NotRemote => {
                tracing::debug!(character_id, quest_id, %refusal, "quest not turned in");
                if let NotTurnedIn::Npc(InteractionRefusal::OutOfRange { .. }) = refusal {
                    self.queue_item_call(id, ItemCall::NpcDistanceError);
                }
            }
        }
    }

    /// The checks of a turn-in (module documentation); nothing but the script host changes.
    fn judge_turn_in(
        &mut self,
        id: PlayerId,
        ask: &TurnInAsk,
    ) -> Result<(ItemTxn, QuestNotice), NotTurnedIn> {
        let content = Arc::clone(&self.session.content);
        let catalog = &content.quests;
        let now = self.quest_time().ok_or(NotTurnedIn::Clock)?;
        let quest = catalog.quest(ask.quest).ok_or(TurnInRefusal::NotAccepted)?;
        let placed = self.players.get(id).ok_or(NotTurnedIn::Leaving)?;
        let player = &placed.player;
        if placed.is_leaving() || placed.transfer_pending() {
            return Err(NotTurnedIn::Leaving);
        }
        match may_turn_in(player, quest, catalog, now) {
            Ok(_) => {}
            Err(TurnInRefusal::Owed) => return Err(NotTurnedIn::Wait(WaitsFor::Save)),
            Err(refusal) => return Err(refusal.into()),
        }
        if player.has_pending_txn() {
            return Err(NotTurnedIn::Wait(WaitsFor::Exchange));
        }
        let counterpart = match &ask.npc {
            Some(npc) => {
                let view = self.view();
                let settings = &content.mechanics;
                let npc = gate(placed, npc, NpcFunction::Quest, &view, settings)?;
                if !catalog.ends_at(quest.id, npc.npc, self.def.zone) {
                    return Err(NotTurnedIn::OtherNpc);
                }
                Counterpart::Npc(npc.npc)
            }
            None if !quest.is_auto_complete => return Err(NotTurnedIn::NotRemote),
            None if player.is_dead() || player.is_busy() => {
                return Err(TurnInRefusal::NotNow.into());
            }
            None => Counterpart::None,
        };
        let limits = TxnLimits::for_player(player, self.item_deps.gold_carry_cap);
        let terms = TurnInTerms {
            reward: ask.reward,
            gains_experience: !placed.xp_gain_disabled,
            next_spin: is_wheel_quest(quest).then(|| self.quest_settings.wheel.after_success(now)),
            counterpart,
            limits: &limits,
            now,
        };
        let context = script_context(player, quest, self.quest_scripts.needs(quest.id), catalog);

        // Both hooks or none: a hook is never asked twice for one turn-in (P9-363).
        if !self
            .quest_scripts
            .has_room(quest.id, &[QuestHook::CanTurnIn, QuestHook::TurnedIn])
        {
            return Err(NotTurnedIn::Wait(WaitsFor::Scripts));
        }
        let mut answer = waived(ask_script(
            &mut self.quest_scripts,
            QuestHook::CanTurnIn,
            quest,
            &context,
        )?)?;
        let plain = plan_turn_in(player, quest, &answer, &terms, &content)?;
        let asked = ask_script(
            &mut self.quest_scripts,
            QuestHook::TurnedIn,
            quest,
            &context,
        )?;
        let ScriptAnswer::Standard(actions) = asked else {
            return Err(NotTurnedIn::Request);
        };
        let has_items = |action: &QuestAction| {
            matches!(
                action,
                QuestAction::GiveItem { .. } | QuestAction::TakeItem { .. }
            )
        };
        let is_possible =
            |action: &QuestAction| has_items(action) || matches!(action, QuestAction::Say(_));
        if !actions.iter().all(is_possible) {
            return Err(NotTurnedIn::Request);
        }
        let txn = if actions.iter().any(has_items) {
            answer.requests.clone_from(&actions);
            plan_turn_in(player, quest, &answer, &terms, &content)?
        } else {
            plain
        };
        let has_experience = quest
            .rewards
            .experience_for(player.premiums.active().is_some())
            .0
            > 0;
        let notice = QuestNotice {
            quest: quest.id,
            is_turn_in: true,
            taken: (quest.tasks.bring_tasks().iter().map(|task| task.item))
                .chain(items_taken(&actions))
                .collect(),
            gold: quest.rewards.gold,
            cap: self.item_deps.gold_carry_cap,
            actions,
            is_experience_off: has_experience && !terms.gains_experience,
            npc: None,
        };
        Ok((txn, notice))
    }

    /// Starts the Exchange of a turn-in. The log holds the quest before the queue gets the job: nothing can
    /// fail after that.
    fn start_turn_in(&mut self, id: PlayerId, txn: ItemTxn, notice: QuestNotice) {
        let txn_id = self.upcoming_txn_id();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if let Err(refusal) = placed.player.quests.begin_turn_in(notice.quest, txn_id) {
            tracing::error!(
                character_id = placed.player.character.0,
                quest_id = notice.quest.0,
                ?refusal,
                "the log does not take a turn-in it was asked about"
            );
            return;
        }
        // Refused at once: `quest_txn_refused` opens the quest again and tells the player.
        self.start_noticed_txn(id, txn, TxnNotice::Quest(Box::new(notice)));
    }

    /// Tells the player `id` why its quest is not turned in: the official line, or ours where there is none.
    fn tell_turn_in_refused(&mut self, id: PlayerId, refusal: TurnInRefusal) {
        match refusal.told() {
            Some(Told::Official(line)) => {
                if let Some(placed) = self.players.get(id) {
                    let record = placed.player.quest_refused_line(line);
                    self.quest_call(id, QuestCall::Refused(Box::new(record)));
                }
            }
            Some(Told::Ours(text)) => self.quest_say(id, text),
            None => {}
        }
    }

    /// The transaction of `notice` was refused, at its start or by the database: its quest is free again.
    pub(super) fn quest_txn_refused(&mut self, id: PlayerId, notice: &QuestNotice) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let log = &mut placed.player.quests;
        let Some(txn) = log.waiting_txn(notice.quest) else {
            return;
        };
        if log.release_accept(txn).is_some() {
            self.quest_say(id, NOT_ACCEPTED_TEXT);
        } else if log.turn_in_refused(txn).is_some() {
            self.tell_turn_in_refused(id, TurnInRefusal::NotWritten);
        }
    }

    /// Whether `txn` of player `id` committed is unknown: no save of this stay writes its quest. An accept
    /// that waits is in no save anyway.
    pub(super) fn quest_txn_unknown(&mut self, id: PlayerId, txn: Option<&ItemTxn>) {
        if let (Some(txn), Some(placed)) = (txn, self.players.get_mut(id)) {
            placed.player.quests.turn_in_unknown(txn.id());
        }
    }

    /// `txn` of player `id` committed and its items are in the bag: its quest, if it has one, is accepted or
    /// finished now.
    pub(super) fn quest_txn_applied(&mut self, id: PlayerId, txn: &ItemTxn, notice: &TxnNotice) {
        let (Some(write), TxnNotice::Quest(notice)) = (txn.quest(), notice) else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let Some(quest) = content.quests.quest(notice.quest) else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let character_id = player.character.0;
        let done = match write {
            QuestWrite::Accept(row) => {
                let taken = player.quests.accept_committed(
                    txn.id(),
                    quest,
                    row.accepted_at,
                    row.expires_at,
                );
                match taken {
                    Ok(_) => self.quest_taken(id, quest, notice.npc, &notice.actions),
                    Err(refusal) => tracing::error!(
                        character_id,
                        quest_id = quest.id.0,
                        ?refusal,
                        "a committed accept is not in the log until the next entry"
                    ),
                }
                return;
            }
            QuestWrite::Complete(done) => *done,
        };
        // The client looks the quest up by the place it still has in its own list.
        let mut accepted = player.quests.accepted().iter();
        let index = accepted.position(|accepted| accepted.quest == quest.id);
        let ended =
            player
                .quests
                .turned_in(txn.id(), done.completed_at, done.repeatable_at, done.owed);
        if ended.is_none() {
            tracing::error!(
                character_id,
                quest_id = quest.id.0,
                "a committed turn-in the log does not hold; its points come with the next entry"
            );
            return;
        }
        if done.next_spin.is_some() {
            player.quests.set_next_spin(done.next_spin);
        }
        tracing::info!(
            character_id,
            quest_id = quest.id.0,
            key = %quest.key,
            experience = done.owed.experience,
            battle_points = done.owed.battle_points,
            gold = notice.gold.0,
            "quest turned in"
        );
        // A quest gives total and monthly battle points alike. The save that names the mark pays them out of
        // the quest's row: they are no difference of ours (`crate::player::points`).
        let points = done.owed.battle_points;
        player.credit_battle_points(points, points);
        let loyalty = (points != 0).then(|| DeathCall::LoyaltyChange(player.loyalty_change()));
        // The order of the official answer (docs/phase-5/re-turn-in-answers.md); the items came before.
        let finished = index.map(|index| player.quest_accept_completed(index));
        let gold = (notice.gold.0 > 0)
            .then(|| player.gold_change(GoldChangeKind::Sale, notice.gold, notice.cap));
        if let Some(record) = finished {
            self.quest_call(id, QuestCall::Finished(record));
        }
        match gold.transpose() {
            Ok(None) => {}
            Ok(Some(record)) => self.queue_item_call(id, ItemCall::ChangeGold(record)),
            Err(error) => tracing::error!(
                character_id,
                quest_id = quest.id.0,
                %error,
                "the gold of a quest was given but not told"
            ),
        }
        if let Some(call) = loyalty {
            self.queue_death_call(id, call);
        }
        for action in &notice.actions {
            if let QuestAction::Say(text) = action {
                self.quest_say(id, text);
            }
        }
        if notice.is_experience_off {
            self.quest_say(id, EXPERIENCE_OFF_TEXT);
        }
        if done.owed.experience > 0 {
            let amount = Exp(done.owed.experience);
            self.credit_exp(id, amount, EExpChangeProcessTye::Quest);
        }
        if !done.owed.is_empty() {
            self.save_progression(id);
        }
    }
}

/// Asks the script of `quest` at `hook`: its standard answer, or why there is none.
fn ask_script(
    scripts: &mut super::quest_scripts::ScriptHost,
    hook: QuestHook,
    quest: &Quest,
    context: &crate::quest::script::QuestContext,
) -> Result<ScriptAnswer, NotTurnedIn> {
    match scripts.ask(hook, quest.id, context) {
        Ok(ScriptAnswer::Refuse(text)) => Err(NotTurnedIn::Script(text)),
        Ok(answer) => Ok(answer),
        Err(QuestScriptError::OverBudget) => Err(NotTurnedIn::Wait(WaitsFor::Scripts)),
        Err(error) => Err(NotTurnedIn::NoAnswer(error)),
    }
}

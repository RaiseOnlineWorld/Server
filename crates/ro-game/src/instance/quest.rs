//! Accepting and giving up quests in the instance (Phase 5 Task 9a, [`crate::quest`]; apply phase).
//!
//! **An accept**, in order: the reference names a quest; the NPC gate; the rules
//! ([`crate::quest::rules::can_accept`]); the quest's script, at `CanAccept` if it has that hook and at
//! `Accepted` always; then [`QuestEffect::Accept`], whose apply asks the rules again and takes the quest
//! into the log. The requests of one tick are served one after the other, each against what the one before
//! it left, so two accepts of a quest take it once and two quests cannot share the last free place.
//!
//! **The script decides nothing alone.** It can refuse. What it asks for besides is checked here. No answer,
//! no accept: the data is not enough, because a script may exist to refuse.
//!
//! **An accept that moves items** ([`crate::quest::delivery`], Task 9b) is one Exchange with the quest row
//! in it. Until its commit the log holds the quest: it counts for the limit and the hash rule, no save
//! carries it, and the client hears of quest and items together afterwards. A refusal frees it; after a lost
//! answer the player leaves, as for every Exchange, and the next entry reads what the database holds.
//!
//! **An accept that waits.** When the scripts have no time left in this tick the request waits, one per
//! player, and starts again from the first check in the next one ([`Instance::quest_pass`]). It waits in the
//! player's record: a player who leaves takes it along, and one whose zone transfer began meanwhile is
//! refused by the gate. So no quest is taken on the way to another zone.
//!
//! **What is lost in a crash.** An accept without an item is written with the character's next save; before
//! it the player accepts again. Giving a quest up is a job of its own ([`Instance::abandon_quest`]).

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use ro_content::Quest;
use ro_content::quest::TaskIndex;
use ro_net_ue::NetGuid;
use ro_protocol::enums::QuestLogEvent;
use ro_protocol::ue::ObjectRef;
use ro_util::{Gold, ItemId, QuestId};

use super::Instance;
use crate::effect::Effect;
use crate::item::{Counterpart, ItemCall, ItemTxn, TxnLimits, TxnNotice};
use crate::npc_interaction::{InteractionRefusal, NpcActorRef, NpcFunction, gate};
use crate::quest::context::script_context;
use crate::quest::delivery::{AcceptTerms, DeliveryRefusal, plan_accept};
use crate::quest::rules::{self, AcceptPlace, AcceptRefusal};
use crate::quest::script::{QuestAction, QuestHook, QuestScriptError, ScriptAnswer};
use crate::quest::wire::QuestCall;
use crate::quest::{QuestEffect, QuestNotice, QuestRpc};
use crate::unit::PlayerId;

/// What the player reads when its quest cannot be accepted for a reason the client could not see (`guessed`).
pub(super) const NOT_ACCEPTED_TEXT: &str = "The quest could not be accepted.";

/// An accept that waits for script time or for the commit of another exchange.
#[derive(Debug, Clone)]
pub(super) struct WaitingAccept {
    quest: QuestId,
    npc: NpcActorRef,
    /// When the client asked.
    since: Instant,
}

/// Why an accept did not go through. Nothing changed.
#[derive(Debug, thiserror::Error)]
enum NotAccepted {
    /// The scripts have no time left in this tick, or an exchange of the player is not committed yet: a
    /// turn-in a moment ago, which opens the next quest of its chain.
    #[error("it has to wait")]
    Wait,
    /// The player is gone or on its way out.
    #[error("the player is leaving")]
    Leaving,
    /// The clock cannot be read as a date.
    #[error("the server clock is out of range")]
    Clock,
    #[error(transparent)]
    Npc(#[from] InteractionRefusal),
    #[error(transparent)]
    Rules(#[from] AcceptRefusal),
    /// The script refused, with its text for the player.
    #[error("the quest script refused it")]
    Script(String),
    /// The script gave no answer.
    #[error(transparent)]
    NoAnswer(QuestScriptError),
    /// The script asked for something an accept cannot do.
    #[error("the quest script asked for {0}")]
    Request(&'static str),
}

/// Whether an accept of `quest` can carry out what its script asked for.
fn check_actions(quest: &Quest, actions: &[QuestAction]) -> Result<(), NotAccepted> {
    for action in actions {
        match action {
            QuestAction::WaiveTask { .. } => {
                return Err(NotAccepted::Request("a waived task at an accept"));
            }
            QuestAction::AddProgress { task, amount } => {
                if *amount < 1 || kills_of(quest, *task).is_none() {
                    return Err(NotAccepted::Request("progress of a task that is not there"));
                }
            }
            QuestAction::GiveItem { .. } | QuestAction::TakeItem { .. } | QuestAction::Say(_) => {}
        }
    }
    Ok(())
}

/// The items a script asked to take.
pub(super) fn items_taken(actions: &[QuestAction]) -> impl Iterator<Item = ItemId> + '_ {
    actions.iter().filter_map(|action| match action {
        QuestAction::TakeItem { item, .. } => Some(*item),
        _ => None,
    })
}

/// The kills the kill task `task` of `quest` asks for.
pub(super) fn kills_of(quest: &Quest, task: TaskIndex) -> Option<i32> {
    let mut tasks = quest.tasks.kill_tasks();
    tasks.find_map(|(index, asked)| (index == task).then_some(asked.kills))
}

impl Instance {
    /// A quest request of the player `id` between ticks, as if its client sent it. Test support only (a
    /// player without a connection): production takes requests from the UDP session.
    #[doc(hidden)]
    pub fn quest_request(&mut self, id: PlayerId, rpc: QuestRpc) {
        self.on_quest_rpc(id, rpc);
    }

    /// Changes our own quest rules: the `[quest]` settings ([`super::spawn_zone_instance`], P9-294), and the
    /// tests' own.
    pub fn set_quest_settings(&mut self, settings: rules::QuestSettings) {
        self.quest_settings = settings;
    }

    /// Apply phase: one quest request of the player `id` (the inbound seam).
    pub(super) fn on_quest_rpc(&mut self, id: PlayerId, rpc: QuestRpc) {
        match rpc {
            QuestRpc::Accept { quest, npc } => {
                let Some(quest) = self.named_quest(id, quest.as_ref()) else {
                    return;
                };
                let Some(placed) = self.players.get(id) else {
                    return;
                };
                if let Some(waiting) = &placed.waiting_accept {
                    tracing::debug!(
                        character_id = placed.player.character.0,
                        quest_id = quest.0,
                        waiting = waiting.quest.0,
                        "quest accept while another one waits dropped"
                    );
                    return;
                }
                let nobody = || ObjectRef::new(NetGuid::NULL.0);
                let ask = WaitingAccept {
                    quest,
                    npc: NpcActorRef(npc.unwrap_or_else(nobody)),
                    since: self.tick_at,
                };
                self.try_accept(id, ask);
            }
            QuestRpc::TeleportToSlot {
                quest,
                task,
                monster,
            } => {
                if let Some(quest) = self.named_quest(id, quest.as_ref()) {
                    self.teleport_to_slot(id, quest, task, monster);
                }
            }
            QuestRpc::Abandon { quest } => {
                if let Some(quest) = self.named_quest(id, quest.as_ref()) {
                    let effect = QuestEffect::Abandon { quest };
                    self.apply_effect(Effect::Quest { player: id, effect });
                }
            }
            QuestRpc::TurnIn {
                quest,
                reward,
                npc,
                is_remote,
            } => {
                if let Some(quest) = self.named_quest(id, quest.as_ref()) {
                    self.on_turn_in(id, quest, reward, npc, is_remote);
                }
            }
            QuestRpc::CanSpin { system } => self.on_can_spin(id, system),
            QuestRpc::Spin { is_party, system } => self.on_spin(id, is_party, system),
        }
    }

    /// The quest a client's `reference` names. One that names none is a client violation: the client offers
    /// only its own assets, which are the quests of the content.
    pub(super) fn named_quest(
        &mut self,
        id: PlayerId,
        reference: Option<&ObjectRef>,
    ) -> Option<QuestId> {
        let character = self.players.get(id)?.player.character;
        let catalog = &self.session.content.quests;
        let named = reference.and_then(|reference| {
            self.zone
                .as_deref()?
                .quest_assets
                .named_by(reference, catalog)
        });
        if named.is_none() {
            let violation =
                super::tick::client_violation(character, "quest request that names no quest");
            self.record_violation(&violation);
        }
        named
    }

    /// Start of the apply phase: the script time of the tick is there again, and the accepts that waited for
    /// it are asked again, the longest waiting first; then the turn-ins that wait
    /// ([`Self::turn_in_pass`]). Then the kills that waited for it, and the times of the quests: last, so
    /// that a turn-in of the last moment comes before the end of its quest. A player whose leave is among
    /// the tick's effects is left alone in all of it (`LeavesInTick`): nothing starts beside its leave.
    pub(super) fn quest_pass(&mut self) {
        self.quest_scripts.begin_tick();
        let leaves = &self.leaves_in_tick;
        let mut waiting: Vec<(Instant, PlayerId)> = self
            .players
            .iter()
            .filter(|(id, _)| !leaves.has(*id))
            .filter_map(|(id, placed)| Some((placed.waiting_accept.as_ref()?.since, id)))
            .collect();
        waiting.sort_by_key(|(since, _)| *since);
        for (since, id) in waiting {
            let Some(placed) = self.players.get_mut(id) else {
                continue;
            };
            let Some(ask) = placed.waiting_accept.take() else {
                continue;
            };
            let waited = self.tick_at.saturating_duration_since(since);
            if waited >= self.quest_settings.script_wait {
                tracing::warn!(
                    character_id = placed.player.character.0,
                    quest_id = ask.quest.0,
                    ?waited,
                    "quest accept dropped: it waited too long"
                );
                continue;
            }
            self.try_accept(id, ask);
        }
        self.turn_in_pass();
        self.killed_scripts_pass();
        self.quest_time_pass();
    }

    /// Judges `ask` and carries it out, keeps it for the next tick or drops it.
    fn try_accept(&mut self, id: PlayerId, ask: WaitingAccept) {
        let refusal = match self.judge_accept(id, &ask) {
            Ok(effect) => return self.apply_effect(Effect::Quest { player: id, effect }),
            Err(refusal) => refusal,
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        match refusal {
            NotAccepted::Wait => placed.waiting_accept = Some(ask),
            NotAccepted::Script(text) => {
                tracing::debug!(
                    character_id,
                    quest_id = ask.quest.0,
                    "refused by its script"
                );
                self.quest_say(id, &text);
            }
            NotAccepted::NoAnswer(_) | NotAccepted::Request(_) | NotAccepted::Clock => {
                tracing::error!(character_id, quest_id = ask.quest.0, %refusal, "quest not accepted");
            }
            // The client has checked the same rules, so a refusal tells it nothing (`guessed`); only a player
            // too far from the NPC hears the client's own line, as at a shop (P9-344). The official body has
            // no NPC check: until a recording of a journal accept says otherwise, ours stays.
            NotAccepted::Leaving | NotAccepted::Npc(_) | NotAccepted::Rules(_) => {
                tracing::debug!(character_id, quest_id = ask.quest.0, %refusal, "quest not accepted");
                if let NotAccepted::Npc(InteractionRefusal::OutOfRange { .. }) = refusal {
                    self.queue_item_call(id, ItemCall::NpcDistanceError);
                }
            }
        }
    }

    /// The checks of an accept (module documentation); nothing but the script host changes.
    fn judge_accept(
        &mut self,
        id: PlayerId,
        ask: &WaitingAccept,
    ) -> Result<QuestEffect, NotAccepted> {
        let content = Arc::clone(&self.session.content);
        let now = self.quest_time().ok_or(NotAccepted::Clock)?;
        let quest = content
            .quests
            .quest(ask.quest)
            .ok_or(AcceptRefusal::NotOffered)?;
        let placed = self.players.get(id).ok_or(NotAccepted::Leaving)?;
        if placed.is_leaving() {
            return Err(NotAccepted::Leaving);
        }
        if placed.player.has_pending_txn() {
            return Err(NotAccepted::Wait);
        }
        let view = self.view();
        let npc = gate(
            placed,
            &ask.npc,
            NpcFunction::Quest,
            &view,
            &content.mechanics,
        )?;
        let place = AcceptPlace {
            npc: npc.npc,
            zone: self.def.zone,
        };
        let (player, catalog) = (&placed.player, &content.quests);
        rules::can_accept(player, quest, &place, catalog, &self.quest_settings, now)?;

        let needs = self.quest_scripts.needs(quest.id);
        let context = script_context(player, quest, needs, catalog);
        let hooks = [QuestHook::CanAccept, QuestHook::Accepted];
        // Both hooks or none: a hook is never asked twice for one accept (P9-363).
        if !self.quest_scripts.has_room(quest.id, &hooks) {
            return Err(NotAccepted::Wait);
        }
        let mut actions = Vec::new();
        for hook in hooks {
            match self.quest_scripts.ask(hook, quest.id, &context) {
                Ok(ScriptAnswer::Standard(asked)) => actions.extend(asked),
                Ok(ScriptAnswer::Refuse(text)) => return Err(NotAccepted::Script(text)),
                Err(QuestScriptError::OverBudget) => return Err(NotAccepted::Wait),
                Err(error) => return Err(NotAccepted::NoAnswer(error)),
            }
        }
        check_actions(quest, &actions)?;
        Ok(QuestEffect::Accept {
            quest: quest.id,
            place,
            actions,
        })
    }

    /// Apply of [`Effect::Quest`].
    pub(super) fn apply_quest(&mut self, id: PlayerId, effect: QuestEffect) {
        match effect {
            QuestEffect::Accept {
                quest,
                place,
                actions,
            } => self.accept_quest(id, quest, &place, &actions),
            QuestEffect::Abandon { quest } => self.give_up_quest(id, quest),
        }
    }

    /// Takes the quest `quest` into the log of player `id`, if the rules still allow it, and tells the
    /// client: the quest with the progress its script gave, then what the script says.
    fn accept_quest(
        &mut self,
        id: PlayerId,
        quest: QuestId,
        place: &AcceptPlace,
        actions: &[QuestAction],
    ) {
        let content = Arc::clone(&self.session.content);
        let settings = self.quest_settings;
        let (Some(quest), Some(now)) = (content.quests.quest(quest), self.quest_time()) else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let character_id = player.character.0;
        let refused = |refusal: &dyn std::fmt::Display| {
            tracing::debug!(character_id, quest_id = quest.id.0, %refusal, "quest not accepted");
        };
        if let Err(refusal) =
            rules::can_accept(player, quest, place, &content.quests, &settings, now)
        {
            return refused(&refusal);
        }
        let expires_at = rules::expires_at(quest, now);
        let limits = TxnLimits::for_player(player, self.item_deps.gold_carry_cap);
        let terms = AcceptTerms {
            counterpart: Counterpart::Npc(place.npc),
            limits: &limits,
            now,
        };
        let row = player.quests.accepted_row(quest, now, expires_at);
        match plan_accept(player, quest, actions, row, &content.items, &terms) {
            Ok(None) => {}
            Ok(Some(txn)) => return self.start_delivery(id, quest, place.npc, txn, actions),
            Err(refusal) => {
                refused(&refusal);
                return self.tell_delivery_refused(id, refusal);
            }
        }
        if let Err(refusal) = player.quests.accept(quest, now, expires_at) {
            return refused(&AcceptRefusal::Log(refusal));
        }
        self.quest_taken(id, quest, Some(place.npc), actions);
    }

    /// Starts the Exchange `txn` that accepts `quest`, given by `npc`, and moves its items.
    fn start_delivery(
        &mut self,
        id: PlayerId,
        quest: &Quest,
        npc: ro_util::NpcId,
        txn: ItemTxn,
        actions: &[QuestAction],
    ) {
        let txn_id = self.upcoming_txn_id();
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        // Held before it is queued: nothing can fail once the queue took it.
        if let Err(refusal) = placed.player.quests.hold_accept(quest, txn_id) {
            let character_id = placed.player.character.0;
            tracing::debug!(
                character_id,
                quest_id = quest.id.0,
                ?refusal,
                "quest not accepted"
            );
            return;
        }
        let notice = QuestNotice {
            quest: quest.id,
            is_turn_in: false,
            taken: items_taken(actions).collect(),
            gold: Gold(0),
            cap,
            actions: actions.to_vec(),
            is_experience_off: false,
            npc: Some(npc),
        };
        self.start_noticed_txn(id, txn, TxnNotice::Quest(Box::new(notice)));
    }

    /// Tells the player `id` why the items of an accept cannot move: the free slots of a delivery and a bag
    /// without room or strength with the record the official body uses, a missing item with a line.
    fn tell_delivery_refused(&mut self, id: PlayerId, refusal: DeliveryRefusal) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if let Some(text) = refusal.slots_text() {
            let record = placed.player.quest_bag_full(&text);
            return self.quest_call(id, QuestCall::BagFull(record));
        }
        if let DeliveryRefusal::Item(error) = refusal {
            if let Some(record) = crate::item::wire::inventory_full(error) {
                return self.queue_item_call(id, ItemCall::InventoryFull(record));
            }
            tracing::error!(
                character_id = placed.player.character.0,
                %error,
                "the items of a quest cannot be given"
            );
        }
        self.quest_say(id, NOT_ACCEPTED_TEXT);
    }

    /// The accepted `quest`, given by `npc`, is in the log of player `id`: carries out what its script asked for
    /// besides items, tells the client and writes the accept into the quest history (K388).
    pub(super) fn quest_taken(
        &mut self,
        id: PlayerId,
        quest: &Quest,
        npc: Option<ro_util::NpcId>,
        actions: &[QuestAction],
    ) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        let character_id = player.character.0;
        for action in actions {
            if let QuestAction::AddProgress { task, amount } = action
                && let Some(kills) = kills_of(quest, *task)
            {
                player.quests.raise(quest.id, *task, *amount, kills);
            }
        }
        tracing::info!(character_id, quest_id = quest.id.0, key = %quest.key, "quest accepted");
        self.note_quest_history(id, quest.id, QuestLogEvent::Accepted, npc);
        self.learn_quests(id);
        let record = self.zone.as_deref().and_then(|zone| {
            let player = &self.players.get(id)?.player;
            player.quest_accepted(quest.id, &zone.quest_assets)
        });
        if let Some(record) = record {
            self.quest_call(id, QuestCall::Accepted(Box::new(record)));
        }
        for action in actions {
            if let QuestAction::Say(text) = action {
                self.quest_say(id, text);
            }
        }
    }

    /// The player `id` gives the quest `quest` up: the client hears the place it had, then both lists, as
    /// the official body does it.
    pub(super) fn give_up_quest(&mut self, id: PlayerId, quest: QuestId) {
        let given_up = self.abandon_quest(id, quest);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        match given_up {
            Ok(index) => {
                tracing::info!(character_id, quest_id = quest.0, "quest given up");
                let record = placed.player.quest_given_up(index);
                self.quest_call(id, QuestCall::GivenUp(record));
                self.note_quest_history(id, quest, QuestLogEvent::Abandoned, None);
                self.tell_quests(id);
            }
            Err(refusal) => {
                tracing::debug!(
                    character_id,
                    quest_id = quest.0,
                    ?refusal,
                    "quest not given up"
                );
            }
        }
    }

    /// Sends the player `id` both lists, after a change the smaller records do not carry.
    pub(super) fn tell_quests(&mut self, id: PlayerId) {
        self.learn_quests(id);
        let (Some(zone), Some(placed)) = (self.zone.as_deref(), self.players.get(id)) else {
            return;
        };
        let lists = placed.player.quest_lists(&zone.quest_assets);
        self.quest_call(id, QuestCall::Lists(Box::new(lists)));
    }

    /// Gives every quest in the log of player `id` its network id. Before each record that names one: at the
    /// attach of a connection and after an accept.
    pub(super) fn learn_quests(&mut self, id: PlayerId) {
        let (Some(zone), Some(placed)) = (self.zone.as_deref_mut(), self.players.get(id)) else {
            return;
        };
        let catalog = &self.session.content.quests;
        let log = &placed.player.quests;
        let accepted = log.accepted().iter().map(|quest| quest.quest);
        let finished = log.completed().map(|quest| quest.quest);
        // A finished quest this build does not have is not sent.
        for quest in accepted.chain(finished).filter_map(|id| catalog.quest(id)) {
            if !zone.learn_quest(quest) {
                tracing::error!(quest_id = quest.id.0, path = %quest.asset_path, "no network id");
            }
        }
    }

    /// Queues a quest record for the player `id`.
    pub(super) fn quest_call(&mut self, id: PlayerId, call: QuestCall) {
        self.queue_item_call(id, ItemCall::Quest(Box::new(call)));
    }

    /// Shows the player `id` a line about a quest.
    pub(super) fn quest_say(&mut self, id: PlayerId, text: &str) {
        if let Some(placed) = self.players.get(id) {
            let line = placed.player.quest_script_line(text);
            self.quest_call(id, QuestCall::Say(line));
        }
    }

    /// The date of the server's clock.
    pub(super) fn quest_time(&self) -> Option<Timestamp> {
        Timestamp::from_millisecond(self.clock.unix_millis()).ok()
    }
}

//! The quest wheel in the instance (Phase 5 Task 14, [`crate::quest::wheel`]; apply phase): the question
//! whether it opens, the spin, and the spin's answer.
//!
//! **A spin** is judged, rolled, held in the log as an accept that waits, and written by one job with its
//! wait ([`QuestChange::Spin`]). The client hears of the quest only after the commit. A refused job frees the
//! place and starts no wait: the spin is still there. The job may run twice, so a lost commit answer is no
//! special case; when the writer itself is gone the player leaves, no save carries the quest, and the next
//! entry reads what was written. A player who leaves meanwhile is not kept: its final save is queued behind
//! the job, and the next entry waits for that save.
//!
//! The client adds the quest to its list when it hears the answer, so nothing else tells it.

use std::sync::Arc;

use rand::RngExt;
use ro_content::Content;
use ro_db::{QuestChange, WheelSpin};
use ro_protocol::enums::EQuestSystemType;
use ro_util::{QuestId, ZoneId};

use super::Instance;
use crate::quest::rules::expires_at;
use crate::quest::wheel::{SpinRefusal, WheelSettings, candidates, may_spin};
use crate::quest::wire::QuestCall;
use crate::unit::PlayerId;

/// The wheel of an instance: the quests that can be done in the zones of this server. Its rules are part of
/// the quest settings ([`crate::quest::rules::QuestSettings::wheel`]).
#[derive(Debug, Default)]
pub(super) struct Wheel {
    solo: Vec<QuestId>,
    party: Vec<QuestId>,
}

impl Wheel {
    /// The wheel on `content` of a server that serves the zones `serves` names. Not for the tick
    /// ([`Content::wheel_quests`]).
    pub(super) fn new(content: &Content, serves: impl Fn(ZoneId) -> bool) -> Self {
        let quests = |is_party: bool| {
            let all = content.quests.wheel(is_party);
            if all.is_empty() {
                return Vec::new();
            }
            let possible = content.wheel_quests(is_party, &serves);
            if possible.len() < all.len() {
                tracing::info!(
                    is_party,
                    on_the_wheel = possible.len(),
                    left_out = all.len().saturating_sub(possible.len()),
                    "wheel quests whose monsters stand in no served zone are not given"
                );
            }
            possible
        };
        Self {
            solo: quests(false),
            party: quests(true),
        }
    }

    fn quests(&self, is_party: bool) -> &[QuestId] {
        if is_party { &self.party } else { &self.solo }
    }
}

impl Instance {
    /// Changes the rules of the wheel only; test support. The server sets them with the other quest
    /// settings ([`Self::set_quest_settings`], `[quest_wheel]`).
    #[doc(hidden)]
    pub fn set_wheel_settings(&mut self, settings: WheelSettings) {
        self.quest_settings.wheel = settings;
    }

    /// What the wheel can give the player `id` now.
    fn wheel_candidates(
        &self,
        id: PlayerId,
        system: EQuestSystemType,
        is_party: bool,
    ) -> Result<Vec<QuestId>, SpinRefusal> {
        if system != EQuestSystemType::DynamicWheelQuest {
            return Err(SpinRefusal::OtherSystem);
        }
        let placed = self
            .players
            .get(id)
            .filter(|placed| !placed.is_leaving() && !placed.transfer_pending())
            .ok_or(SpinRefusal::Empty)?;
        let now = self.quest_time().ok_or(SpinRefusal::Wait)?;
        let catalog = &self.session.content.quests;
        let (wheel, quests) = (&self.quest_settings.wheel, &self.quest_settings);
        may_spin(&placed.player, catalog, wheel, quests, now)?;
        let found = candidates(&placed.player, self.wheel.quests(is_party), catalog);
        if found.is_empty() {
            return Err(SpinRefusal::Empty);
        }
        Ok(found)
    }

    /// `Server_CanSpinRandomDynamicQuest`: yes when a spin of either kind would give a quest.
    pub(super) fn on_can_spin(&mut self, id: PlayerId, system: EQuestSystemType) {
        let judged = self
            .wheel_candidates(id, system, false)
            .or_else(|_| self.wheel_candidates(id, system, true));
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if let Err(refusal) = &judged {
            tracing::debug!(
                character_id = placed.player.character.0,
                %refusal,
                "the quest wheel does not open"
            );
        }
        let status = placed.player.wheel_status(system, judged.is_ok());
        self.quest_call(id, QuestCall::MaySpin(status));
    }

    /// `Server_GetRandomDynamicQuest`: a spin (module documentation). A refused one is told as the question
    /// is: the wheel does not turn.
    pub(super) fn on_spin(&mut self, id: PlayerId, is_party: bool, system: EQuestSystemType) {
        // Nothing is formatted here: the tick logs structured fields only (R-RUST-7, R-LOG-7).
        let refusal = match self.wheel_candidates(id, system, is_party) {
            Ok(found) => {
                let rolled = self.rng.random_range(0..found.len());
                let is_queued = found
                    .get(rolled)
                    .is_some_and(|quest| self.queue_spin(id, *quest, is_party));
                if is_queued {
                    return;
                }
                None
            }
            Err(refusal) => Some(refusal),
        };
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        match refusal {
            Some(refusal) => {
                tracing::debug!(character_id, %refusal, "the quest wheel does not turn");
            }
            None => tracing::debug!(character_id, "the spin of the quest wheel was not queued"),
        }
        let status = placed.player.wheel_status(system, false);
        self.quest_call(id, QuestCall::MaySpin(status));
    }

    /// Holds `quest` for the player `id` and queues its job; whether the queue took it.
    fn queue_spin(&mut self, id: PlayerId, quest: QuestId, is_party: bool) -> bool {
        let content = Arc::clone(&self.session.content);
        let (Some(quest), Some(now)) = (content.quests.quest(quest), self.quest_time()) else {
            return false;
        };
        let txn = self.upcoming_txn_id();
        self.next_txn_id = txn.0;
        let settings = self.quest_settings.wheel;
        let Some(placed) = self.players.get_mut(id) else {
            return false;
        };
        let log = &mut placed.player.quests;
        let row = log.accepted_row(quest, now, expires_at(quest, now));
        let spin = WheelSpin {
            // As if the quest failed: only its turn-in or an abandon shortens the wait.
            next_spin: settings.after_failure(row.expires_at.unwrap_or(now), None),
            known_next: log.next_spin(),
            row,
        };
        if log.hold_accept(quest, txn).is_err() {
            return false;
        }
        if !self.queue_quest_job(id, QuestChange::Spin(spin), is_party) {
            if let Some(placed) = self.players.get_mut(id) {
                placed.player.quests.release_accept(txn);
            }
            return false;
        }
        true
    }

    /// The job of `spin` committed: the quest is accepted, the wait runs, and the client is told.
    pub(super) fn spin_committed(&mut self, id: PlayerId, spin: &WheelSpin, is_party: bool) {
        let content = Arc::clone(&self.session.content);
        let Some(quest) = content.quests.quest(spin.row.quest) else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character_id = placed.player.character.0;
        let log = &mut placed.player.quests;
        log.set_next_spin(Some(spin.next_spin));
        let row = &spin.row;
        let taken = log
            .waiting_txn(quest.id)
            .map(|txn| log.accept_committed(txn, quest, row.accepted_at, row.expires_at));
        if !matches!(taken, Some(Ok(_))) {
            tracing::error!(
                character_id,
                quest_id = quest.id.0,
                "a committed spin is not in the log until the next entry"
            );
            return;
        }
        tracing::info!(character_id, quest_id = quest.id.0, key = %quest.key, "quest from the wheel");
        self.learn_quests(id);
        let record = self.zone.as_deref().and_then(|zone| {
            let player = &self.players.get(id)?.player;
            player.wheel_quest(quest.id, is_party, &zone.quest_assets)
        });
        if let Some(record) = record {
            self.quest_call(id, QuestCall::Spun(record));
        }
    }

    /// The job of `spin` was refused, and nothing was written: the place is free, the spin still there.
    pub(super) fn spin_refused(&mut self, id: PlayerId, spin: &WheelSpin) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let log = &mut placed.player.quests;
        if let Some(txn) = log.waiting_txn(spin.row.quest) {
            log.release_accept(txn);
        }
        tracing::warn!(
            character_id = placed.player.character.0,
            quest_id = spin.row.quest.0,
            "a spin of the quest wheel was not written"
        );
        let status = placed
            .player
            .wheel_status(EQuestSystemType::DynamicWheelQuest, false);
        self.quest_call(id, QuestCall::MaySpin(status));
    }
}

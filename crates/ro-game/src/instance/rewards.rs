//! The rewards that wait for a player (Phase 7 Task 7, [`crate::reward`]): read off the tick when the player
//! enters and when somebody says that new ones wait ([`InstanceInput::RewardParked`](super::InstanceInput)),
//! then given bit by bit, at the end of the apply phase.
//!
//! - **Points** are given in memory, one line after the other, and a save is queued at once: it writes the
//!   new values and marks the lines ([`crate::reward::ledger`]).
//! - **Items, gold and action points** go through one item transaction at a time. When it is refused the
//!   lines are read again, because only the database knows what became of them.
//! - **No room:** the lines wait and the player is told, once until something was delivered. The next try is
//!   [`RETRY`] later, so a freed slot is noticed within that time.
//!
//! A player in a room gets nothing there: what the room paid is given at home. A dead player, one that is
//! busy, one that leaves or changes the zone waits too.
//!
//! **Why a line is never given twice.** The instance remembers every line it has read in this stay
//! ([`WaitingRewards::known`]) and ignores it in a later answer, which may be older than the delivery. The
//! first question of a stay is asked after the player was loaded, so after every save and delivery of its
//! last stay. And a line that is delivered by a transaction must still be waiting in the database then.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_db::{PendingReward, RewardContent, RewardWrite};
use ro_protocol::enums::EExpChangeProcessTye;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{CharacterId, Exp, Gold};
use tokio::sync::oneshot;

use super::item_expiry::can_be_told;
use super::{Instance, InstancePlayer};
use crate::death::DeathCall;
use crate::item::{ItemCall, TxnNotice};
use crate::reward::delivery::plan_delivery;
use crate::reward::desk::{MAX_ROWS, RewardQuery};
use crate::reward::ledger::Delivered;
use crate::shop::wire::GoldChangeKind;
use crate::unit::PlayerId;

/// The wait before what did not fit is tried again, and before a question that got no answer is asked again
/// (`guessed`).
const RETRY: Duration = Duration::from_secs(60);
/// The wait while the player is busy: a transaction or a trade ends soon.
const BUSY: Duration = Duration::from_secs(1);

/// The chat line of rewards that do not fit (our own text, `guessed`: no record of the client names a waiting
/// reward, and it has no mailbox).
const WAITING_TEXT: &str =
    "Rewards are waiting for you. Free some space or weight in your inventory to receive them.";
/// The chat line of delivered rewards (our own text, `guessed`).
const DELIVERED_TEXT: &str = "You have received your reward.";

/// What the instance knows of a player's waiting rewards.
#[derive(Debug)]
pub(super) struct WaitingRewards {
    /// The database is to be asked.
    ask: bool,
    /// Not before this.
    ask_at: Option<Instant>,
    /// The next question asks for the lines behind this one; 0 = from the first.
    after: i64,
    /// The question under way.
    answer: Option<oneshot::Receiver<Vec<PendingReward>>>,
    /// Every line read in this stay (module documentation).
    known: BTreeSet<i64>,
    /// The lines that are not given yet.
    waiting: Vec<PendingReward>,
    /// The lines of the transaction under way.
    delivering: Option<Vec<i64>>,
    /// The next try, not before this.
    try_at: Option<Instant>,
    /// The player was told that something waits.
    told: bool,
}

impl Default for WaitingRewards {
    /// A player that enters asks.
    fn default() -> Self {
        Self {
            ask: true,
            ask_at: None,
            after: 0,
            answer: None,
            known: BTreeSet::new(),
            waiting: Vec::new(),
            delivering: None,
            try_at: None,
            told: false,
        }
    }
}

fn is_due(at: Option<Instant>, now: Instant) -> bool {
    at.is_none_or(|at| now >= at)
}

fn later(now: Instant, wait: Duration) -> Option<Instant> {
    Some(crate::deadline::lock_until(now, wait))
}

impl WaitingRewards {
    fn has_work(&self, now: Instant) -> bool {
        self.answer.is_some()
            || self.delivering.is_some()
            || (self.ask && is_due(self.ask_at, now))
            || (!self.waiting.is_empty() && is_due(self.try_at, now))
    }

    /// Asks again as soon as the question under way, which may be too old, is answered.
    fn ask_now(&mut self) {
        self.ask = true;
        self.ask_at = None;
    }

    fn ask_later(&mut self, now: Instant) {
        self.ask = true;
        self.ask_at = later(now, RETRY);
    }

    /// Takes the answer of the desk, if it is there.
    fn take_answer(&mut self, now: Instant) {
        let Some(answer) = self.answer.as_mut() else {
            return;
        };
        let rows = match answer.try_recv() {
            Ok(rows) => rows,
            Err(oneshot::error::TryRecvError::Empty) => return,
            Err(oneshot::error::TryRecvError::Closed) => {
                self.answer = None;
                self.ask_later(now);
                return;
            }
        };
        self.answer = None;
        // More may wait behind a full answer, also when nothing of it can be given. News that came meanwhile ask
        // from the first line again, and come to these too.
        if !self.ask
            && rows.len() >= usize::from(MAX_ROWS)
            && let Some(last) = rows.last()
        {
            self.after = last.id;
            self.ask = true;
            self.ask_at = None;
        }
        for row in rows {
            if self.known.insert(row.id) {
                self.waiting.push(row);
                self.try_at = None;
            }
        }
    }

    /// Takes the next line that a save delivers; experience only when the player `gains_experience`.
    fn next_points(&mut self, gains_experience: bool) -> Option<PendingReward> {
        let index = self.waiting.iter().position(|line| match line.content {
            RewardContent::Experience(_) => gains_experience,
            RewardContent::Loyalty(_) => true,
            _ => false,
        })?;
        Some(self.waiting.remove(index))
    }

    /// Whether an item, gold or action points wait.
    fn holds_goods(&self) -> bool {
        self.waiting
            .iter()
            .any(|line| !line.content.is_settled_by_a_save())
    }
}

/// Whether the transaction that delivers `rows` still waits for its commit.
fn is_under_way(placed: &InstancePlayer, rows: &[i64]) -> bool {
    placed.player.pending_txns().iter().any(|pending| {
        matches!(pending.txn.reward(), Some(RewardWrite::Deliver { rows: held, .. }) if held == rows)
    })
}

impl Instance {
    /// Input phase: rewards of `character` wait in the database.
    pub(super) fn reward_parked(&mut self, character: CharacterId) {
        // A player that is not in yet asks when it enters.
        if let Some(id) = self.player_id(character)
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.rewards.ask_now();
        }
    }

    /// The end of the apply phase: every player whose rewards have something to do.
    pub(super) fn serve_rewards(&mut self, now: Instant) {
        if self.item_deps.rewards.is_none() {
            return;
        }
        let ids: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|(_, placed)| {
                placed.rewards.has_work(now) || placed.player.rewards.has_claimed()
            })
            .map(|(id, _)| id)
            .collect();
        for id in ids {
            self.settle_delivery(id, now);
            self.read_rewards(id, now);
            self.give_rewards(id, now);
        }
    }

    /// What became of the delivery under way.
    fn settle_delivery(&mut self, id: PlayerId, now: Instant) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let Some(rows) = placed.rewards.delivering.take() else {
            return;
        };
        if is_under_way(placed, &rows) {
            placed.rewards.delivering = Some(rows);
            return;
        }
        match placed.player.rewards.take_delivered(&rows) {
            Some(done) => {
                placed.rewards.told = false;
                placed.rewards.try_at = None;
                self.tell_delivered(id, &done);
            }
            None => {
                // Refused: perhaps they were delivered before. The database is asked again.
                for row in &rows {
                    placed.rewards.known.remove(row);
                }
                placed.rewards.ask_later(now);
            }
        }
    }

    /// The slots were announced with the commit; the gold and the action points follow here.
    fn tell_delivered(&mut self, id: PlayerId, done: &Delivered) {
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let mut calls = Vec::new();
        if done.gold > 0 {
            match player.gold_change(GoldChangeKind::Loot, Gold(done.gold), cap) {
                Ok(change) => calls.push(ItemCall::ChangeGold(change)),
                Err(error) => tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "the gold of a reward cannot be shown"
                ),
            }
        }
        if done.action_points > 0 {
            calls.push(ItemCall::ActionPoints(
                pawn::SendClientActionPointsChangeParams {
                    newi_action_points: Some(player.action_points),
                },
            ));
        }
        for call in calls {
            self.queue_item_call(id, call);
        }
        self.service_line(id, DELIVERED_TEXT, true);
    }

    /// Takes the answer of the desk and asks the next question.
    fn read_rewards(&mut self, id: PlayerId, now: Instant) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if placed.player.rewards.take_claimed() {
            placed.rewards.ask_now();
        }
        placed.rewards.take_answer(now);
        let rewards = &mut placed.rewards;
        if !rewards.ask || rewards.answer.is_some() || !is_due(rewards.ask_at, now) {
            return;
        }
        let Some(desk) = self.item_deps.rewards.as_ref() else {
            return;
        };
        let (reply, answer) = oneshot::channel();
        let query = RewardQuery {
            character: placed.player.character,
            after: rewards.after,
            reply,
        };
        match desk.try_send(query) {
            Ok(()) => {
                rewards.ask = false;
                rewards.after = 0;
                rewards.answer = Some(answer);
            }
            Err(error) => {
                tracing::warn!(
                    character_id = placed.player.character.0,
                    %error,
                    "waiting rewards not asked for; asked again later"
                );
                rewards.ask_later(now);
            }
        }
    }

    /// Gives what can be given now.
    fn give_rewards(&mut self, id: PlayerId, now: Instant) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let rewards = &mut placed.rewards;
        if rewards.waiting.is_empty()
            || rewards.delivering.is_some()
            || !is_due(rewards.try_at, now)
        {
            return;
        }
        if placed.player.is_busy() || placed.player.is_dead() {
            rewards.try_at = later(now, BUSY);
            return;
        }
        if placed.player.room.is_some() || placed.transfer.is_some() || !can_be_told(placed) {
            placed.rewards.try_at = later(now, BUSY);
            return;
        }
        self.give_points(id);
        self.give_goods(id, now);
    }

    /// Experience and battle points, line by line: a level-up in between queues a save, and that save must
    /// name exactly the lines whose points it holds.
    fn give_points(&mut self, id: PlayerId) {
        let mut given = false;
        loop {
            let Some(placed) = self.players.get_mut(id) else {
                return;
            };
            let Some(line) = placed.rewards.next_points(!placed.xp_gain_disabled) else {
                break;
            };
            given = true;
            placed
                .player
                .rewards
                .given_in_memory(line.id, &line.content);
            tracing::info!(
                character_id = placed.player.character.0,
                pending_reward_id = line.id,
                content = ?line.content,
                "waiting reward given"
            );
            match line.content {
                RewardContent::Experience(amount) => {
                    self.gain_exp(id, Exp(amount), EExpChangeProcessTye::EventReward);
                }
                RewardContent::Loyalty(amount) => {
                    // The season's points too: they count for the season in which they are given.
                    placed.player.change_loyalty(amount, true);
                    let call = DeathCall::LoyaltyChange(placed.player.loyalty_change());
                    self.queue_death_call(id, call);
                }
                RewardContent::Item(_)
                | RewardContent::Gold(_)
                | RewardContent::ActionPoints(_) => {}
            }
        }
        if given {
            self.save_progression(id);
        }
    }

    /// Items, gold and action points: one transaction with what fits.
    fn give_goods(&mut self, id: PlayerId, now: Instant) {
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Ok(wall) = Timestamp::from_millisecond(self.clock.unix_millis()) else {
            return;
        };
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if !placed.rewards.holds_goods() {
            // Only experience that the client turned off is left.
            placed.rewards.try_at = later(now, RETRY);
            return;
        }
        let delivery = plan_delivery(
            &placed.player,
            &placed.rewards.waiting,
            &content.items,
            cap,
            wall,
        );
        // Known and not waiting: not tried again in this stay.
        placed
            .rewards
            .waiting
            .retain(|line| !delivery.broken.contains(&line.id));
        let Some((txn, rows)) = delivery.start else {
            placed.rewards.try_at = later(now, RETRY);
            if placed.rewards.holds_goods() && !placed.rewards.told {
                placed.rewards.told = true;
                self.service_line(id, WAITING_TEXT, false);
            }
            return;
        };
        if !self.start_noticed_txn(id, txn, TxnNotice::Changed) {
            // The database is away, or no serial can be drawn; the refusal is logged there.
            if let Some(placed) = self.players.get_mut(id) {
                placed.rewards.try_at = later(now, RETRY);
            }
            return;
        }
        if let Some(placed) = self.players.get_mut(id) {
            placed
                .rewards
                .waiting
                .retain(|line| !rows.contains(&line.id));
            placed.rewards.delivering = Some(rows);
        }
    }
}

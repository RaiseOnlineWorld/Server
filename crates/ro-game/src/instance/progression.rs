//! Experience and levels in the instance (plan Phase 3 Task 27, [`crate::progression`]): the apply
//! of [`Effect::GainExp`] and [`Effect::LoseExp`], the experience part of a monster's kill credit,
//! the level-up sequence and the UDP records of the progression system.
//!
//! Everything here runs in the apply phase (R-ARCH-2): the kill credit reads the dead monster's
//! damage ledger and proposes one [`Effect::GainExp`] per eligible damager; the gain moves the
//! counter, the level and the free points, writes the records, recomputes the stats on a level-up
//! (the HP and MP filled to the old maxima, then Task 22's recalc) and queues the player's snapshot.

use std::sync::Arc;

use ro_content::CountKey;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_util::{CharacterId, Exp, NpcId};

use super::Instance;
use crate::combat::validate::distance_m;
use crate::effect::Effect;
use crate::npc::NpcKey;
use crate::party::PartyId;
use crate::player::StatsChange;
use crate::progression::{PawnTarget, ProgressionCall, exp, level};
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// The experience part of the kill credit of the dead monster `key` of `template` (Task 26's
    /// funnel, D-4 point 1): one [`Effect::GainExp`] per damager the kept gates of
    /// `RecvUserExpServer` let through, each with its share ([`exp::for_kill`]) less the cut of a
    /// monster far below it ([`exp::by_level`]) and its own bonuses ([`crate::gain`]). The damagers of one
    /// party make one share, which its members here split ([`Instance::party_experience`], Phase 6 Task 6,
    /// `guessed`).
    pub(super) fn kill_credit_experience(&mut self, key: NpcKey, template: NpcId) {
        let content = Arc::clone(&self.session.content);
        let Some(stat) = content.npc_stats.get(template) else {
            return;
        };
        let Some(npc) = self.npcs.get(key) else {
            return;
        };
        let at = npc.unit.position;
        let total = saturated_i32(npc.ledger.total());
        let (dungeon_percent, _) = self.dungeon_percents();
        let mut gains = Vec::new();
        let mut hunters = Vec::new();
        // The damage of each party here, added up, and the member it was first seen with (Phase 6 Task 6).
        let mut parties: Vec<(PartyId, CharacterId, i64)> = Vec::new();
        for entry in npc.ledger.entries() {
            let UnitRef::Player(id) = entry.by else {
                continue;
            };
            let Some(placed) = self.players.get(id) else {
                continue;
            };
            let character = placed.player.character;
            let damage = saturated_i32(entry.sum);
            let distance = distance_m(placed.player.unit.position, at);
            let eligible = exp::eligible(&placed.player, stat, damage, total, distance);
            if let Some(party) = self.party_of(character) {
                // A party member's own damage counts for a hunting race as a solo player's does (guessed).
                if eligible {
                    hunters.push(id);
                }
                match parties.iter_mut().find(|(seen, _, _)| *seen == party.id) {
                    Some((_, _, sum)) => *sum = sum.saturating_add(entry.sum),
                    None => parties.push((party.id, character, entry.sum)),
                }
                continue;
            }
            if !eligible {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    npc_id = template.0,
                    damage,
                    total,
                    distance_m = distance,
                    "no experience from the kill"
                );
                continue;
            }
            hunters.push(id);
            let share = exp::for_kill(stat, damage, total);
            // By the level before the level-up this kill may bring (observed).
            let share = exp::by_level(share, placed.player.level, stat);
            // The difficulty of a dungeon changes what the kill is worth before the player's own bonuses
            // (Phase 7 Task 11a; the order is guessed); every bonus of the killer raises its own share then
            // ([`crate::gain`]).
            let worth = super::dungeon::at_percent(share.0, dungeon_percent);
            let amount = placed.player.monster_experience(Exp(worth), &content);
            if amount.0 > 0 {
                gains.push((id, amount));
            }
        }
        for (party, character, damage) in parties {
            let shares =
                self.party_experience(stat, &content, character, saturated_i32(damage), total, at);
            tracing::debug!(
                party_id = party.0,
                npc_id = template.0,
                damage,
                total,
                sharers = shares.len(),
                "the party's experience of the kill"
            );
            gains.extend(shares);
        }
        self.hunt_credit(key, stat, &hunters);
        self.race_kill(template, &hunters);
        for (player, amount) in gains {
            self.apply_effect(Effect::GainExp {
                player,
                amount,
                reason: EExpChangeProcessTye::Monster,
            });
        }
    }

    /// [`Self::gain_exp`] of a monster's experience for the player `id` between ticks. Test support only.
    #[cfg(feature = "test-hooks")]
    #[doc(hidden)]
    pub fn experience_gain(&mut self, id: PlayerId, amount: Exp) {
        self.gain_exp(id, amount, EExpChangeProcessTye::Monster);
    }

    /// Apply of [`Effect::GainExp`]: `amount` (above 0) through the level-up loop
    /// ([`level::apply`]: one level at most), then `UpdateExpClinet` and `ChangeExpClinet` with what was
    /// credited; a level-up fills HP and MP ([`Instance::fill_vitals`]) and sends its own sequence
    /// instead ([`Instance::level_up`]). Nothing for a player whose client turned
    /// the gain off (`Server_SetDisableXPGain`, registered: every gain), for a gain at the full cap,
    /// or for a player that left.
    pub(super) fn gain_exp(&mut self, id: PlayerId, amount: Exp, reason: EExpChangeProcessTye) {
        if amount.0 <= 0 {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.xp_gain_disabled {
            tracing::debug!(
                character_id = placed.player.character.0,
                amount = amount.0,
                ?reason,
                "experience gain turned off by the client"
            );
            return;
        }
        // Phase 8 Task 19: a punishment of experience (kind 18, or 24) stops every gain of this kind; what a
        // finished quest owes is the player's already ([`Self::credit_exp`], guessed). A gain is no request of
        // the player, so no line is told for it.
        if self.forbids_action(id, crate::punished_action::PunishedAction::EarnExperience) {
            tracing::debug!(
                amount = amount.0,
                ?reason,
                "experience gain stopped by a punishment"
            );
            return;
        }
        self.credit_exp(id, amount, reason);
    }

    /// [`Self::gain_exp`] whatever the client turned off: for experience that is the player's already, such
    /// as the owed one of a finished quest (Phase 5 Task 11).
    pub(super) fn credit_exp(&mut self, id: PlayerId, amount: Exp, reason: EExpChangeProcessTye) {
        let content = Arc::clone(&self.session.content);
        let cap = content.mechanics.count(CountKey::LevelCap);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let character = placed.player.character;
        let before = placed.player.level;
        let outcome = level::apply(&placed.player, amount, &content.levels, cap);
        // Nothing to apply only when nothing was credited and no level changed (re-review n-2: a
        // held counter alone can still fill a level).
        if outcome.credited.0 <= 0 && outcome.level == before {
            tracing::debug!(
                character_id = character.0,
                amount = amount.0,
                "experience at the level cap's maximum: nothing credited"
            );
            return;
        }
        let player = &mut placed.player;
        player.level = outcome.level;
        player.exp = outcome.exp;
        player.stat_points = outcome.stat_points;
        if let Some(free) = player
            .skill_points
            .get_mut(crate::progression::points::FREE_SKILL_POINTS)
        {
            *free = outcome.skill_points;
        }
        tracing::debug!(
            character_id = character.0,
            credited = outcome.credited.0,
            exp = outcome.exp.0,
            level = outcome.level,
            ?reason,
            "experience gained"
        );
        if outcome.levels_gained(before) > 0 {
            self.fill_vitals(id);
            self.level_up(id, Some(outcome.credited));
            return;
        }
        let update = player.update_exp();
        self.queue_progression_call(id, ProgressionCall::UpdateExp(update));
        let change = crate::player::Player::change_exp(outcome.credited.0);
        self.queue_progression_call(id, ProgressionCall::ChangeExp(change));
    }

    /// Gives back `amount` of what a death took: the counter rises, never a level, and nothing is filled,
    /// also when the counter lies above the level's maximum (one gain raises one level, so a rest may wait
    /// there). `UpdateExpClinet` and `ChangeExpClinet` as for a gain without a level-up. Nothing while the
    /// client turned the gain off (registered: every gain).
    pub(super) fn refund_exp(&mut self, id: PlayerId, amount: Exp) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        if amount.0 <= 0 || placed.xp_gain_disabled {
            return;
        }
        let player = &mut placed.player;
        player.exp = Exp(player.exp.0.saturating_add(amount.0));
        tracing::debug!(
            character_id = player.character.0,
            amount = amount.0,
            exp = player.exp.0,
            "experience of a death given back"
        );
        let update = player.update_exp();
        self.queue_progression_call(id, ProgressionCall::UpdateExp(update));
        let change = crate::player::Player::change_exp(amount.0);
        self.queue_progression_call(id, ProgressionCall::ChangeExp(change));
    }

    /// The refill of a level-up, before the maxima move: the HP to the old maximum (observed, 9 of 9
    /// level-ups of the official recording 2026-12-22: 104 of 161, then 161 of 161, then 161 of 171) and
    /// the MP the same way (guessed: it was full before each), with both records, also when nothing was
    /// missing. Nothing for a dead player.
    fn fill_vitals(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        if player.is_dead() || player.unit.health <= 0 {
            return;
        }
        player.unit.health = player.unit.max_health;
        player.unit.mana = player.unit.max_mana;
        let character = player.character;
        let records = [
            player.health_update().map(TcpMessage::PartyMemberHpUpdate),
            player.mana_update().map(TcpMessage::PartyMemberMpUpdate),
        ];
        for record in records {
            match record {
                Ok(msg) => self.queue_tcp(id, msg),
                Err(error) => tracing::error!(
                    character_id = character.0,
                    %error,
                    "refill record of a level-up not written"
                ),
            }
        }
    }

    /// Apply of [`Effect::LoseExp`] (K142): the counter falls by `amount`, never below 0 and never
    /// a level ([`level::lose`]); `UpdateExpClinet` with the new total, then `ChangeExpClinet` with
    /// the negative change (official session 2026-12-12, frame 185019).
    pub(super) fn lose_exp(&mut self, id: PlayerId, amount: Exp, reason: EExpChangeProcessTye) {
        if amount.0 <= 0 {
            return;
        }
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let before = placed.player.exp;
        let after = level::lose(before, amount);
        let lost = before.0.saturating_sub(after.0);
        if lost == 0 {
            return;
        }
        placed.player.exp = after;
        tracing::debug!(
            character_id = placed.player.character.0,
            lost,
            exp = after.0,
            ?reason,
            "experience lost"
        );
        let update = placed.player.update_exp();
        self.queue_progression_call(id, ProgressionCall::UpdateExp(update));
        let change = crate::player::Player::change_exp(lost.saturating_neg());
        self.queue_progression_call(id, ProgressionCall::ChangeExp(change));
    }

    /// The level-up sequence of player `id` (R3-09), after a gain of `credited` (`None`: a GM's level, an
    /// awakening): Task 22's recalc (maximum HP and MP, the derived values), then in the order of the
    /// official recording 2026-12-22 `ChangePlayerLvlMultiCast`, `ChangePlayerLvlClinet` with the
    /// absolute totals, `ChangeExpClinet` with the gain and `ChangePlayerLevelMulticast`, the two
    /// multicasts on the pawn for the player and every observer, the stat pushes, then the player's
    /// snapshot is queued.
    pub(super) fn level_up(&mut self, id: PlayerId, credited: Option<Exp>) {
        let content = Arc::clone(&self.session.content);
        let cap = content.mechanics.count(CountKey::LevelCap);
        let stats = self.refresh_player_stats(id);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        // No row for the level: 0, as the client keeps it (`InitMaxExpValue`).
        let maximum = content
            .levels
            .maximum_experience(player.level, player.awake_level, cap)
            .unwrap_or(Exp(0));
        let records = player
            .level_change(maximum)
            .and_then(|change| player.level_multicast().map(|cast| (change, cast)));
        let (change, cast) = match records {
            Ok(records) => records,
            Err(error) => {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "level-up records not written"
                );
                return;
            }
        };
        tracing::info!(
            character_id = player.character.0,
            level = player.level,
            stat_points = player.stat_points,
            "level up"
        );
        self.queue_progression_call(id, ProgressionCall::LevelMultiCast(PawnTarget::Own));
        self.queue_progression_call(id, ProgressionCall::LevelChange(change));
        if let Some(credited) = credited {
            let change = crate::player::Player::change_exp(credited.0);
            self.queue_progression_call(id, ProgressionCall::ChangeExp(change));
        }
        self.queue_progression_call(
            id,
            ProgressionCall::LevelMulticast(PawnTarget::Own, cast.clone()),
        );
        for viewer in self.observers_of(UnitRef::Player(id)) {
            self.queue_progression_call(
                viewer,
                ProgressionCall::LevelMultiCast(PawnTarget::Remote(id)),
            );
            self.queue_progression_call(
                viewer,
                ProgressionCall::LevelMulticast(PawnTarget::Remote(id), cast.clone()),
            );
        }
        if let Some(change) = stats {
            self.push_progression_stats(id, change);
        }
        self.save_progression(id);
        // The new level may let it enter an event whose notice it was not told (user 2026-12-31).
        self.tell_notices_now_open(id);
    }

    /// Runs Task 22's stat recalc on player `id` (its level, stats and worn items); `None` when it
    /// left or the recalc fails (logged: the old values stay).
    pub(super) fn refresh_player_stats(&mut self, id: PlayerId) -> Option<StatsChange> {
        let content = Arc::clone(&self.session.content);
        let now_unix_s = self.unix_s();
        let placed = self.players.get_mut(id)?;
        match placed.player.refresh_stats(&content, now_unix_s) {
            Ok(change) => Some(change),
            Err(error) => {
                tracing::error!(
                    character_id = placed.player.character.0,
                    %error,
                    "stat recalc failed; the old values stay"
                );
                None
            }
        }
    }

    /// The pushes of a progression's stat refresh (K99): 0x12 when the maximum weight moved, then
    /// 0x08/0x00 and 0x08/0x01 when a maximum moved and 0x13/0x02.
    pub(super) fn push_progression_stats(&mut self, id: PlayerId, change: StatsChange) {
        let weight_moved = self
            .players
            .get(id)
            .is_some_and(|p| p.player.weight.maximum != change.previous_max_weight);
        if weight_moved {
            self.push_weight(id);
        }
        self.push_stats(id, change);
    }

    /// The snapshot of player `id` is queued in the persist phase of this tick (a level-up, a reset), once
    /// however often this is called: a connected player only, as the periodic save. An exchange of the player
    /// that starts before then takes it along first: a purchase of premiums or battle points keeps them out
    /// of every later save until its answer.
    pub(super) fn save_progression(&mut self, id: PlayerId) {
        if let Some(placed) = self.players.get_mut(id) {
            placed.save_due = true;
        }
    }

    /// Queues a progression RPC on player `id`'s UDP session (dropped without one).
    pub(super) fn queue_progression_call(&mut self, id: PlayerId, call: ProgressionCall) {
        let character = self.players.get(id).map(|p| p.player.character);
        match self.udp_session_mut(id) {
            Some(session) => session.queue_progression_call(call),
            None => tracing::debug!(
                character_id = character.map(|c| c.0),
                rpc = call.name(),
                "progression rpc of a player without a udp session dropped"
            ),
        }
    }
}

/// `value` as the `i32` of `RecvUserExpServer`'s parameters, saturated.
fn saturated_i32(value: i64) -> i32 {
    i32::try_from(value.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(i32::MAX)
}

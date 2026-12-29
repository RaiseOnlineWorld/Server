//! The stat and skill resets of [`super`] (`Server_SocialCommand_ResetPoints`, a GM's reset):
//! their gates, codes, payment and replies (module documentation of [`super`]).

use std::sync::Arc;

use ro_content::{CountKey, ItemTable};
use ro_util::Gold;

use super::super::Instance;
use super::{ResetPayment, ResetRefusal};
use crate::item::{Container, ItemTxn, TxnAction, TxnId, TxnLimits, TxnNotice, TxnRequest, plan};
use crate::player::Player;
use crate::player::money::{self, GoldReason};
use crate::progression::ProgressionCall;
use crate::progression::points::{
    self, FREE_SKILL_POINTS, RESET_ITEM, ResetCheck, ResetCode, SKILL_RESET_HELD, SkillResetCode,
};
use crate::unit::PlayerId;

/// No switch turns a reset off for one character or the whole server yet (`+0x2D88` / `+0x2D89`,
/// `0x14C48DFDC` / `0x14C48DFDB`); the death match and the snow war do (`Instance::special_mode`).
const RESET_SWITCHED_OFF: bool = false;

impl Instance {
    /// The stat reset (`AllPointChange`, `fpl` §3.1): gates, payment (none for a GM's, `payment`),
    /// the class values and the formula's free points; `AllPointChangeClinet` with the code.
    /// A GM's free reset tells its refusal to the GM, not to the target's client (it asked for
    /// nothing).
    ///
    /// # Errors
    /// [`ResetRefusal`]: nothing changed.
    pub(in crate::instance) fn reset_stats(
        &mut self,
        id: PlayerId,
        payment: ResetPayment,
    ) -> Result<(), ResetRefusal> {
        let content = Arc::clone(&self.session.content);
        let cap = content.mechanics.count(CountKey::LevelCap);
        let Some(placed) = self.players.get(id) else {
            return Err(ResetRefusal::Formula);
        };
        let player = &placed.player;
        let free = player.premiums.free_stat_reset(&content.premiums);
        let check = ResetCheck {
            disabled: RESET_SWITCHED_OFF || self.special_mode(),
            worn_requires_stats: worn_requires_stats(player, &content.items),
            level: player.level,
            level_cap: cap,
        };
        let (Ok(level), Some(base)) = (
            u8::try_from(player.level),
            points::class_base_stats(player.class),
        ) else {
            tracing::error!(
                character_id = player.character.0,
                level = player.level,
                "stat reset of a level or class outside the formula"
            );
            return Err(ResetRefusal::Formula);
        };
        if let Err(code) = points::stat_reset_gate(check) {
            if payment == ResetPayment::Paid {
                self.reply(id, |p| {
                    p.all_point_change(code)
                        .map(ProgressionCall::AllPointChange)
                });
            }
            return Err(ResetRefusal::Gate(code));
        }
        if payment == ResetPayment::Paid && !self.pay_reset(id, points::reset_cost(level, free)) {
            self.reply(id, |p| {
                p.all_point_change(ResetCode::PaymentRefused)
                    .map(ProgressionCall::AllPointChange)
            });
            return Err(ResetRefusal::Payment);
        }
        let free_points = points::free_stat_points(level);
        let mut is_changed = false;
        if let Some(placed) = self.players.get_mut(id) {
            let player = &mut placed.player;
            is_changed = (player.stats, player.stat_points) != (base, free_points);
            player.stats = base;
            player.stat_points = free_points;
        }
        // Nothing spent: the answer alone, no recalc and no save.
        let changed = is_changed.then(|| self.refresh_player_stats(id)).flatten();
        self.reply(id, |p| {
            p.all_point_change(ResetCode::Done)
                .map(ProgressionCall::AllPointChange)
        });
        if let Some(change) = changed {
            self.push_progression_stats(id, change);
        }
        if is_changed {
            self.save_progression(id);
        }
        self.tell_points(id, super::PointsShown::Stats);
        Ok(())
    }

    /// The skill reset (`AllSkillPointChange`, `0x145777380`, K184): the gates in the body's order,
    /// the payment (none for a GM's, `payment`), the trees cleared, the free points of the formula,
    /// the skill bar emptied; `AllSkillPointChangeClinet(code, free)` on every path of a player's
    /// own reset ([`SkillResetCode`]). A GM's reset tells its refusal to the GM only.
    ///
    /// # Errors
    /// [`ResetRefusal`]: nothing changed.
    pub(in crate::instance) fn reset_skills(
        &mut self,
        id: PlayerId,
        payment: ResetPayment,
    ) -> Result<(), ResetRefusal> {
        let points = |instance: &Self| {
            let placed = instance.players.get(id)?;
            Some((placed.player.skill_points, placed.player.skill_bar.clone()))
        };
        let before = points(self);
        let outcome = self.skill_reset_outcome(id, payment);
        let code = match outcome {
            Ok(code) => code,
            Err(ResetRefusal::Gate(_)) => SkillResetCode::Disabled,
            Err(ResetRefusal::NothingToReset) => SkillResetCode::NothingToReset,
            Err(ResetRefusal::Payment) => SkillResetCode::PaymentRefused,
            Err(ResetRefusal::Formula) => return Err(ResetRefusal::Formula),
        };
        if outcome.is_ok() || payment == ResetPayment::Paid {
            self.reply(id, |p| {
                p.all_skill_point_change(code)
                    .map(ProgressionCall::AllSkillPointChange)
            });
        }
        // Nothing cleared: the answer alone, no recalc and no save.
        if outcome.is_ok() && points(self) != before {
            if let Some(change) = self.refresh_player_stats(id) {
                self.push_progression_stats(id, change);
            }
            self.save_progression(id);
        }
        if outcome.is_ok() {
            self.tell_points(id, super::PointsShown::Skills);
        }
        outcome.map(|_| ())
    }

    /// The state change of [`Self::reset_skills`]: its code when done (0, or 1 below level 10).
    fn skill_reset_outcome(
        &mut self,
        id: PlayerId,
        payment: ResetPayment,
    ) -> Result<SkillResetCode, ResetRefusal> {
        let special_mode = self.special_mode();
        let Some(placed) = self.players.get(id) else {
            return Err(ResetRefusal::Formula);
        };
        let player = &placed.player;
        let Ok(level) = u8::try_from(player.level) else {
            return Err(ResetRefusal::Formula);
        };
        let character = player.character;
        let free = player
            .premiums
            .free_skill_reset(&self.session.content.premiums);
        if RESET_SWITCHED_OFF || special_mode {
            tracing::debug!(character_id = character.0, "skill reset switched off");
            return Err(ResetRefusal::Gate(ResetCode::Disabled));
        }
        if level < points::SKILL_POINTS_FROM_LEVEL {
            if let Some(placed) = self.players.get_mut(id) {
                clear(&mut placed.player.skill_points, SKILL_RESET_BELOW_LEVEL);
            }
            return Ok(SkillResetCode::BelowSkillLevel);
        }
        let held = player
            .skill_points
            .get(SKILL_RESET_HELD)
            .is_some_and(|entries| entries.iter().any(|v| *v != 0));
        if !held && player.free_skill_points() != 0 {
            tracing::debug!(
                character_id = character.0,
                "skill reset with nothing to reset"
            );
            return Err(ResetRefusal::NothingToReset);
        }
        if payment == ResetPayment::Paid && !self.pay_reset(id, points::reset_cost(level, free)) {
            tracing::debug!(character_id = character.0, "skill reset payment refused");
            return Err(ResetRefusal::Payment);
        }
        if let Some(placed) = self.players.get_mut(id) {
            let player = &mut placed.player;
            clear(&mut player.skill_points, SKILL_RESET_HELD);
            if let Some(free) = player.skill_points.get_mut(FREE_SKILL_POINTS) {
                *free = i32::from(points::free_skill_points(level));
            }
            player.skill_bar.clear();
        }
        Ok(SkillResetCode::Done)
    }

    /// Whether a death match or a snow war runs on this server or in this instance's room (`ServerEvents`, s2c
    /// 0x35, as the player was told it): the point bodies' `g_bDeathMatchModeActive` / `g_bSnowWarModeActive` gates.
    pub(super) fn special_mode(&self) -> bool {
        let events = self.session.events.with_room(self.room_mode());
        events.death_match || events.snow_war
    }

    /// Pays a reset's `cost` (`0x1457CCC30`): one [`RESET_ITEM`] when the inventory holds one, else
    /// the gold; whether it was paid. A cost of 0 is paid without a transaction.
    fn pay_reset(&mut self, id: PlayerId, cost: Gold) -> bool {
        if cost.0 == 0 {
            return true;
        }
        let content = Arc::clone(&self.session.content);
        let cap = self.item_deps.gold_carry_cap;
        let Some(placed) = self.players.get(id) else {
            return false;
        };
        let player = &placed.player;
        let mut limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
        limits.now = jiff::Timestamp::from_millisecond(self.clock.unix_millis()).ok();
        if let Some(txn) = plan_reset_item(player, &content.items, &limits) {
            return self.start_noticed_txn(id, txn, TxnNotice::Changed);
        }
        match money::lose_gold(
            player,
            cost,
            GoldReason::PointReset,
            &content,
            money::POLICY,
        ) {
            Ok(txn) => self.start_noticed_txn(id, txn, TxnNotice::PointReset { cost, cap }),
            Err(error) => {
                tracing::debug!(
                    character_id = player.character.0,
                    cost = cost.0,
                    %error,
                    "reset payment refused"
                );
                false
            }
        }
    }
}

/// The entries the skill reset clears below level 10: `0x145777380` stores a zero `u64` at `+0x30DC`
/// and a zero `u16` at `+0x30E4`, entries 0 … 9.
const SKILL_RESET_BELOW_LEVEL: std::ops::RangeInclusive<usize> = 0..=9;

/// Sets the skill point entries `range` to 0.
fn clear(entries: &mut [i32], range: std::ops::RangeInclusive<usize>) {
    if let Some(slots) = entries.get_mut(range) {
        slots.fill(0);
    }
}

/// Whether an item `player` wears has a row with a non-zero `ReqStr` … `ReqCha` (`fpl` §3.1: the
/// 40 equipment slots).
pub(in crate::instance) fn worn_requires_stats(player: &Player, items: &ItemTable) -> bool {
    player.inventory.entries(Container::Equipment).any(|entry| {
        items.get(entry.item.item).is_some_and(|def| {
            def.required_strength != 0
                || def.required_stamina != 0
                || def.required_dexterity != 0
                || def.required_intelligence != 0
                || def.required_charisma != 0
        })
    })
}

/// Plans the consume of one [`RESET_ITEM`] of `player`'s inventory, if it holds one.
fn plan_reset_item(player: &Player, items: &ItemTable, limits: &TxnLimits) -> Option<ItemTxn> {
    let holds = player
        .inventory
        .iter(Container::Inventory)
        .any(|(_, item)| item.item == RESET_ITEM);
    if !holds {
        return None;
    }
    plan(
        &player.inventory,
        player.gold,
        items,
        limits,
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::UseOf {
                item: RESET_ITEM,
                count: 1,
            },
        },
    )
    .ok()
}

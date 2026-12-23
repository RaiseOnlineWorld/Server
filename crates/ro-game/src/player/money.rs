//! The money functions (K113 Q7 as amended by K129; plan Phase 3 Task 23): every system that costs
//! or pays gold goes through [`has_gold`], [`lose_gold`] and [`gain_gold`] under a [`MoneyPolicy`].
//!
//! **Enforced.** [`MoneyPolicy::Enforce`] is the only policy since Phase 3 (Phase 2's
//! `AlwaysSucceed` is removed): a cost the balance does not cover is refused and a payment that
//! would pass the carry cap (`GoldCarryCap`, D-7) is refused, never clamped (HDKO clamps; the
//! client's own checks refuse, `fpl` §6.2, E-5). Gold is `i64` with checked arithmetic (R-RUST-3).
//!
//! **Gold changes only through item transactions (D-1).** The functions never touch the balance:
//! [`lose_gold`] plans a Consume (`TxnAction::Pay`, a cost with no other side: a gate, later a
//! repair), [`gain_gold`] an Exchange with the other side that pays (gold from the ground, Task 30).
//! The caller proposes the planned transaction; the instance applies it (`instance::items`), so
//! the balance changes in the apply phase only (R-ARCH-2) and the economy log row commits with it
//! (D-8). A purchase and a sale move their gold inside their own Exchange (`crate::shop`).
//!
//! **What pending exchanges hold back.** A pending exchange reserves the gold it will take and the
//! gold it will give (`item::Reserve`); [`has_gold`] counts the first, the planner both.
//!
//! **When a gate's cost is charged.** When the action is certain: a gate on its landing (same zone)
//! or on World's issued transfer (another zone), so a refused transfer costs nothing (Task 27 review
//! M-2; `instance::shop`).

use ro_content::Content;
use ro_protocol::enums::EGoldLossType;
use ro_util::Gold;

use super::Player;
use crate::item::{
    Counterpart, EconomyReason, Exchange, ItemTxn, TxnAction, TxnError, TxnId, TxnLimits,
    TxnRequest, plan,
};

/// How the money functions treat a cost or a payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyPolicy {
    /// Phase 3 on (K129): a cost the balance does not cover and a payment beyond the carry cap are
    /// refused; nothing is clamped.
    Enforce,
}

/// The policy of this server.
pub const POLICY: MoneyPolicy = MoneyPolicy::Enforce;

/// Why gold is lost or gained, for the log and the economy log row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldReason {
    /// The cost of a gate teleport (`DT_TeleportGateInfoDB.TeleportCost`, K122 G5).
    GateTeleport,
    /// Gold a dead monster leaves (Task 30's loot gold).
    MonsterDrop,
    /// The cost of a stat or skill point reset (Task 27, `fpl` §3.3).
    PointReset,
}

impl GoldReason {
    /// The log value of the reason.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GateTeleport => "gate_teleport",
            Self::MonsterDrop => "monster_drop",
            Self::PointReset => "point_reset",
        }
    }

    /// The `EGoldLossType` of the economy log row (`economy_log.md` section 2).
    pub const fn log_reason(self) -> EGoldLossType {
        match self {
            Self::GateTeleport => EGoldLossType::GateTeleport,
            Self::MonsterDrop => EGoldLossType::NpcDrop,
            // No `EGoldLossType` names a reset (guessed, register row).
            Self::PointReset => EGoldLossType::Default,
        }
    }
}

/// Why a cost or a payment is refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    /// The amount is below zero (a server fault: amounts come from content).
    #[error("a negative amount of gold")]
    NegativeAmount(Gold),
    /// The balance, beside what pending exchanges will take, does not cover the cost.
    #[error("not enough gold: {} asked, {} spendable", .amount.0, .spendable.0)]
    NotEnoughGold {
        /// The cost.
        amount: Gold,
        /// The balance less what pending exchanges will take.
        spendable: Gold,
    },
    /// The payment would carry the balance beyond the carry cap.
    #[error("the gold carry cap would be passed")]
    AboveCap,
    /// The planner refused the transaction for another reason.
    #[error(transparent)]
    Refused(TxnError),
}

impl From<TxnError> for MoneyError {
    fn from(error: TxnError) -> Self {
        match error {
            TxnError::GoldCap => Self::AboveCap,
            other => Self::Refused(other),
        }
    }
}

/// The balance `player` can spend: its gold less what its pending exchanges will take.
fn spendable(player: &Player) -> Gold {
    Gold(
        player
            .gold
            .0
            .checked_sub(player.inventory.reserve().gold_out)
            .filter(|left| *left >= 0)
            .unwrap_or(0),
    )
}

/// The balance `player` keeps once it pays `amount` under `policy`, beside what its pending
/// exchanges will take: the check of every cost before it is planned.
///
/// # Errors
/// [`MoneyError::NegativeAmount`], or [`MoneyError::NotEnoughGold`] when the spendable balance
/// does not cover `amount`.
pub fn has_gold(player: &Player, amount: Gold, policy: MoneyPolicy) -> Result<Gold, MoneyError> {
    match policy {
        MoneyPolicy::Enforce => {
            if amount.0 < 0 {
                return Err(MoneyError::NegativeAmount(amount));
            }
            let spendable = spendable(player);
            spendable
                .checked_sub(amount)
                .ok_or(MoneyError::NotEnoughGold { amount, spendable })
        }
    }
}

fn request(player: &Player, action: TxnAction) -> TxnRequest {
    TxnRequest {
        id: TxnId::DRAFT,
        character: player.character,
        action,
    }
}

/// Plans `player`'s payment of `amount` for `reason` with no other side: a Consume of gold (D-1;
/// a gate cost, later a repair). The caller proposes it; the instance applies it.
///
/// # Errors
/// [`MoneyError`]: a negative or zero amount, a balance that does not cover it (beside pending
/// exchanges), or a reason that names no loss.
pub fn lose_gold(
    player: &Player,
    amount: Gold,
    reason: GoldReason,
    content: &Content,
    policy: MoneyPolicy,
) -> Result<ItemTxn, MoneyError> {
    has_gold(player, amount, policy)?;
    let limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &limits,
        request(
            player,
            TxnAction::Pay {
                amount,
                reason: reason.log_reason(),
            },
        ),
    )
    .map_err(|error| match error {
        TxnError::NotEnoughGold => MoneyError::NotEnoughGold {
            amount,
            spendable: spendable(player),
        },
        other => other.into(),
    })?;
    tracing::debug!(
        character_id = player.character.0,
        amount = amount.0,
        reason = reason.as_str(),
        balance = player.gold.0,
        "gold cost planned"
    );
    Ok(txn)
}

/// Plans `player`'s receipt of `amount` gold for `reason` from `counterpart` (gold a monster
/// leaves on the ground): an Exchange with no item (D-1). Refused, never clamped, when the balance
/// beside what pending exchanges will give would pass the carry cap.
///
/// # Errors
/// [`MoneyError`]: a negative or zero amount, the carry cap, or a reason that names no gain.
pub fn gain_gold(
    player: &Player,
    amount: Gold,
    reason: GoldReason,
    counterpart: Counterpart,
    content: &Content,
    policy: MoneyPolicy,
) -> Result<ItemTxn, MoneyError> {
    match policy {
        MoneyPolicy::Enforce => {
            if amount.0 < 0 {
                return Err(MoneyError::NegativeAmount(amount));
            }
            let limits = TxnLimits::for_player(player, content.mechanics.gold_carry_cap());
            let txn = plan(
                &player.inventory,
                player.gold,
                &content.items,
                &limits,
                request(
                    player,
                    TxnAction::Exchange(Exchange {
                        receive: Vec::new(),
                        give: Vec::new(),
                        gold_delta: amount.0,
                        reason: EconomyReason::Gold(reason.log_reason()),
                        counterpart,
                    }),
                ),
            )?;
            tracing::debug!(
                character_id = player.character.0,
                amount = amount.0,
                reason = reason.as_str(),
                balance = player.gold.0,
                "gold payment planned"
            );
            Ok(txn)
        }
    }
}

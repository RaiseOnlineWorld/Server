//! The castle owner's share of the tax (Phase 7 Task 23b; official: the owner receives a share of the tax
//! that Dorion collects anyway, so nobody pays more because of it; K229 (3): 3 %, a setting, guessed).
//!
//! **Once per sale.** A sale's tax is reported after its commit, as a [`CollectedTax`]: a value that is
//! neither copied nor cloned and is used up by [`TaxLedger::collect`].
//!
//! **Rounding.** The share of one sale is hardly ever whole gold: 3 % of a tax of 30 is 0.9. The ledger
//! counts hundredths of a gold and hands out whole gold only, so many small sales pay what one large one
//! would, and the owner never gets more than the share of the sum.
//!
//! **Gold may go missing, never appear.** The balance lives in the database and grows only by the amounts
//! of [`TaxLedger::begin_write`] ([`ro_db::EventStateRepo::collect_tax`]). An amount leaves memory when its
//! write starts. It comes back only when the database certainly did not take it; when nobody can tell, it
//! is given up. A stop of the server loses what was not written, at most [`WRITE_INTERVAL`] of it.
//!
//! **The owner changes.** The balance and what is still in memory belong to the castle and pass to the new
//! owner (guessed). A write names the owner it is for; one that comes too late does nothing. Without an
//! owner nothing is collected, and what was in memory is gone.

use std::time::Duration;

use ro_content::event::config::CastleWarConfig;
use ro_db::{DbError, TaxDeposit};
use ro_util::{ClanId, Gold};

/// How often the director writes the collected share. It also writes before a withdrawal and at the
/// server's stop.
pub const WRITE_INTERVAL: Duration = Duration::from_secs(60);

/// Hundredths of a gold in one gold: a share in percent of whole gold is whole in them.
const HUNDREDTHS: u128 = 100;

/// The tax of one committed sale.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "a collected tax is reported to the ledger"]
pub struct CollectedTax(Gold);

impl CollectedTax {
    /// The tax the economy log books as `MarketTax` for a sale whose transaction has committed. `None` for a
    /// sale without a tax.
    pub fn of_committed_sale(tax: Gold) -> Option<Self> {
        (tax.0 > 0).then_some(Self(tax))
    }
}

/// The owner's share of the tax, percent (`castle_war.tax_share_percent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaxShare(u8);

impl TaxShare {
    /// A share of `percent`; `None` above 100: the owner never gets more than the tax.
    pub fn new(percent: u8) -> Option<Self> {
        (u128::from(percent) <= HUNDREDTHS).then_some(Self(percent))
    }

    /// The percent.
    pub const fn percent(self) -> u8 {
        self.0
    }
}

/// The most the balance grows to (`castle_war.maximum_tax_balance`); `None` = no limit.
pub fn balance_cap(config: &CastleWarConfig) -> Option<Gold> {
    config
        .maximum_tax_balance
        .map(|cap| Gold(i64::try_from(cap.get()).unwrap_or(i64::MAX)))
}

/// How the write of an amount ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaxWriteEnd {
    /// The balance holds it, and is this now.
    Written(Gold),
    /// The castle has another owner in the database: nothing was written.
    NotTheOwner,
    /// Nothing was written.
    Failed,
    /// Nobody can tell whether it was written.
    Unknown,
}

impl TaxWriteEnd {
    /// The end of a [`ro_db::EventStateRepo::collect_tax`].
    pub fn of(result: &Result<Option<Gold>, DbError>) -> Self {
        match result {
            Ok(Some(balance)) => Self::Written(*balance),
            Ok(None) => Self::NotTheOwner,
            Err(DbError::CommitUnknown(_)) => Self::Unknown,
            Err(_) => Self::Failed,
        }
    }
}

/// The share that is collected and not written yet, in the director's memory.
#[derive(Debug, Default)]
pub struct TaxLedger {
    owner: Option<ClanId>,
    /// Hundredths of a gold.
    collected: u128,
    /// The gold of the write under way.
    in_flight: Option<Gold>,
}

impl TaxLedger {
    /// The ledger of a castle that belongs to `owner`.
    pub fn new(owner: Option<ClanId>) -> Self {
        Self {
            owner,
            collected: 0,
            in_flight: None,
        }
    }

    /// The owner.
    pub fn owner(&self) -> Option<ClanId> {
        self.owner
    }

    /// Counts the owner's `share` of the tax of a sale. Without an owner the whole tax stays destroyed.
    pub fn collect(&mut self, tax: CollectedTax, share: TaxShare) {
        if self.owner.is_none() {
            return;
        }
        // A tax is above 0 ([`CollectedTax::of_committed_sale`]).
        let gold = u128::from(tax.0.0.unsigned_abs());
        let hundredths = gold.saturating_mul(u128::from(share.0));
        self.collected = self.collected.saturating_add(hundredths);
    }

    /// The whole gold to write now; it has left memory, and [`Self::settle`] says how its write ended.
    /// `None` = nothing to write, or a write is under way.
    pub fn begin_write(&mut self, cap: Option<Gold>) -> Option<TaxDeposit> {
        let owner = self.owner?;
        if self.in_flight.is_some() {
            return None;
        }
        let whole = i64::try_from(self.collected / HUNDREDTHS).unwrap_or(i64::MAX);
        if whole == 0 {
            return None;
        }
        self.collected = self
            .collected
            .saturating_sub(u128::from(whole.unsigned_abs()).saturating_mul(HUNDREDTHS));
        let gold = Gold(whole);
        self.in_flight = Some(gold);
        Some(TaxDeposit { owner, gold, cap })
    }

    /// Whether a write is under way.
    pub fn is_writing(&self) -> bool {
        self.in_flight.is_some()
    }

    /// The write under way ended. Only gold that certainly was not written comes back. After
    /// [`TaxWriteEnd::NotTheOwner`] the director's owner is wrong: it reads the castle again.
    pub fn settle(&mut self, end: TaxWriteEnd) {
        let Some(gold) = self.in_flight.take() else {
            return;
        };
        if end == TaxWriteEnd::Failed && self.owner.is_some() {
            let hundredths = u128::from(gold.0.unsigned_abs()).saturating_mul(HUNDREDTHS);
            self.collected = self.collected.saturating_add(hundredths);
        }
    }

    /// The database gave the castle to `owner`.
    pub fn owner_changed(&mut self, owner: Option<ClanId>) {
        self.owner = owner;
        if owner.is_none() {
            self.collected = 0;
        }
    }
}

/// Why nothing is withdrawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum WithdrawalRefusal {
    /// The player's clan does not own the castle, or it has none.
    #[error("the clan does not own the castle")]
    NotTheOwner,
    /// Only the leader of the clan takes the gold.
    #[error("only the leader withdraws")]
    NotTheLeader,
    /// Not above 0.
    #[error("the amount is not above 0")]
    Amount,
    /// More than the balance.
    #[error("the balance is smaller")]
    Balance,
}

/// The clan a player withdraws for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Withdrawer {
    /// Its clan.
    pub clan: Option<ClanId>,
    /// Whether it leads it.
    pub is_leader: bool,
}

/// What a withdrawal of `gold` from a castle of `owner` with `balance` takes. The database asks owner and
/// balance again, in the transaction that gives the gold ([`ro_db::withdraw_tax`]); this is the friendly
/// answer before it.
///
/// # Errors
/// [`WithdrawalRefusal`].
pub fn check_withdrawal(
    who: Withdrawer,
    owner: Option<ClanId>,
    balance: Gold,
    gold: Gold,
) -> Result<(ClanId, Gold), WithdrawalRefusal> {
    let clan = who
        .clan
        .filter(|clan| owner == Some(*clan))
        .ok_or(WithdrawalRefusal::NotTheOwner)?;
    if !who.is_leader {
        return Err(WithdrawalRefusal::NotTheLeader);
    }
    if gold.0 <= 0 {
        return Err(WithdrawalRefusal::Amount);
    }
    if gold > balance {
        return Err(WithdrawalRefusal::Balance);
    }
    Ok((clan, gold))
}

/// What the castle window shows of the tax (`CDWOptions`, RE 7-05 and 7-18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CastleTaxView {
    /// `MinTaxPercent`, `MaxTaxPercent`, `LunaskarTaxPercent` and `ProteanTaxPercent`: all four the share.
    /// How the owner would set the rate is not known, so the bounds leave no choice.
    pub percent: u8,
    /// `MaxTaxGoldBalanceValue`. What the client shows without a cap is not known: 0 (guessed).
    pub maximum_balance: i64,
    /// `TaxGoldBalance`: what the database holds.
    pub balance: i64,
}

impl CastleTaxView {
    /// The view of `balance` under `share` and `cap`.
    pub fn new(share: TaxShare, cap: Option<Gold>, balance: Gold) -> Self {
        Self {
            percent: share.0,
            maximum_balance: cap.map_or(0, |cap| cap.0),
            balance: balance.0,
        }
    }
}

#[cfg(test)]
mod tests;

//! The castle owner's share of the market's tax in the service (Phase 7 Task 23b, P9-491, K229 (3)): the market
//! tells the tax of every committed sale ([`crate::social::market::Market::reporting_tax`]); the service counts the
//! share in its [`TaxLedger`] and writes it to the castle's balance once a minute ([`WRITE_INTERVAL`]) and at the
//! orderly stop. The rules of the ledger are in `event/castle_war/tax.rs`: gold may go missing, never appear.
//!
//! **Which castle.** The castle war whose row names the owner at the boot, or the war whose winner the service
//! wrote at its end. Without an owner nothing is collected.
//!
//! **Not here yet:** the leader's withdrawal (`RewardClaim::CastleTax`, Task 23b) and the castle window's view of
//! the balance (`CDWOptions`); P9-491 names them as still open.

use std::time::Instant;

use ro_content::Content;
use ro_content::event::config::EventConfig;
use ro_db::EventStateKey;
use ro_util::{ClanId, EventId, Gold};
use tokio::sync::mpsc;

use super::EventService;
use crate::deadline::lock_until;
use crate::event::castle_war::tax::{
    CollectedTax, TaxLedger, TaxShare, TaxWriteEnd, WRITE_INTERVAL, balance_cap,
};

/// The castle whose owner collects, with the settings of its war.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TaxedCastle {
    key: EventStateKey,
    share: TaxShare,
    cap: Option<Gold>,
}

impl TaxedCastle {
    /// The castle of the war `event`, whose row is `key`. `None` = `event` is no castle war, or its share is above
    /// 100 % (which the content load refuses already).
    pub(super) fn of(content: &Content, event: EventId, key: EventStateKey) -> Option<Self> {
        let definition = content.events.definition(event)?;
        let EventConfig::CastleWar(config) = &definition.config else {
            return None;
        };
        Some(Self {
            key,
            share: TaxShare::new(config.tax_share_percent)?,
            cap: balance_cap(config),
        })
    }
}

/// The share collected in memory and when it is written next.
#[derive(Debug)]
pub(super) struct CastleTax {
    castle: Option<TaxedCastle>,
    ledger: TaxLedger,
    write_at: Instant,
}

impl CastleTax {
    /// The share of `owner` of `castle`, first written a [`WRITE_INTERVAL`] after `now`.
    pub(super) fn new(castle: Option<TaxedCastle>, owner: Option<ClanId>, now: Instant) -> Self {
        Self {
            castle,
            ledger: TaxLedger::new(castle.and(owner)),
            write_at: lock_until(now, WRITE_INTERVAL),
        }
    }
}

/// The next tax the market tells; never ends while nobody tells any.
pub(super) async fn heard_tax(
    taxes: &mut Option<mpsc::UnboundedReceiver<CollectedTax>>,
) -> Option<CollectedTax> {
    match taxes {
        Some(taxes) => taxes.recv().await,
        None => std::future::pending().await,
    }
}

impl EventService {
    /// The tax of a committed sale: its share is counted for the owner, if the castle has one.
    pub(super) fn take_tax(&mut self, tax: CollectedTax) {
        // Without a castle war that knows an owner the whole tax stays destroyed.
        if let Some(castle) = self.castle_tax.castle {
            self.castle_tax.ledger.collect(tax, castle.share);
        }
    }

    /// Writes the collected share when its minute has come.
    pub(super) async fn write_tax_when_due(&mut self) {
        let now = self.deps.clock.now();
        if now < self.castle_tax.write_at {
            return;
        }
        self.castle_tax.write_at = lock_until(now, WRITE_INTERVAL);
        // What fails goes out with the next minute.
        self.write_tax().await;
    }

    /// Writes the whole gold of the collected share. Only gold that certainly was not written stays in memory; a
    /// castle that has another owner in the database is read again, and the next share is that owner's.
    pub(super) async fn write_tax(&mut self) {
        let Some(castle) = self.castle_tax.castle else {
            return;
        };
        let Some(deposit) = self.castle_tax.ledger.begin_write(castle.cap) else {
            return;
        };
        let at = self.wall();
        let result = self.deps.runs.collect_tax(castle.key, &deposit, at).await;
        let end = TaxWriteEnd::of(&result);
        self.castle_tax.ledger.settle(end);
        let event_id = castle.key.event.0;
        match (end, result) {
            (TaxWriteEnd::Written(balance), _) => tracing::debug!(
                event_id,
                gold = deposit.gold.0,
                balance = balance.0,
                "the castle owner's share of the tax is written"
            ),
            (TaxWriteEnd::NotTheOwner, _) => {
                tracing::warn!(
                    event_id,
                    gold = deposit.gold.0,
                    "the castle has another owner: its share is not written"
                );
                self.read_tax_owner(castle.key).await;
            }
            (_, Err(error)) => tracing::warn!(
                event_id,
                gold = deposit.gold.0,
                %error,
                "the castle owner's share of the tax is not written"
            ),
            (_, Ok(_)) => {}
        }
    }

    /// The owner the castle's row names now collects.
    async fn read_tax_owner(&mut self, key: EventStateKey) {
        match self.deps.runs.castle(key).await {
            Ok(state) => {
                let owner = state.and_then(|state| state.owner);
                self.castle_tax.ledger.owner_changed(owner);
            }
            // The ledger keeps its owner; the next write asks again.
            Err(error) => tracing::warn!(
                event_id = key.event.0,
                %error,
                "the castle's owner is not read again"
            ),
        }
    }

    /// The war `event` gave the castle of `key` to `owner`: from now on its share is collected for it.
    pub(super) fn tax_owner_changed(
        &mut self,
        event: EventId,
        key: EventStateKey,
        owner: Option<ClanId>,
    ) {
        let castle = TaxedCastle::of(&self.deps.content, event, key);
        if castle != self.castle_tax.castle {
            // Another castle: what was collected for the old one is the old owner's and stays unwritten.
            self.castle_tax.castle = castle;
            self.castle_tax.ledger = TaxLedger::new(None);
        }
        self.castle_tax.ledger.owner_changed(castle.and(owner));
    }

    /// At the orderly stop: what still waits in the channel is counted, then everything whole is written.
    pub(super) async fn write_tax_at_the_stop(&mut self) {
        let mut heard = Vec::new();
        if let Some(taxes) = &mut self.taxes {
            while let Ok(tax) = taxes.try_recv() {
                heard.push(tax);
            }
        }
        for tax in heard {
            self.take_tax(tax);
        }
        self.write_tax().await;
    }
}

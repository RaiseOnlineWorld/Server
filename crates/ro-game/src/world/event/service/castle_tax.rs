//! The castle owner's share of the market's tax in the service (Phase 7 Task 23b, P9-491, K229 (3)): the market
//! tells the tax of every committed sale ([`crate::social::market::Market::reporting_tax`]); the service counts the
//! share in its [`TaxLedger`] and writes it to the castle's balance once a minute ([`WRITE_INTERVAL`]) and at the
//! orderly stop. The rules of the ledger are in `event/castle_war/tax.rs`: gold may go missing, never appear.
//!
//! **Which castle.** The castle war whose row names the owner at the boot, or the war whose winner the service
//! wrote at its end. Without an owner nothing is collected: also after the owner's clan was disbanded outside a war
//! (K426), until the next war has a winner.
//!
//! **Weekly** (K409 (7), PN 10.0.6: "the 3% tax share will be assigned to the winning clan on a weekly basis"): what
//! the minute writes is the share not yet assigned; at the first minute of a new week of the event zone (Monday 00:00,
//! `guessed`) the service asks the database to move it into the balance the owner may take
//! ([`ro_db::EventStateRepo::assign_tax`]). The database keeps the week it assigned, so a restart never assigns a week
//! twice; the service only remembers which week it asked for last.
//!
//! **The castle tax window** (P11-104, RE ed81c7d1b: `CDW_MainTaxMenu` over the clan socket's `cdw`): `stats` and
//! `history` read the castle's row and show its owner and balance, `history` with the castle's tax history (K418 (1),
//! RE 67fa7689b: every withdrawal and weekly collection, written by the database with its gold, the newest
//! [`HISTORY_PAGE`] of them); `manage` `withdraw` takes gold of the balance for the
//! leader of the owner clan ([`check_withdrawal`] on what the clans say of the caller, then the database asks owner and
//! balance again) and puts it into the leader's My Orders box in the same transaction (as a king's gift, `guessed`); the
//! market reads that box again. The castle window's replicated view (`CDWOptions`) is the holders' (P9-491).

use std::sync::Arc;
use std::time::Instant;

use jiff::Timestamp;
use ro_content::Content;
use ro_content::event::config::EventConfig;
use ro_db::EventStateKey;
use ro_util::{ClanId, EventId, Gold};
use tokio::sync::{mpsc, oneshot};

use super::EventService;
use crate::deadline::lock_until;
use crate::event::castle_war::tax::{
    CollectedTax, HISTORY_PAGE, TaxLedger, TaxShare, TaxWindowAnswer, TaxWindowAsk,
    TaxWindowRefusal, TaxWindowRequest, TaxWriteEnd, WRITE_INTERVAL, WithdrawalRefusal,
    balance_cap, check_withdrawal,
};
use crate::social::clan::BoxKeeper;
use crate::world::event::runs::RunLedger;
use crate::world::event::schedule::week_start;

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
    /// The start of the last week the service asked to assign (Unix seconds); `None` = none since the boot.
    assigned_week: Option<i64>,
}

impl CastleTax {
    /// The share of `owner` of `castle`, first written a [`WRITE_INTERVAL`] after `now`.
    pub(super) fn new(castle: Option<TaxedCastle>, owner: Option<ClanId>, now: Instant) -> Self {
        Self {
            castle,
            ledger: TaxLedger::new(castle.and(owner)),
            write_at: lock_until(now, WRITE_INTERVAL),
            assigned_week: None,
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
        self.assign_tax_when_due().await;
    }

    /// At the first minute of a new week the share not yet assigned goes to the balance (K409 (7)); a week the
    /// database assigned already moves nothing. A failed assignment is asked again the next minute.
    async fn assign_tax_when_due(&mut self) {
        let Some(castle) = self.castle_tax.castle else {
            return;
        };
        let at = self.wall();
        let Some(week) = week_start(at.as_second(), self.deps.zone) else {
            return;
        };
        if self
            .castle_tax
            .assigned_week
            .is_some_and(|asked| asked >= week)
        {
            return;
        }
        let event_id = castle.key.event.0;
        match self
            .deps
            .runs
            .assign_tax(castle.key, week, castle.cap, at)
            .await
        {
            Ok(balance) => {
                self.castle_tax.assigned_week = Some(week);
                if let Some(balance) = balance {
                    tracing::info!(
                        event_id,
                        week_start = week,
                        balance = balance.0,
                        "the castle's weekly share of the tax is assigned"
                    );
                }
            }
            Err(error) => tracing::warn!(
                event_id,
                %error,
                "the castle's weekly share of the tax is not assigned"
            ),
        }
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

impl EventService {
    /// A request of the castle tax window (P11-104). Its row is read for every request, so the window shows what the
    /// database holds; nothing of it is kept in memory (K171: a read per opening of the window, and of its history
    /// page, a write per withdrawal). Any player with a clan socket asks, so the reads and the withdrawal run off the
    /// service's loop (review r2-tick-1, as the registration's look): the calendar and the operator's commands do not
    /// wait for the database. The database guards each withdrawal by itself (owner and balance in its `UPDATE`).
    pub(super) fn tax_window(&self, ask: TaxWindowAsk, reply: oneshot::Sender<TaxWindowAnswer>) {
        let window = TaxWindow {
            castle: self.castle_tax.castle,
            runs: Arc::clone(&self.deps.runs),
            boxes: self.deps.boxes.clone(),
            at: self.wall(),
        };
        tokio::spawn(async move {
            // The asker may be gone: nothing waits for the answer then.
            let _ = reply.send(window.answer(ask).await);
        });
    }
}

/// What a request of the castle tax window needs, away from the service.
struct TaxWindow {
    castle: Option<TaxedCastle>,
    runs: Arc<dyn RunLedger>,
    boxes: Option<Arc<dyn BoxKeeper>>,
    /// When the request came.
    at: Timestamp,
}

impl TaxWindow {
    async fn answer(self, ask: TaxWindowAsk) -> TaxWindowAnswer {
        let Some(castle) = self.castle else {
            return TaxWindowAnswer::unowned(ask.request);
        };
        let event_id = castle.key.event.0;
        let state = match self.runs.castle(castle.key).await {
            Ok(state) => state,
            Err(error) => {
                tracing::warn!(event_id, %error, "the castle's tax balance is not read");
                return TaxWindowAnswer {
                    owner: None,
                    balance: Gold(0),
                    refusal: Some(TaxWindowRefusal::Unavailable),
                    history: Vec::new(),
                };
            }
        };
        let (owner, balance) = state.map_or((None, Gold(0)), |state| (state.owner, state.balance));
        let shown = |balance: Gold, refusal: Option<TaxWindowRefusal>| TaxWindowAnswer {
            owner,
            balance,
            refusal,
            history: Vec::new(),
        };
        let gold = match ask.request {
            TaxWindowRequest::Stats => return shown(balance, None),
            TaxWindowRequest::History => {
                // K418 (1): the page lists the castle's movements; read with the row, kept nowhere (K171).
                return match self.runs.tax_history(castle.key, HISTORY_PAGE).await {
                    Ok(history) => TaxWindowAnswer {
                        history,
                        ..shown(balance, None)
                    },
                    Err(error) => {
                        tracing::warn!(event_id, %error, "the castle's tax history is not read");
                        shown(balance, Some(TaxWindowRefusal::Unavailable))
                    }
                };
            }
            TaxWindowRequest::Withdraw(gold) => gold,
        };
        let clan = match check_withdrawal(ask.who, owner, balance, gold) {
            Ok((clan, _)) => clan,
            Err(why) => return shown(balance, Some(TaxWindowRefusal::Withdrawal(why))),
        };
        match self
            .runs
            .withdraw_tax(castle.key, clan, ask.character, gold, self.at)
            .await
        {
            Ok(Some(left)) => {
                tracing::info!(
                    event_id,
                    clan_id = clan.0,
                    character_id = ask.character.0,
                    gold = gold.0,
                    balance = left.0,
                    "castle tax taken into the leader's box"
                );
                if let Some(boxes) = &self.boxes {
                    boxes.read_again(ask.character);
                }
                shown(left, None)
            }
            // Between the read and the write another withdrawal or a new owner came first.
            Ok(None) => shown(
                balance,
                Some(TaxWindowRefusal::Withdrawal(WithdrawalRefusal::Balance)),
            ),
            Err(error) => {
                tracing::warn!(
                    event_id,
                    character_id = ask.character.0,
                    gold = gold.0,
                    %error,
                    "castle tax withdrawal not written, or its outcome is not known"
                );
                shown(balance, Some(TaxWindowRefusal::Unavailable))
            }
        }
    }
}

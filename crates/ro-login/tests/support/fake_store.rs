//! A support ticket store in memory for the page tests of two test binaries (`api`, `panel`): the rules of
//! `ro_db::support_ticket` that the pages show (own account only, the limits through `check_limits`, a closed
//! ticket takes nothing), and what the GMs did. The Postgres store is `ro-db`'s test `support_ticket`.

#![allow(dead_code, reason = "shared by two test binaries, each uses a part")]

use std::sync::Mutex;

use jiff::{SignedDuration, Timestamp};
use ro_db::support_ticket::{
    TicketBody, TicketCategory, TicketError, TicketMessage, TicketStatus, TicketSummary,
    TicketView, check_limits,
};
use ro_login::support::{TicketFuture, TicketStore, TicketWriter};
use ro_util::{AccountId, CharacterId};

/// One stored ticket: its summary and its messages with their authors.
#[derive(Debug, Clone)]
pub struct Stored {
    pub summary: TicketSummary,
    pub messages: Vec<(AccountId, TicketMessage)>,
}

#[derive(Debug, Default)]
pub struct FakeTickets {
    pub tickets: Mutex<Vec<Stored>>,
    /// What the GMs did: GM, ticket, what.
    pub audit: Mutex<Vec<(AccountId, i64, &'static str)>>,
}

impl FakeTickets {
    /// A ticket of `account` written straight into the store; returns its number.
    pub fn insert(&self, account: AccountId, text: &str) -> i64 {
        let mut tickets = self.tickets.lock().unwrap();
        let id = i64::try_from(tickets.len()).unwrap() + 1;
        tickets.push(Stored {
            summary: summary(
                id,
                account,
                None,
                TicketCategory::Other,
                Timestamp::UNIX_EPOCH,
            ),
            messages: vec![(account, message(false, text, Timestamp::UNIX_EPOCH))],
        });
        id
    }

    /// The messages of ticket `id`: from a GM, text.
    pub fn messages(&self, id: i64) -> Vec<(bool, String)> {
        let tickets = self.tickets.lock().unwrap();
        let stored = tickets.iter().find(|t| t.summary.id == id).unwrap();
        stored
            .messages
            .iter()
            .map(|(_, m)| (m.from_gm, m.body.clone()))
            .collect()
    }

    pub fn status(&self, id: i64) -> TicketStatus {
        let tickets = self.tickets.lock().unwrap();
        tickets
            .iter()
            .find(|t| t.summary.id == id)
            .unwrap()
            .summary
            .status
    }

    pub fn count(&self) -> usize {
        self.tickets.lock().unwrap().len()
    }
}

fn summary(
    id: i64,
    account: AccountId,
    character: Option<CharacterId>,
    category: TicketCategory,
    at: Timestamp,
) -> TicketSummary {
    TicketSummary {
        id,
        account,
        account_name: format!("acc{}", account.0),
        character: character.map(|c| (c, "Hero".to_owned())),
        category,
        status: TicketStatus::Open,
        created_at: at,
        updated_at: at,
        closed_at: None,
        player_unread: false,
        gm_unread: true,
    }
}

fn message(from_gm: bool, body: &str, at: Timestamp) -> TicketMessage {
    TicketMessage {
        written_at: at,
        from_gm,
        body: body.to_owned(),
    }
}

fn view(stored: &Stored) -> TicketView {
    TicketView {
        summary: stored.summary.clone(),
        messages: stored.messages.iter().map(|(_, m)| m.clone()).collect(),
    }
}

impl FakeTickets {
    fn limits(
        &self,
        tickets: &[Stored],
        account: AccountId,
        at: Timestamp,
        opens: bool,
    ) -> Result<(), TicketError> {
        let open = tickets
            .iter()
            .filter(|t| t.summary.account == account && t.summary.status != TicketStatus::Closed)
            .count();
        let since = at - SignedDuration::from_hours(1);
        let written = tickets
            .iter()
            .flat_map(|t| t.messages.iter())
            .filter(|(author, m)| *author == account && !m.from_gm && m.written_at > since)
            .count();
        check_limits(
            i64::try_from(open).unwrap(),
            i64::try_from(written).unwrap(),
            opens,
        )
    }
}

impl TicketStore for FakeTickets {
    fn open(
        &self,
        writer: TicketWriter,
        category: TicketCategory,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, i64> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = self.limits(&tickets, writer.account, at, true).map(|()| {
            let id = i64::try_from(tickets.len()).unwrap() + 1;
            tickets.push(Stored {
                summary: summary(id, writer.account, Some(writer.character), category, at),
                messages: vec![(writer.account, message(false, body.as_str(), at))],
            });
            id
        });
        Box::pin(async move { answer })
    }

    fn own(&self, account: AccountId) -> TicketFuture<'_, Vec<TicketSummary>> {
        let tickets = self.tickets.lock().unwrap();
        let own = tickets
            .iter()
            .rev()
            .filter(|t| t.summary.account == account)
            .map(|t| t.summary.clone())
            .collect();
        Box::pin(async move { Ok(own) })
    }

    fn read_own(&self, account: AccountId, ticket: i64) -> TicketFuture<'_, TicketView> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = tickets
            .iter_mut()
            .find(|t| t.summary.id == ticket && t.summary.account == account)
            .map(|t| {
                t.summary.player_unread = false;
                view(t)
            })
            .ok_or(TicketError::NotFound);
        Box::pin(async move { answer })
    }

    fn reply(
        &self,
        account: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()> {
        let mut tickets = self.tickets.lock().unwrap();
        let limits = self.limits(&tickets, account, at, false);
        let answer = match tickets
            .iter_mut()
            .find(|t| t.summary.id == ticket && t.summary.account == account)
        {
            None => Err(TicketError::NotFound),
            Some(t) if t.summary.status == TicketStatus::Closed => Err(TicketError::Closed),
            Some(t) => limits.map(|()| {
                t.messages
                    .push((account, message(false, body.as_str(), at)));
                t.summary.status = TicketStatus::Open;
                t.summary.gm_unread = true;
                t.summary.updated_at = at;
            }),
        };
        Box::pin(async move { answer })
    }

    fn close_own(&self, account: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = match tickets
            .iter_mut()
            .find(|t| t.summary.id == ticket && t.summary.account == account)
        {
            None => Err(TicketError::NotFound),
            Some(t) if t.summary.status == TicketStatus::Closed => Err(TicketError::Closed),
            Some(t) => {
                t.summary.status = TicketStatus::Closed;
                t.summary.closed_at = Some(at);
                Ok(())
            }
        };
        Box::pin(async move { answer })
    }

    fn gm_list(
        &self,
        status: Option<TicketStatus>,
        _page: u16,
    ) -> TicketFuture<'_, (Vec<TicketSummary>, bool)> {
        let tickets = self.tickets.lock().unwrap();
        let listed = tickets
            .iter()
            .filter(|t| status.is_none_or(|s| s == t.summary.status))
            .map(|t| t.summary.clone())
            .collect();
        Box::pin(async move { Ok((listed, false)) })
    }

    fn gm_read(&self, ticket: i64) -> TicketFuture<'_, TicketView> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = tickets
            .iter_mut()
            .find(|t| t.summary.id == ticket)
            .map(|t| {
                t.summary.gm_unread = false;
                view(t)
            })
            .ok_or(TicketError::NotFound);
        Box::pin(async move { answer })
    }

    fn gm_answer(
        &self,
        gm: AccountId,
        ticket: i64,
        body: TicketBody,
        at: Timestamp,
    ) -> TicketFuture<'_, ()> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = match tickets.iter_mut().find(|t| t.summary.id == ticket) {
            None => Err(TicketError::NotFound),
            Some(t) if t.summary.status == TicketStatus::Closed => Err(TicketError::Closed),
            Some(t) => {
                t.messages.push((gm, message(true, body.as_str(), at)));
                t.summary.status = TicketStatus::Answered;
                t.summary.player_unread = true;
                self.audit.lock().unwrap().push((gm, ticket, "answered"));
                Ok(())
            }
        };
        Box::pin(async move { answer })
    }

    fn gm_close(&self, gm: AccountId, ticket: i64, at: Timestamp) -> TicketFuture<'_, ()> {
        let mut tickets = self.tickets.lock().unwrap();
        let answer = match tickets.iter_mut().find(|t| t.summary.id == ticket) {
            None => Err(TicketError::NotFound),
            Some(t) if t.summary.status == TicketStatus::Closed => Err(TicketError::Closed),
            Some(t) => {
                t.summary.status = TicketStatus::Closed;
                t.summary.closed_at = Some(at);
                t.summary.player_unread = true;
                self.audit.lock().unwrap().push((gm, ticket, "closed"));
                Ok(())
            }
        };
        Box::pin(async move { answer })
    }
}

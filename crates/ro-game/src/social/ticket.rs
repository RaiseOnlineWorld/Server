//! The one end of a payment ([`super`]): a [`Ticket`] goes with the payment through World, the instance
//! and the persistence writer, and tells its owner exactly once what became of it.
//!
//! A ticket that is dropped answers by itself. Until the writer has the record ([`Ticket::sent`]) nothing
//! can have been written, so it says "refused"; from then on it says "unknown". No path can forget to
//! answer, a panic included.

use tokio::sync::mpsc;

use super::{SocialCommitted, SocialRefusal};

/// The number of a payment, unique within its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestId(pub u64);

/// What became of a payment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentOutcome {
    /// Both sides are written.
    Committed(SocialCommitted),
    /// Nothing is written.
    Refused(SocialRefusal),
    /// The database may hold both sides or neither.
    Unknown,
}

/// The end of the payment `request`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentEnd {
    /// The payment.
    pub request: RequestId,
    /// What became of it.
    pub outcome: PaymentOutcome,
}

#[derive(Debug)]
struct Open {
    ends: mpsc::UnboundedSender<PaymentEnd>,
    request: RequestId,
    /// What a drop says.
    dropped: PaymentOutcome,
}

/// The duty to report the end of a payment (module documentation). The channel is unbounded, so that a
/// drop can use it; it holds at most one message per open payment.
#[derive(Debug)]
pub struct Ticket(Option<Open>);

impl Ticket {
    /// The ticket of the payment `request`, whose end goes to `ends`.
    pub fn new(request: RequestId, ends: mpsc::UnboundedSender<PaymentEnd>) -> Self {
        Self(Some(Open {
            ends,
            request,
            dropped: PaymentOutcome::Refused(SocialRefusal::Busy),
        }))
    }

    /// A ticket with a receiver of its own, for a service that waits for one payment.
    pub fn alone() -> (Self, mpsc::UnboundedReceiver<PaymentEnd>) {
        let (ends, end) = mpsc::unbounded_channel();
        (Self::new(RequestId(0), ends), end)
    }

    /// The record may be written from now on: a drop no longer means that nothing happened.
    pub fn sent(&mut self) {
        if let Some(open) = &mut self.0 {
            open.dropped = PaymentOutcome::Unknown;
        }
    }

    /// Reports the end.
    pub fn end(mut self, outcome: PaymentOutcome) {
        self.report(Some(outcome));
    }

    /// Reports that nothing was written.
    pub fn refuse(self, reason: SocialRefusal) {
        self.end(PaymentOutcome::Refused(reason));
    }

    fn report(&mut self, outcome: Option<PaymentOutcome>) {
        if let Some(open) = self.0.take() {
            // The owner may be gone (shutdown).
            let _ = open.ends.send(PaymentEnd {
                request: open.request,
                outcome: outcome.unwrap_or(open.dropped),
            });
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.report(None);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_ticket_says_whether_anything_can_be_written() {
        let (ticket, mut end) = Ticket::alone();
        drop(ticket);
        assert_eq!(
            end.try_recv().unwrap().outcome,
            PaymentOutcome::Refused(SocialRefusal::Busy)
        );

        let (mut ticket, mut end) = Ticket::alone();
        ticket.sent();
        drop(ticket);
        assert_eq!(end.try_recv().unwrap().outcome, PaymentOutcome::Unknown);
    }

    #[test]
    fn a_ticket_answers_once() {
        let (mut ticket, mut end) = Ticket::alone();
        ticket.sent();
        ticket.refuse(SocialRefusal::Database);
        assert_eq!(
            end.try_recv().unwrap(),
            PaymentEnd {
                request: RequestId(0),
                outcome: PaymentOutcome::Refused(SocialRefusal::Database),
            }
        );
        assert!(end.try_recv().is_err(), "nothing after the first answer");
    }
}

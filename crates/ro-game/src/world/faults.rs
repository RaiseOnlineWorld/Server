//! A fault of ours that touches a few players in every instance (Phase 8 Task 19, G-P8-54). The crowd of one
//! instance ([`crate::violation_policy::Crowd`]) does not see it, so the instances tell World who did what
//! forbidden thing, and World counts over the whole server. When it is a crowd, World raises the alert,
//! strikes the cause out of the ledgers it keeps, and tells every instance to stop the rules for it; when it
//! is over, that they work again.

use super::World;
use crate::instance::{InstanceId, InstanceInput};
use crate::violation_policy::{Crowd, CrowdSettings, Signature};
use ro_db::CharacterRepo;
use ro_util::AccountId;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// How often World looks whether a crowd is over.
const EXPIRE_EVERY: Duration = Duration::from_secs(60);

/// The count over the whole server.
#[derive(Debug)]
pub(super) struct Faults {
    crowd: Crowd,
    paused: BTreeSet<Signature>,
    expire_at: Option<Instant>,
}

impl Default for Faults {
    fn default() -> Self {
        Self {
            crowd: Crowd::new(CrowdSettings::SERVER),
            paused: BTreeSet::new(),
            expire_at: None,
        }
    }
}

fn tell(tx: &mpsc::Sender<InstanceInput>, cause: Signature, is_paused: bool) {
    let tx = tx.clone();
    tokio::spawn(async move {
        // A closed queue means the instance has ended.
        let _ = tx
            .send(InstanceInput::SharedFault { cause, is_paused })
            .await;
    });
}

impl<C: CharacterRepo + 'static> World<C> {
    /// `account`, in the instance `from`, did the forbidden thing `cause`.
    pub(super) fn on_cause(
        &mut self,
        from: InstanceId,
        cause: Signature,
        account: AccountId,
        now: Instant,
    ) {
        let online = self.in_game.len();
        if let Some(players) = self.faults.crowd.note(cause, account, online, now) {
            tracing::error!(
                ?cause,
                players,
                online,
                accounts = ?self.faults.crowd.accounts(&cause).map(|a| a.0).collect::<Vec<_>>(),
                "many players of the whole server do the same forbidden thing: most likely our fault; its rules stop"
            );
            self.faults.paused.insert(cause);
            self.ledgers.withdraw(&cause);
            for registered in self.registry.iter() {
                tell(&registered.handle.tx, cause, true);
            }
        } else if self.faults.paused.contains(&cause)
            && let Some(registered) = self.registry.get(from)
        {
            // It still judges: it did not hear, or it is a new channel.
            tell(&registered.handle.tx, cause, true);
        }
    }

    /// Ends the crowds that are over; asked before every message, works once a minute.
    pub(super) fn expire_faults(&mut self, now: Instant) {
        if self.faults.expire_at.is_some_and(|at| now < at) {
            return;
        }
        self.faults.expire_at = now.checked_add(EXPIRE_EVERY);
        for cause in self.faults.crowd.expire(now) {
            tracing::info!(?cause, "the rules for this violation work again everywhere");
            self.faults.paused.remove(&cause);
            for registered in self.registry.iter() {
                tell(&registered.handle.tx, cause, false);
            }
        }
    }
}

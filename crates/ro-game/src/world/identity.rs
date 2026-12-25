//! A GM's identity change in World (plan Phase 3 Task 32, K163, K165): the write of the character
//! repository runs outside World's loop, and World orders it with the zone admissions' loads of the
//! rows it changes (review m-A), so an admission never plays the identity the write replaced:
//! - a load that would start while a write of its account or its character is in flight waits for
//!   the write (the stage [`Stage::IdentityWait`]);
//! - a load already in flight when such a write starts may have read the old row: its answer is
//!   dropped and the row is read again once the write is over.
//!
//! The GM's order to apply the committed identity online (`gm::execute`) may therefore find the
//! character between instances: its next admission loads the committed row.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ro_db::{CharacterIdentity, CharacterRepo, IdentityChange, IdentityError};
use ro_util::{AccountId, CharacterId};
use tokio::sync::oneshot;

use super::{AdmissionId, Loaded, Stage, World, WorldError};

/// Where the answer of an identity change goes.
pub(super) type IdentityReply =
    oneshot::Sender<Result<Result<Vec<CharacterIdentity>, IdentityError>, WorldError>>;

/// What an identity write changes: a nation change the whole account, a class or race change one
/// character.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Subject {
    Account(AccountId),
    Character(CharacterId),
}

impl Subject {
    fn of(change: &IdentityChange) -> Self {
        match change {
            IdentityChange::Nation { account, .. } => Self::Account(*account),
            IdentityChange::Character { character, .. } => Self::Character(*character),
        }
    }

    fn touches(self, account: AccountId, character: CharacterId) -> bool {
        match self {
            Self::Account(a) => a == account,
            Self::Character(c) => c == character,
        }
    }
}

/// The identity writes of World and the loads they overlapped.
#[derive(Debug, Default)]
pub(super) struct IdentityWrites {
    /// The writes in flight per subject.
    in_flight: HashMap<Subject, u32>,
    /// The admissions whose load was in flight when a write of their row started: their answer is
    /// dropped and the row read again.
    stale: HashSet<(AccountId, AdmissionId)>,
}

impl IdentityWrites {
    /// Whether the load of `account`'s `character` must wait for an identity write in flight.
    pub(super) fn blocks(&self, account: AccountId, character: CharacterId) -> bool {
        self.in_flight
            .keys()
            .any(|subject| subject.touches(account, character))
    }

    /// The load of `admission` that runs now may have read rows another change replaced.
    pub(super) fn mark_stale(&mut self, account: AccountId, admission: AdmissionId) {
        self.stale.insert((account, admission));
    }

    /// Whether the answer of `account`'s load for `admission` is stale; it is forgotten either way.
    pub(super) fn take_stale(&mut self, account: AccountId, admission: AdmissionId) -> bool {
        self.stale.remove(&(account, admission))
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    /// `WorldHandle::change_identity`: the loads in flight of the rows it changes are marked stale
    /// and the write starts outside World's loop; its answer comes back as [`Loaded::Identity`].
    pub(super) fn change_identity(&mut self, change: IdentityChange, reply: IdentityReply) {
        let subject = Subject::of(&change);
        for (account, joining) in &self.joining {
            if joining.stage == Stage::Loading
                && subject.touches(*account, joining.ticket.character)
            {
                tracing::info!(
                    account_id = account.0,
                    "an identity change overlaps the account's join load; it will be read again"
                );
                self.identities.stale.insert((*account, joining.admission));
            }
        }
        let writes = self.identities.in_flight.entry(subject).or_default();
        *writes = writes.saturating_add(1);
        let repo = Arc::clone(&self.characters);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            let result = repo.change_identity(&change).await;
            // World is gone only at shutdown; the reply is dropped with the message.
            let _ = loads
                .send(Loaded::Identity {
                    change,
                    result,
                    reply,
                })
                .await;
        });
    }

    /// [`Loaded::Identity`]: World's view of the account's nation follows a committed nation
    /// change, the answer goes out, and the loads that waited for the write start.
    pub(super) fn finish_identity(
        &mut self,
        change: &IdentityChange,
        result: Result<Vec<CharacterIdentity>, IdentityError>,
        reply: IdentityReply,
    ) {
        if let (
            Ok(_),
            IdentityChange::Nation {
                account, nation, ..
            },
        ) = (&result, change)
            && let Some(facts) = self.player_facts.get_mut(account)
        {
            let other = facts.nation != *nation;
            let character = facts.character;
            facts.nation = *nation;
            if other {
                // A party holds one nation (Phase 5 Task 7).
                let now = self.clock.now();
                self.party_nation_changed(character, now);
            }
            self.announce_again(character);
        }
        let _ = reply.send(Ok(result));
        let subject = Subject::of(change);
        if let Some(writes) = self.identities.in_flight.get_mut(&subject) {
            *writes = writes.saturating_sub(1);
            if *writes == 0 {
                self.identities.in_flight.remove(&subject);
            }
        }
        let waiting: Vec<AccountId> = self
            .joining
            .iter()
            .filter(|(_, j)| j.stage == Stage::IdentityWait)
            .map(|(account, _)| *account)
            .collect();
        for account in waiting {
            // Starts the load, or keeps it waiting for another write in flight.
            self.start_join_load(account);
        }
    }

    /// A load's answer that an identity write made stale: the row is read again for the admission
    /// that still waits for it (after the write, [`Self::start_join_load`]).
    pub(super) fn reload_join(&mut self, account: AccountId, admission: AdmissionId) {
        if self
            .joining
            .get(&account)
            .is_some_and(|j| j.admission == admission && j.stage == Stage::Loading)
        {
            self.start_join_load(account);
        }
    }
}

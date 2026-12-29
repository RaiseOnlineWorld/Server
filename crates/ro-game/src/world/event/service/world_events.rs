//! The world events the service runs itself (K390 (3), `docs/phase-9/world-events-plan.md`): one state machine for
//! every channel, begun, advanced and ended here, whose status the instances are told (`instances.rs`).
//!
//! **Sevenfold.** The occurrence begins when its run starts, or again when it goes on after a restart: what fell
//! before the stop is not kept (`guessed`). The monument is an attackable pawn of the level (RE G5E-Q1); the instance
//! where it dies reports the hitter's clan and nation ([`WorldEvents::monument_fell`]). The machine that is over,
//! completed or cancelled because the monument stood too long, ends its run ([`WorldEvents::over`]).
//!
//! **The castle war** ([`war`]): the Phase 7 machine on the official rules.
//!
//! **The Five Clan crystal** ([`five_clan`]): the machine of [`crate::event::five_clan`] (K394).

use std::time::Duration;

use jiff::Timestamp;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_protocol::enums::ESevenFoldState;

use super::super::director::RunTicket;
use crate::event::castle_war::owner::CastleOwner;
use crate::event::sevenfold::{Owner, Sevenfold, SevenfoldView};

mod five_clan;
mod war;

const SECONDS_PER_MINUTE: u64 = 60;

/// The running Sevenfold.
#[derive(Debug, Clone)]
struct RunningSevenfold {
    ticket: RunTicket,
    machine: Sevenfold,
    owner_clan_name: String,
}

/// The world events that run now.
#[derive(Debug, Clone, Default)]
pub(super) struct WorldEvents {
    sevenfold: Option<RunningSevenfold>,
    war: Option<war::RunningWar>,
    five_clan: Option<five_clan::RunningFiveClan>,
}

impl WorldEvents {
    /// The run `ticket` of `definition` started, or goes on after a restart, at `now`; a castle war begins with the
    /// castle's `owner`. Another event changes nothing.
    pub(super) fn begin(
        &mut self,
        ticket: RunTicket,
        definition: &EventDefinition,
        owner: CastleOwner,
        now: Timestamp,
    ) {
        self.begin_war(ticket, definition, owner, now);
        self.begin_five_clan(ticket, definition, now);
        if let EventConfig::Sevenfold(config) = &definition.config {
            // The zone is open for what is left of the occurrence after the fall; without a length, until it ends.
            let open_for = definition
                .duration_minutes
                .map_or(Duration::MAX, |minutes| {
                    Duration::from_secs(u64::from(minutes).saturating_mul(SECONDS_PER_MINUTE))
                });
            self.sevenfold = Some(RunningSevenfold {
                ticket,
                machine: Sevenfold::begin(*config, open_for, now),
                owner_clan_name: String::new(),
            });
        }
    }

    /// The run `ticket` ended: its machine stops, and its last status is the one the instances keep until they
    /// are told the next occurrence.
    pub(super) fn end(&mut self, ticket: RunTicket) {
        self.end_war(ticket);
        self.end_five_clan(ticket);
        if let Some(running) = self
            .sevenfold
            .as_mut()
            .filter(|running| running.ticket == ticket)
        {
            running.machine.stop();
        }
    }

    /// The monument fell to `owner` (the clan named `owner_clan_name`) at `now`; `false` = no Sevenfold waits for it.
    pub(super) fn monument_fell(
        &mut self,
        owner: Owner,
        owner_clan_name: String,
        now: Timestamp,
    ) -> bool {
        let Some(running) = &mut self.sevenfold else {
            return false;
        };
        let fell = running.machine.monument_fell(owner, now);
        if fell {
            running.owner_clan_name = owner_clan_name;
        }
        fell
    }

    /// The run whose machine is over while the run still lasts, with whether it was completed (else cancelled);
    /// `None` = none.
    pub(super) fn over(&self) -> Option<(RunTicket, bool)> {
        self.sevenfold
            .as_ref()
            .filter(|running| running.machine.is_over())
            .map(|running| {
                let completed = running.machine.status().state == ESevenFoldState::Completed;
                (running.ticket, completed)
            })
    }

    /// Looks at the clock.
    pub(super) fn advance(&mut self, now: Timestamp) {
        self.advance_war(now);
        self.advance_five_clan(now);
        if let Some(running) = &mut self.sevenfold {
            running.machine.advance(now);
        }
    }

    /// What the clients are told of Sevenfold; `None` = no occurrence ran since the start of the server.
    pub(super) fn sevenfold(&self) -> Option<SevenfoldView> {
        self.sevenfold.as_ref().map(|running| SevenfoldView {
            status: running.machine.status(),
            owner_clan_name: running.owner_clan_name.clone(),
        })
    }
}

#[cfg(test)]
mod tests;

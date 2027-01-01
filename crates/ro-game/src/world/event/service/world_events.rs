//! The world events the service runs itself (K390 (3), `docs/phase-9/world-events-plan.md`): one state machine for
//! every channel, begun, advanced and ended here, whose status the instances are told (`instances.rs`).
//!
//! **Sevenfold.** The occurrence begins when its run starts, or again when it goes on after a restart: what fell
//! before the stop is not kept (`guessed`). The monument is an attackable pawn of the level (RE G5E-Q1); the instance
//! where it dies reports the hitter's clan and nation ([`WorldEvents::monument_fell`]). The machine that is over,
//! completed or cancelled because the monument stood too long, ends its run ([`WorldEvents::over`]). The instance of
//! its level asks for the place of every player there ([`WorldEvents::sevenfold_entry`], P11-098): the service counts
//! the players of each nation inside for the nation limit of PN 12.0.0, over every channel of the zone (`guessed`: the
//! official text does not say whether the limit counts a channel or the zone).
//!
//! **The castle war** ([`war`]): the Phase 7 machine on the official rules.
//!
//! **The Five Clan crystal** ([`five_clan`]): the machine of [`crate::event::five_clan`] (K394).

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use ro_content::Nation;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_protocol::enums::ESevenFoldState;
use ro_util::{CharacterId, ClanId, ZoneId};

use super::super::director::RunTicket;
use crate::event::castle_war::owner::CastleOwner;
use crate::event::sevenfold::{EntryRefusal, Owner, Sevenfold, SevenfoldView};

mod five_clan;
mod war;

const SECONDS_PER_MINUTE: u64 = 60;

/// The running Sevenfold.
#[derive(Debug, Clone)]
struct RunningSevenfold {
    ticket: RunTicket,
    machine: Sevenfold,
    owner_clan_name: String,
    /// The level of its zone (`event_definition.level_path`).
    level_path: Option<String>,
    /// Its zone (`event_definition.zone`): where the gate window's travel goes.
    zone: Option<ZoneId>,
    /// The players inside its zone, with their nations.
    inside: BTreeMap<CharacterId, Nation>,
}

impl RunningSevenfold {
    /// The players inside of `nation` and of the other one, `character` itself not counted.
    fn count(&self, character: CharacterId, nation: Nation) -> (u32, u32) {
        let (mut own, mut other) = (0_u32, 0_u32);
        for (who, of) in &self.inside {
            if *who == character {
                continue;
            }
            if *of == nation {
                own = own.saturating_add(1);
            } else {
                other = other.saturating_add(1);
            }
        }
        (own, other)
    }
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
                level_path: definition.level_path.clone(),
                zone: definition.zone,
                inside: BTreeMap::new(),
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

    /// The player `character` of `clan` and `nation` stands in the Sevenfold zone at `now`; `is_punished` = a Sevenfold
    /// punishment keeps it out (kind 29). Accepted, it counts as inside until [`Self::sevenfold_left`].
    ///
    /// # Errors
    /// [`EntryRefusal`]: the player must leave the zone; [`EntryRefusal::Closed`] without an occurrence.
    pub(super) fn sevenfold_entry(
        &mut self,
        character: CharacterId,
        clan: Option<ClanId>,
        nation: Nation,
        is_punished: bool,
        now: Timestamp,
    ) -> Result<(), EntryRefusal> {
        let running = self.sevenfold.as_mut().ok_or(EntryRefusal::Closed)?;
        running.machine.advance(now);
        let (own, other) = running.count(character, nation);
        running
            .machine
            .may_enter(clan, nation, own, other, is_punished)?;
        running.inside.insert(character, nation);
        Ok(())
    }

    /// The player `character` of `clan` and `nation` outside the Sevenfold zone asks the gate window's travel at `now`
    /// (BATCH18-G): the zone it goes to, if the doors let it in now as they would at its arrival. Nobody is counted
    /// inside by it: the place is taken on the arrival ([`Self::sevenfold_entry`]).
    ///
    /// # Errors
    /// [`EntryRefusal`]; [`EntryRefusal::Closed`] without an occurrence or a zone.
    pub(super) fn sevenfold_travel(
        &mut self,
        character: CharacterId,
        clan: Option<ClanId>,
        nation: Nation,
        is_punished: bool,
        now: Timestamp,
    ) -> Result<ZoneId, EntryRefusal> {
        let running = self.sevenfold.as_mut().ok_or(EntryRefusal::Closed)?;
        running.machine.advance(now);
        let (own, other) = running.count(character, nation);
        running
            .machine
            .may_enter(clan, nation, own, other, is_punished)?;
        running.zone.ok_or(EntryRefusal::Closed)
    }

    /// The player `character` left the Sevenfold zone.
    pub(super) fn sevenfold_left(&mut self, character: CharacterId) {
        if let Some(running) = &mut self.sevenfold {
            running.inside.remove(&character);
        }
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
            level_path: running.level_path.clone(),
        })
    }
}

#[cfg(test)]
mod tests;

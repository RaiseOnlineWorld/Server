//! The castle war the service runs itself (K390 (3), `docs/phase-9/world-events-plan.md`): the Phase 7 machine
//! ([`CastleWar`]) on the official rules. The war begins with its run, with the castle's owner; a player that enters
//! its zone asks for a seat ([`WorldEvents::war_entry`]); the clan that destroys the crystal holds it
//! ([`WorldEvents::crystal_destroyed`]); the machine that is over ends its run, and its winner owns the castle
//! ([`WorldEvents::war_over`]).

use std::collections::BTreeMap;
use std::time::Duration;

use jiff::Timestamp;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_util::{ClanId, EventId, ZoneId};

use super::super::super::director::RunTicket;
use super::{SECONDS_PER_MINUTE, WorldEvents};
use crate::event::castle_war::owner::CastleOwner;
use crate::event::castle_war::war::{CastleWar, CastleWarView, WarClan, WarEnd, WarRefusal};

/// The running castle war.
#[derive(Debug, Clone)]
pub(super) struct RunningWar {
    ticket: RunTicket,
    event: EventId,
    zone: Option<ZoneId>,
    /// The level it is fought on (K399 (1)).
    level_path: Option<String>,
    machine: CastleWar,
    /// The names of the clans that took part, for the status.
    names: BTreeMap<ClanId, String>,
}

fn minutes(minutes: Option<u32>) -> Duration {
    Duration::from_secs(u64::from(minutes.unwrap_or(0)).saturating_mul(SECONDS_PER_MINUTE))
}

impl WorldEvents {
    /// The run `ticket` of a castle war `definition` begins at `now` with the castle's `owner`: the preparation, then
    /// the fight of `duration_minutes` (official: 10 and 60 minutes).
    pub(super) fn begin_war(
        &mut self,
        ticket: RunTicket,
        definition: &EventDefinition,
        owner: CastleOwner,
        now: Timestamp,
    ) {
        let EventConfig::CastleWar(config) = &definition.config else {
            return;
        };
        let preparation = minutes(definition.preparation_minutes);
        let length = preparation.saturating_add(minutes(definition.duration_minutes));
        let alliance = owner.alliance.map(ClanId);
        let machine = CastleWar::begin(
            config.clone(),
            preparation,
            length,
            owner.clan.map(|clan| (clan, alliance)),
            now,
        );
        self.war = Some(RunningWar {
            ticket,
            event: definition.id,
            zone: definition.zone,
            level_path: definition.level_path.clone(),
            machine,
            names: BTreeMap::new(),
        });
    }

    /// A player of `clan` (named `clan_name`) enters the war's zone; `is_punished` = a punishment keeps it out.
    ///
    /// # Errors
    /// [`WarRefusal`]: the player must leave the zone. [`WarRefusal::Closed`] without a war.
    pub(in super::super) fn war_entry(
        &mut self,
        clan: Option<(WarClan, String)>,
        is_punished: bool,
        now: Timestamp,
    ) -> Result<(), WarRefusal> {
        let running = self.war.as_mut().ok_or(WarRefusal::Closed)?;
        running.machine.advance(now);
        let (clan, name) = match clan {
            Some((clan, name)) => (Some(clan), Some(name)),
            None => (None, None),
        };
        running.machine.enter(clan, is_punished)?;
        if let (Some(clan), Some(name)) = (clan, name) {
            running.names.insert(clan.id, name);
        }
        Ok(())
    }

    /// The clans the running war took no part of any more since the last call (the owner's players brought another
    /// alliance than the stored one: [`CastleWar::take_put_out`]); their players leave its zone. Empty without a war.
    pub(in super::super) fn war_put_out(&mut self) -> Vec<ClanId> {
        self.war
            .as_mut()
            .map(|running| running.machine.take_put_out())
            .unwrap_or_default()
    }

    /// Whether a castle war runs: one began and is not over (a war that is over keeps its last status).
    pub(in super::super) fn war_runs(&self) -> bool {
        self.war
            .as_ref()
            .is_some_and(|running| running.machine.end().is_none())
    }

    /// `clan` was disbanded (K425 (b)): when it owns the castle of the running war, the castle is free and the clans
    /// of its side outside the ranking take no part any more ([`CastleWar::owner_disbanded`], K424 (5)); whether it
    /// did. The put-out clans wait for [`Self::war_put_out`]. A war that is over changes no more.
    pub(in super::super) fn war_owner_disbanded(&mut self, clan: ClanId) -> bool {
        let Some(running) = self.war.as_mut().filter(|running| {
            running.machine.end().is_none() && running.machine.owner() == Some(clan)
        }) else {
            return false;
        };
        running.machine.owner_disbanded();
        true
    }

    /// A player of `clan` left the war's zone.
    pub(in super::super) fn war_left(&mut self, clan: ClanId) {
        if let Some(running) = &mut self.war {
            running.machine.leave(clan);
        }
    }

    /// A player of `clan` destroyed the crystal at `now`; whether the holder changed.
    pub(in super::super) fn crystal_destroyed(&mut self, clan: ClanId, now: Timestamp) -> bool {
        self.war
            .as_mut()
            .is_some_and(|running| running.machine.captured(clan, now))
    }

    /// The war's status for the clients; `None` = no war ran since the start of the server.
    pub(in super::super) fn castle_war(&self) -> Option<CastleWarView> {
        self.war.as_ref().map(|running| {
            let status = running.machine.status();
            CastleWarView {
                owner_clan_name: status
                    .holder
                    .and_then(|clan| running.names.get(&clan).cloned())
                    .unwrap_or_default(),
                status,
                zone: running.zone,
                level_path: running.level_path.clone(),
                holder_alliance: running.machine.holder_alliance(),
            }
        })
    }

    /// The clan that leads the alliance of `clan` in the running war, as its players said (PN 12.0.0: the owner and
    /// its allied clan defend the castle, so a new owner keeps its ally); `None` = it has no ally, or no war runs.
    pub(in super::super) fn war_alliance_of(&self, clan: ClanId) -> Option<ClanId> {
        self.war
            .as_ref()
            .and_then(|running| running.machine.alliance_of(clan))
    }

    /// The run whose war is over while the run lasts, with its event, zone and end; `None` = none.
    pub(in super::super) fn war_over(
        &self,
    ) -> Option<(RunTicket, EventId, Option<ZoneId>, WarEnd)> {
        self.war.as_ref().and_then(|running| {
            running
                .machine
                .end()
                .map(|end| (running.ticket, running.event, running.zone, end))
        })
    }

    /// The run `ticket` ended. A war it cut short (an operator stopped it, or the server stops) is forgotten and the
    /// owner stays; a war that is over keeps its last status for the clients.
    pub(super) fn end_war(&mut self, ticket: RunTicket) {
        let is_cut = self
            .war
            .as_ref()
            .is_some_and(|running| running.ticket == ticket && running.machine.end().is_none());
        if is_cut {
            self.war = None;
        }
    }

    /// Looks at the clock.
    pub(super) fn advance_war(&mut self, now: Timestamp) {
        if let Some(running) = &mut self.war {
            running.machine.advance(now);
        }
    }
}

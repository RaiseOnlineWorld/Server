//! The Five Clan crystal the service runs itself (K394, `docs/phase-9/world-events-plan.md`): the machine of
//! [`crate::event::five_clan`]. The fight begins with its run; a player that enters its zone asks for its clan's base
//! ([`WorldEvents::five_clan_entry`]); the instance where a crystal dies names its base
//! ([`WorldEvents::five_clan_crystal`]); the machine that is over ends its run ([`WorldEvents::five_clan_over`]).

use std::time::Duration;

use jiff::Timestamp;
use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_util::{CharacterId, ClanId, EventId, ZoneId};

use super::super::super::director::RunTicket;
use super::{SECONDS_PER_MINUTE, WorldEvents};
use crate::event::five_clan::{
    BossStage, CrystalFall, DeathCount, FiveClan, FiveClanEnd, FiveClanEntrant, FiveClanRefusal,
    FiveClanView,
};

/// The running Five Clan crystal.
#[derive(Debug, Clone)]
pub(super) struct RunningFiveClan {
    ticket: RunTicket,
    event: EventId,
    zone: Option<ZoneId>,
    machine: FiveClan,
}

fn minutes(minutes: Option<u32>) -> Duration {
    Duration::from_secs(u64::from(minutes.unwrap_or(0)).saturating_mul(SECONDS_PER_MINUTE))
}

impl WorldEvents {
    /// The run `ticket` of a Five Clan `definition` begins at `now`: the map opens, the boss appears after the shortest
    /// of its delays until [`Self::draw_five_clan_boss`] draws its moment (F20957: 5 to 7 minutes), and the run lasts
    /// its `duration_minutes`. A boss slain in the fight before stays slain (PN 10.0.4). Another event changes nothing.
    pub(super) fn begin_five_clan(
        &mut self,
        ticket: RunTicket,
        definition: &EventDefinition,
        now: Timestamp,
    ) {
        let EventConfig::FiveClan(config) = &definition.config else {
            return;
        };
        let [shortest, longest] = config.boss_delay_seconds;
        let preparation = Duration::from_secs(u64::from(shortest.min(longest)));
        let length = minutes(definition.duration_minutes);
        let slain = self
            .five_clan
            .as_ref()
            .and_then(|running| running.machine.boss_slain_at());
        self.five_clan = Some(RunningFiveClan {
            ticket,
            event: definition.id,
            zone: definition.zone,
            machine: FiveClan::begin(config.clone(), preparation, length, now).after_slain(slain),
        });
    }

    /// Draws when the boss of the Five Clan run `ticket` appears (F20957: between 5 and 7 minutes after the map
    /// opens; the even draw is `guessed`). Another run changes nothing.
    pub(in super::super) fn draw_five_clan_boss(
        &mut self,
        ticket: RunTicket,
        rng: &mut impl rand::Rng,
    ) {
        if let Some(running) = self
            .five_clan
            .as_mut()
            .filter(|running| running.ticket == ticket)
        {
            running.machine.draw_boss_delay(rng);
        }
    }

    /// The player `character` of `clan` enters the fight's zone at `now`; `is_punished` = a punishment keeps it out. `Ok`
    /// is its clan's base.
    ///
    /// # Errors
    /// [`FiveClanRefusal`]: the player must leave the zone. [`FiveClanRefusal::Closed`] without a fight.
    pub(in super::super) fn five_clan_entry(
        &mut self,
        character: CharacterId,
        clan: Option<FiveClanEntrant>,
        is_punished: bool,
        now: Timestamp,
    ) -> Result<u8, FiveClanRefusal> {
        let running = self.five_clan.as_mut().ok_or(FiveClanRefusal::Closed)?;
        running.machine.enter(character, clan, is_punished, now)
    }

    /// The player `character` died on the fight's map at `now`; `None` = no fight runs.
    pub(in super::super) fn five_clan_death(
        &mut self,
        character: CharacterId,
        now: Timestamp,
    ) -> Option<DeathCount> {
        self.five_clan
            .as_mut()
            .and_then(|running| running.machine.died(character, now))
    }

    /// The boss has `percent` of its health at `now`; `None` = no stage is reached by it.
    pub(in super::super) fn five_clan_boss(
        &mut self,
        percent: u8,
        now: Timestamp,
    ) -> Option<BossStage> {
        self.five_clan
            .as_mut()
            .and_then(|running| running.machine.boss_health(percent, now))
    }

    /// The boss died to a player of `clan` at `now`; whether a fight took it.
    pub(in super::super) fn five_clan_boss_died(
        &mut self,
        clan: Option<ClanId>,
        now: Timestamp,
    ) -> bool {
        self.five_clan
            .as_mut()
            .is_some_and(|running| running.machine.boss_died(clan, now))
    }

    /// A player of `clan` left the fight's zone.
    pub(in super::super) fn five_clan_left(&mut self, clan: ClanId) {
        if let Some(running) = &mut self.five_clan {
            running.machine.leave(clan);
        }
    }

    /// The crystal of `base` was destroyed at `now`; `None` = nothing changes.
    pub(in super::super) fn five_clan_crystal(
        &mut self,
        base: u8,
        now: Timestamp,
    ) -> Option<CrystalFall> {
        self.five_clan
            .as_mut()
            .and_then(|running| running.machine.crystal_destroyed(base, now))
    }

    /// What the instances need at `now`; `None` = no fight ran since the start of the server.
    pub(in super::super) fn five_clan(&self, now: Timestamp) -> Option<FiveClanView> {
        self.five_clan
            .as_ref()
            .map(|running| running.machine.view(running.zone, now))
    }

    /// The run whose fight is over while the run lasts, with its event and end; `None` = none.
    pub(in super::super) fn five_clan_over(&self) -> Option<(RunTicket, EventId, FiveClanEnd)> {
        self.five_clan.as_ref().and_then(|running| {
            running
                .machine
                .end()
                .map(|end| (running.ticket, running.event, end))
        })
    }

    /// The run `ticket` ended. A fight it cut short (an operator stopped it, or the server stops) is forgotten; a fight
    /// that is over keeps its last view.
    pub(super) fn end_five_clan(&mut self, ticket: RunTicket) {
        let is_cut = self
            .five_clan
            .as_ref()
            .is_some_and(|running| running.ticket == ticket && running.machine.end().is_none());
        if is_cut {
            self.five_clan = None;
        }
    }

    /// Looks at the clock.
    pub(super) fn advance_five_clan(&mut self, now: Timestamp) {
        if let Some(running) = &mut self.five_clan {
            running.machine.advance(now);
        }
    }
}

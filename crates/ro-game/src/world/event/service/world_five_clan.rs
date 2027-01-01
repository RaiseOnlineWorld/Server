//! Titan's Arena, the Five Clan crystal, on the service's side (K394 and the official rules,
//! `docs/phase-9/world-events-plan.md`): who may stay in its zone, whose crystal fell, the deaths, the boss's stages,
//! and the end of its run. The machine is the director's ([`super::WorldEvents`]). The reward is the boss's drops,
//! which the instance's loot gives as for every monster.

use ro_util::CharacterId;

use super::super::director::EndCause;
use super::EventService;
use super::instances::{event, send};
use crate::event::five_clan::{BossStage, FiveClanEnd, FiveClanEntrant};
use crate::event::message::EventInput;
use crate::instance::InstanceId;

impl EventService {
    /// A fight that is over ends its run: completed with the clan that killed the boss (named in the log), or when the
    /// time was up; cancelled when no clan came.
    pub(super) async fn end_five_clan_when_over(&mut self) {
        let Some((ticket, five_clan_event, end)) = self.world_events.five_clan_over() else {
            return;
        };
        if !self.live.contains_key(&ticket) {
            return;
        }
        let cause = match end {
            FiveClanEnd::Cancelled => EndCause::Cancelled,
            FiveClanEnd::Decided(winner) => {
                tracing::info!(
                    event_id = five_clan_event.0,
                    clan_id = winner.map(|clan| clan.0),
                    "the five clan fight is decided"
                );
                EndCause::Completed
            }
        };
        let actions = self.director.stop(ticket, cause);
        self.carry_out(actions).await;
    }

    /// A player of `instance` entered the fight's zone: a refusal puts it out.
    pub(super) async fn five_clan_entry(
        &mut self,
        character: CharacterId,
        instance: InstanceId,
        clan: Option<FiveClanEntrant>,
        is_punished: bool,
    ) {
        let now = self.wall();
        let Err(refusal) = self
            .world_events
            .five_clan_entry(character, clan, is_punished, now)
        else {
            return;
        };
        tracing::info!(character_id = character.0, %refusal, "put out of the five clan fight");
        self.put_out_of_five_clan(character, instance).await;
    }

    /// Sends `character` of `instance` out of the fight's zone.
    async fn put_out_of_five_clan(&mut self, character: CharacterId, instance: InstanceId) {
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        if let Some(place) = places.iter().find(|place| place.handle.id == instance) {
            send(&place.handle, event(EventInput::PutOut { character })).await;
        }
    }

    /// A player of `instance` died on the fight's map: it is counted; with death rights set (the official rules have
    /// none since forum thread 20957) the last one puts it out for the hours of the rule.
    pub(super) async fn five_clan_death(&mut self, character: CharacterId, instance: InstanceId) {
        let now = self.wall();
        let Some(count) = self.world_events.five_clan_death(character, now) else {
            return;
        };
        if count.is_out {
            tracing::info!(
                character_id = character.0,
                deaths = count.deaths,
                "out of the five clan fight: no death right left"
            );
            self.put_out_of_five_clan(character, instance).await;
        }
    }

    /// The boss's health fell to `percent`: a stage it reaches closes the entry or leaves one clan; the clans that are
    /// out leave by the next status the instances are told.
    pub(super) fn five_clan_boss(&mut self, percent: u8) {
        let now = self.wall();
        match self.world_events.five_clan_boss(percent, now) {
            Some(BossStage::Closed) => tracing::info!(percent, "the titan's arena is closed"),
            Some(BossStage::LastClan(clan)) => {
                tracing::info!(
                    percent,
                    clan_id = clan.0,
                    "one clan stays in the titan's arena"
                );
            }
            None => {}
        }
    }

    /// The crystal of `base` was destroyed: every instance kills the players of its clan in the fight's zone. A clan that
    /// is out now leaves the zone by the next status the instances are told.
    pub(super) async fn five_clan_crystal(&mut self, base: u8) {
        let now = self.wall();
        let Some(fall) = self.world_events.five_clan_crystal(base, now) else {
            return;
        };
        tracing::info!(
            clan_id = fall.clan.0,
            losses = fall.losses,
            is_out = fall.is_out,
            "a five clan crystal fell"
        );
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        for place in &places {
            send(
                &place.handle,
                event(EventInput::FiveClanFall { clan: fall.clan }),
            )
            .await;
        }
    }
}

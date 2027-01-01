//! Sevenfold on the service's side (P11-098, punishment kind 29): who may stay in its zone. The machine and the count of
//! each nation inside are the director's ([`super::WorldEvents::sevenfold_entry`]); the instance of the zone's level asks
//! for the place of every player there (`instance/event/sevenfold_entry.rs`). The gate window's travel asks the same doors
//! before the player goes (`instance/event/sevenfold_travel.rs`, BATCH18-G).

use ro_content::Nation;
use ro_util::{CharacterId, ClanId};

use super::EventService;
use super::instances::{event, send};
use crate::event::message::EventInput;
use crate::instance::InstanceId;

impl EventService {
    /// A player of `instance` stands in the Sevenfold zone: a refusal puts it out.
    pub(super) async fn sevenfold_entry(
        &mut self,
        character: CharacterId,
        instance: InstanceId,
        clan: Option<ClanId>,
        nation: Nation,
        is_punished: bool,
    ) {
        let now = self.wall();
        let Err(refusal) =
            self.world_events
                .sevenfold_entry(character, clan, nation, is_punished, now)
        else {
            return;
        };
        tracing::info!(character_id = character.0, ?refusal, "put out of sevenfold");
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        if let Some(place) = places.iter().find(|place| place.handle.id == instance) {
            send(&place.handle, event(EventInput::PutOut { character })).await;
        }
    }

    /// A player of `instance` asks the Sevenfold gate window's travel (BATCH18-G): it goes into the zone if the doors
    /// let it in now, else it is told why.
    pub(super) async fn sevenfold_travel(
        &mut self,
        character: CharacterId,
        instance: InstanceId,
        clan: Option<ClanId>,
        nation: Nation,
        is_punished: bool,
    ) {
        let now = self.wall();
        let answer =
            match self
                .world_events
                .sevenfold_travel(character, clan, nation, is_punished, now)
            {
                Ok(zone) => EventInput::SevenfoldGo { character, zone },
                Err(refusal) => {
                    tracing::debug!(
                        character_id = character.0,
                        ?refusal,
                        "sevenfold travel refused"
                    );
                    EventInput::SevenfoldRefused { character, refusal }
                }
            };
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        if let Some(place) = places.iter().find(|place| place.handle.id == instance) {
            send(&place.handle, event(answer)).await;
        }
    }
}

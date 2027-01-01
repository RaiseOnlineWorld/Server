//! The castle war's side of the service (K390 (3), `docs/phase-9/world-events-plan.md`): who may stay in its zone,
//! who holds the crystal, and the owner written at its end. The machine is the director's ([`super::WorldEvents`]).

use ro_db::{EventStateKey, OwnerChange};
use ro_protocol::enums::ECastleDefenseWarStatement;
use ro_util::{CharacterId, ClanId, EventId, ZoneId};

use super::super::director::EndCause;
use super::super::keeper::retried;
use super::instances::{event, send};
use super::{EventService, WHOLE_ZONE};
use crate::event::castle_war::owner::CastleOwner;
use crate::event::castle_war::war::{WarClan, WarEnd};
use crate::event::message::EventInput;
use crate::instance::InstanceId;

/// The next clan the clans' owner tells as disbanded; never ends while nobody tells any.
pub(super) async fn heard_disband(
    disbands: &mut Option<tokio::sync::mpsc::UnboundedReceiver<ClanId>>,
) -> Option<ClanId> {
    match disbands {
        Some(disbands) => disbands.recv().await,
        None => std::future::pending().await,
    }
}

impl EventService {
    /// `clan` was disbanded (K425 (b)): when it owns the castle of the running war, the castle is free and the clans of
    /// its side outside the ranking are put out ([`CastleWar::owner_disbanded`], K424 (5)), as when an alliance
    /// changes. A castle nobody destroys in that war stays without an owner at its end ([`Self::end_war_when_over`]).
    ///
    /// [`CastleWar::owner_disbanded`]: crate::event::castle_war::war::CastleWar::owner_disbanded
    ///
    /// Outside a war (K426) the castle of a disbanded owner has no owner until the next war: its row is written without
    /// one, as the end of a war writes its winner ([`Self::write_owner`]), and its share of the tax goes to nobody.
    pub(super) async fn clan_disbanded(&mut self, clan: ClanId) {
        if self.world_events.war_owner_disbanded(clan) {
            tracing::info!(
                clan_id = clan.0,
                "the castle's owner was disbanded during the war: the castle is free"
            );
            self.put_out_clans().await;
            return;
        }
        if self.castle.clan != Some(clan) || self.world_events.war_runs() {
            return;
        }
        let Some((war_event, zone)) = self.castle_row else {
            tracing::warn!(
                clan_id = clan.0,
                "the disbanded owner's castle has no known row: the owner stays"
            );
            return;
        };
        tracing::info!(
            clan_id = clan.0,
            "the castle's owner was disbanded: the castle has no owner until the next war"
        );
        self.write_owner(war_event, zone, None).await;
    }

    /// A war that is over ends its run; its winner owns the castle, written before the run ends.
    pub(super) async fn end_war_when_over(&mut self) {
        let Some((ticket, war_event, zone, end)) = self.world_events.war_over() else {
            return;
        };
        if !self.live.contains_key(&ticket) {
            return;
        }
        let cause = match end {
            WarEnd::Cancelled => EndCause::Cancelled,
            WarEnd::Decided(winner) => {
                self.write_owner(war_event, zone, winner).await;
                EndCause::Completed
            }
        };
        let actions = self.director.stop(ticket, cause);
        self.carry_out(actions).await;
    }

    /// The castle of `war_event` belongs to `winner` now, with the alliance its players brought into the war (PN
    /// 12.0.0: the owner and its allied clan defend the castle; before, the ally was lost with the war's end).
    async fn write_owner(
        &mut self,
        war_event: EventId,
        zone: Option<ZoneId>,
        winner: Option<ClanId>,
    ) {
        if winner == self.castle.clan {
            return;
        }
        let key = EventStateKey {
            event: war_event,
            zone,
            channel_number: WHOLE_ZONE,
        };
        let alliance = winner
            .and_then(|clan| self.world_events.war_alliance_of(clan))
            .map(|leader| leader.0);
        let change = OwnerChange {
            from: self.castle.clan,
            to: winner,
            alliance,
        };
        let finished = i16::from(u8::from(ECastleDefenseWarStatement::Finished));
        let at = self.wall();
        let runs = std::sync::Arc::clone(&self.deps.runs);
        let written = retried("owner of the castle", || {
            runs.change_owner(key, finished, &change, at)
        })
        .await;
        match written {
            Some(true) => {
                tracing::info!(
                    event_id = war_event.0,
                    clan_id = winner.map(|clan| clan.0),
                    "the castle has a new owner"
                );
                self.castle = CastleOwner {
                    clan: winner,
                    alliance,
                };
                self.castle_row = Some((war_event, zone));
                // From now on the winner gets the share of the tax (Task 23b, P9-491).
                self.tax_owner_changed(war_event, key, winner);
            }
            Some(false) => {
                tracing::warn!(
                    event_id = war_event.0,
                    "the castle's owner changed meanwhile: not written"
                );
            }
            None => {}
        }
    }

    /// A player of `instance` entered the war's zone: a refusal puts it out.
    pub(super) async fn war_entry(
        &mut self,
        character: CharacterId,
        instance: InstanceId,
        clan: Option<(WarClan, String)>,
        is_punished: bool,
    ) {
        let now = self.wall();
        let Err(refusal) = self.world_events.war_entry(clan, is_punished, now) else {
            self.put_out_clans().await;
            return;
        };
        tracing::info!(character_id = character.0, %refusal, "put out of the castle war");
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        if let Some(place) = places.iter().find(|place| place.handle.id == instance) {
            send(&place.handle, event(EventInput::PutOut { character })).await;
        }
    }

    /// The clans the war took no part of any more (an owner's player brought another alliance than the stored one, or
    /// the owner's clan was disbanded): every instance sends their players out of its zone.
    async fn put_out_clans(&mut self) {
        let clans = self.world_events.war_put_out();
        if clans.is_empty() {
            return;
        }
        tracing::info!(
            clans = ?clans,
            "former allies outside the ranking put out of the castle war"
        );
        let Ok(places) = self.deps.world.places().await else {
            return;
        };
        for place in &places {
            send(
                &place.handle,
                event(EventInput::PutOutClans {
                    clans: clans.clone(),
                }),
            )
            .await;
        }
    }
}

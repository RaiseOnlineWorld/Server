//! The Sevenfold gate window's travel (BATCH18-G; RE 15cb255dc, `docs/phase-11/re-p11-batch18e-sevenfold-gate-travel.md`).
//! The clan socket's `event-action` `travel_request` names no gate and no slot; it reaches the player's instance
//! ([`EventInput::SevenfoldTravel`](crate::event::message::EventInput::SevenfoldTravel)), which asks the director with
//! the player's clan, nation and Sevenfold punishment ([`EventReport::SevenfoldTravel`]). Let in, the player goes to
//! the arrival points of its nation in the Sevenfold zone's default level by a zone change as a gate's (the holds, a
//! teleport punishment, the jail and a room keep it back as at a gate); kept out, it reads a line of the system channel.
//! On its arrival it asks for its place as every player there does (`sevenfold_entry.rs`).
//!
//! Where the gate actor stands is not known (`docs/phase-7/re-questions-blueprint.md` S1), so the request is taken
//! wherever the player stands (`guessed`); the client sends it at most once a second, and so does the server take it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_util::{CharacterId, Gold, ZoneId};
use tokio::sync::oneshot;

use super::super::Instance;
use crate::event::message::EventReport;
use crate::event::sevenfold::{EntryRefusal, GateInfo, gate_info};
use crate::moderation::punishment::Forbidden;
use crate::unit::UnitRef;

/// The shortest time between two travel requests of one player: the window's own limit (RE: at most once a second).
pub(super) const TRAVEL_INTERVAL: Duration = Duration::from_secs(1);

impl Instance {
    /// Apply of a travel request of `character`: asks the director, unless the player is not here, is in a room or on
    /// the Sevenfold level already, or asked less than [`TRAVEL_INTERVAL`] ago.
    pub(super) fn sevenfold_travel_asked(&mut self, character: CharacterId) {
        let now = self.tick_at;
        self.events
            .travel_asked
            .retain(|_, at| now.saturating_duration_since(*at) < TRAVEL_INTERVAL);
        if self.events.travel_asked.contains_key(&character) {
            tracing::debug!(
                character_id = character.0,
                "sevenfold travel asked too soon: dropped"
            );
            return;
        }
        let Some(placed) = self
            .player_id(character)
            .and_then(|id| self.players.get(id))
        else {
            return;
        };
        if placed.player.room.is_some() || self.sevenfold_guards_here() {
            tracing::debug!(
                character_id = character.0,
                "sevenfold travel asked from a room or from inside: dropped"
            );
            return;
        }
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        let report = EventReport::SevenfoldTravel {
            character,
            instance: self.id,
            clan: placed.player.clan.as_ref().map(|tag| tag.id),
            nation: placed.player.nation,
            is_punished: placed.player.punishments.forbids(Forbidden::Sevenfold, at),
        };
        self.events.travel_asked.insert(character, now);
        if let Some(service) = &self.events.service {
            service.send(report);
        }
    }

    /// Apply of the director's yes: `character` goes to its nation's arrival in the Sevenfold zone `zone`.
    pub(super) fn sevenfold_go(&mut self, character: CharacterId, zone: ZoneId, now: Instant) {
        let Some(id) = self.player_id(character) else {
            return;
        };
        let Some(nation) = self.players.get(id).map(|placed| placed.player.nation) else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let points = content
            .zones
            .default_level(zone)
            .map(|level| {
                crate::teleport::floor::landing_disks(
                    content.zones.town_points(&level.level_path, nation),
                    &content,
                )
            })
            .unwrap_or_default();
        if points.is_empty() {
            tracing::warn!(
                zone_id = zone.0,
                "no arrival point of the nation in the Sevenfold zone"
            );
            self.sevenfold_refused(character, EntryRefusal::Closed);
            return;
        }
        // A wish of the player's, as a gate's: the holds and a teleport punishment keep it back.
        self.start_transfer(UnitRef::Player(id), zone, &points, now, (Gold(0), false));
    }

    /// Apply of the gate window's question (`get_info`, RE 9ec40555f): the holder and the doors of the Sevenfold event,
    /// from the status the director told last. The event is the one whose level that status names, else the first
    /// Sevenfold event of the content; without one there is no answer.
    pub(super) fn sevenfold_info(&self, reply: oneshot::Sender<GateInfo>) {
        let view = self.zone.as_ref().and_then(|zone| zone.sevenfold.as_ref());
        let level = view.and_then(|view| view.level_path.as_deref());
        let events = &self.session.content.events;
        let sevenfold = |definition: &&EventDefinition| match &definition.config {
            EventConfig::Sevenfold(config) => Some(*config),
            _ => None,
        };
        let chosen = events
            .definitions()
            .filter(|definition| sevenfold(definition).is_some())
            .find(|definition| level.is_some() && definition.level_path.as_deref() == level)
            .or_else(|| {
                events
                    .definitions()
                    .find(|definition| sevenfold(definition).is_some())
            });
        let Some((definition, config)) =
            chosen.and_then(|definition| Some((definition, sevenfold(&definition)?)))
        else {
            return;
        };
        // The window may be gone.
        let _ = reply.send(gate_info(view, &config, definition.duration_minutes));
    }

    /// Apply of the director's no: `character` reads why on the system channel.
    pub(super) fn sevenfold_refused(&mut self, character: CharacterId, refusal: EntryRefusal) {
        if let Some(id) = self.player_id(character) {
            self.service_line(id, refusal.text(), false);
        }
    }
}

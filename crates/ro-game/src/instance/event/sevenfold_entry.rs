//! Who stands in the Sevenfold zone (P11-098, punishment kind 29; the doors of PN 11.0.0, PN 12.0.0 and PN 15.0.0 in
//! [`crate::event::sevenfold`]). While the occurrence runs on this instance's level ([`SevenfoldView::guards`]), every
//! player here asks the director for its place once its clan is known, with its clan, its nation and whether a
//! Sevenfold punishment keeps it out; the director counts the nations inside and puts out a refused player
//! ([`crate::event::message::EventReport::SevenfoldEntry`]). A player with a place that leaves the instance frees it.
//! This mirrors the castle war's seats (`world.rs`); a player gets into the zone by the gate window's `travel_request`
//! on the clan socket (`sevenfold_travel.rs`, BATCH18-G) or a GM's order.
//!
//! [`SevenfoldView::guards`]: crate::event::sevenfold::SevenfoldView::guards

use ro_util::CharacterId;

use super::super::Instance;
use crate::event::message::EventReport;
use crate::moderation::punishment::Forbidden;
use crate::unit::PlayerId;

impl Instance {
    /// Whether the Sevenfold occurrence the director last told runs on this instance's level.
    pub(super) fn sevenfold_guards_here(&self) -> bool {
        let Some(zone) = &self.zone else {
            return false;
        };
        zone.sevenfold
            .as_ref()
            .is_some_and(|view| view.guards(&zone.level_path))
    }

    /// Player `id` in the zone of a running Sevenfold asks for its place once, when its clan is known (a clan member
    /// would else be refused the clan's minutes). Elsewhere nothing happens.
    pub(in crate::instance) fn enter_sevenfold(&mut self, id: PlayerId) {
        if !self.sevenfold_guards_here() {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if !placed.social.knows_clan() || self.events.sevenfold_seats.contains(&character) {
            return;
        }
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        let report = EventReport::SevenfoldEntry {
            character,
            instance: self.id,
            clan: placed.player.clan.as_ref().map(|tag| tag.id),
            nation: placed.player.nation,
            is_punished: placed.player.punishments.forbids(Forbidden::Sevenfold, at),
        };
        self.events.sevenfold_seats.insert(character);
        if let Some(service) = &self.events.service {
            service.send(report);
        }
    }

    /// Apply of a new Sevenfold status: where it runs here, every player asks for its place; elsewhere the places are
    /// forgotten (the director forgets them with the next occurrence).
    pub(in crate::instance) fn sevenfold_status_changed(&mut self) {
        if !self.sevenfold_guards_here() {
            self.events.sevenfold_seats.clear();
            return;
        }
        let players: Vec<PlayerId> = self.by_character.values().copied().collect();
        for id in players {
            self.enter_sevenfold(id);
        }
    }

    /// The player `character` left the instance: a place it had in the Sevenfold zone is free.
    pub(in crate::instance) fn left_sevenfold(&mut self, character: CharacterId) {
        if !self.events.sevenfold_seats.remove(&character) {
            return;
        }
        if let Some(service) = &self.events.service {
            service.send(EventReport::SevenfoldLeft { character });
        }
    }
}

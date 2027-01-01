//! The world events the director runs for every channel (K390 (3), `docs/phase-9/world-events-plan.md`): their
//! status reaches every player of the instance, and the zone keeps it for a player that asks later. The Sevenfold
//! monument is an attackable pawn of the level (RE G5E-Q1): where it dies, the director hears who felled it.
//!
//! **The castle war** (official rules, `docs/phase-9/world-events-plan.md`): on its level of its zone (K399 (1): its own
//! room on `L_CastleDefenceWar`, an event level of zone 5000) a player without a clan is put out, and one with a clan
//! asks the director for its seat once its clan is known; a refusal puts it out too. Where the crystal dies, the
//! director hears the killer's clan. A player put out of a room goes home like one that leaves it, to where it came
//! from (`guessed`).

use ro_content::SpawnerClass;
use ro_protocol::enums::ESevenFoldState;
use ro_util::{CharacterId, ClanId, Gold, ZoneId};

use super::super::Instance;
use crate::event::castle_war::gates::{GateRefusal, may_toggle};
use crate::event::castle_war::war::{CastleWarView, WarClan};
use crate::event::message::EventReport;
use crate::event::notice::EventCall;
use crate::event::sevenfold::{Owner, SevenfoldView};
use crate::npc::NpcKey;
use crate::unit::{PlayerId, UnitRef};

/// Whether the castle changed hands between two statuses of a running fight: another clan holds it now (a capture, or
/// the owner's side taking it back).
fn hands_changed(before: Option<&CastleWarView>, after: Option<&CastleWarView>) -> bool {
    use ro_protocol::enums::ECastleDefenseWarStatement;

    let (Some(before), Some(after)) = (before, after) else {
        return false;
    };
    let fights =
        |view: &CastleWarView| view.status.statement == ECastleDefenseWarStatement::Running;
    fights(before) && fights(after) && before.status.holder != after.status.holder
}

/// Where a player put out of a fight outside a room goes (the Five Clan arena's channels): Narungard (`guessed`). A room
/// sends its players home instead.
const PUT_OUT_ZONE: ZoneId = ZoneId(5000);

impl Instance {
    /// Apply of the director's Sevenfold status: every player here hears it (`Client_SevenFoldStatusUpdate`), and
    /// the zone keeps it.
    pub(super) fn tell_sevenfold(&mut self, view: Option<SevenfoldView>) {
        if let Some(view) = &view {
            let call = view
                .status
                .to_rpc(&view.owner_clan_name, self.session.server_zone);
            let characters: Vec<CharacterId> = self.by_character.keys().copied().collect();
            for character in characters {
                self.tell(character, EventCall::Sevenfold(Box::new(call.clone())));
            }
        }
        if let Some(zone) = &mut self.zone {
            zone.sevenfold = view;
        }
        // In the Sevenfold zone every player asks for its place (P11-098, `sevenfold_entry.rs`).
        self.sevenfold_status_changed();
    }

    /// Apply of a death: a Sevenfold monument that `killer` felled while the occurrence waits for it is reported to
    /// the director with the killer's clan and nation. A monument without a killer, or felled while nothing waits,
    /// changes nothing (it comes back by its respawn time).
    pub(super) fn monument_died(&self, npc: NpcKey, killer: Option<PlayerId>) {
        let is_monument = self
            .npcs
            .get(npc)
            .and_then(|body| self.spawns.point_of(&body.spawn.point))
            .is_some_and(|point| point.class == SpawnerClass::SevenfoldMonument);
        let waits = self
            .zone
            .as_ref()
            .and_then(|zone| zone.sevenfold.as_ref())
            .is_some_and(|view| view.status.state == ESevenFoldState::WaitingDestroy);
        if !is_monument || !waits {
            return;
        }
        let Some(player) = killer
            .and_then(|id| self.players.get(id))
            .map(|placed| &placed.player)
        else {
            return;
        };
        let report = EventReport::MonumentFell {
            owner: Owner {
                clan: player.clan.as_ref().map(|tag| tag.id),
                nation: player.nation,
            },
            owner_clan_name: player
                .clan
                .as_ref()
                .map_or_else(String::new, |tag| tag.name.clone()),
        };
        if let Some(service) = &self.events.service {
            service.send(report);
        }
    }

    /// Apply of the director's castle war status: every player here hears it (`Client_CastleDefenseWarStatusUpdate`),
    /// the zone keeps it, and in the war's zone every player takes its seat or is put out.
    pub(super) fn tell_castle_war(&mut self, view: Option<CastleWarView>) {
        if let Some(view) = &view {
            let call = view
                .status
                .to_rpc(&view.owner_clan_name, self.session.server_zone);
            let characters: Vec<CharacterId> = self.by_character.keys().copied().collect();
            for character in characters {
                self.tell(character, EventCall::CastleWar(Box::new(call.clone())));
            }
        }
        let before = self.zone.as_ref().and_then(|zone| zone.castle_war.clone());
        let was_running_here = self.war_running_here_of(before.as_ref());
        let is_running_here = self.war_running_here_of(view.as_ref());
        let changes_hands =
            was_running_here && is_running_here && hands_changed(before.as_ref(), view.as_ref());
        if let Some(zone) = &mut self.zone {
            zone.castle_war = view;
        }
        if changes_hands {
            // PN 12.0.1: when the castle changes hands, everybody is sent to its base.
            self.send_everybody_to_the_base();
        }
        if !is_running_here {
            self.events.war_seats.clear();
            return;
        }
        if !was_running_here {
            // The war begins here: its gates are closed (CW-DOOR, `event::castle_war::gates`).
            self.set_castle_gates(false);
        }
        let players: Vec<PlayerId> = self.by_character.values().copied().collect();
        for id in players {
            self.seat_in_the_war(id);
        }
    }

    /// Apply: every living player here lands at its own revive points ([`crate::teleport::town::points_of`]): the
    /// side that holds the castle inside it, everybody else at the base outside (PN 12.0.1: "when the castle changes
    /// hands, you are automatically sent to the base area"). A dead player revives there anyway; a player without a
    /// point stays where it is.
    fn send_everybody_to_the_base(&mut self) {
        let content = std::sync::Arc::clone(&self.session.content);
        let level = self.player_level().map(str::to_owned);
        let at = self.tick_at;
        let players: Vec<PlayerId> = self.by_character.values().copied().collect();
        for id in players {
            let Some(placed) = self.players.get(id) else {
                continue;
            };
            if placed.player.is_dead() {
                continue;
            }
            let points = crate::teleport::town::points_of(self, &placed.player);
            let ground = (&content.ground, level.as_deref());
            let landing = crate::teleport::town::landing(
                UnitRef::Player(id),
                &points,
                ground,
                self.nav.as_ref(),
                at,
                &mut self.rng,
            );
            let Some(effects) = landing else {
                tracing::warn!(player = ?id, "no base point for a player of the castle war");
                continue;
            };
            for effect in effects {
                self.apply_effect(effect);
            }
        }
    }

    /// Apply, once a tick: where the castle war runs here, every player stands on its side of the war
    /// ([`CastleWarView::side_of`], PN 12.0.0 and PN 12.0.1), over what the room's module said. The target rule reads it
    /// ([`crate::combat::target::validate`]); a side of a war that ended is cleared with the other event sides.
    pub(in crate::instance) fn write_war_sides(&mut self) {
        // Borrowed, not cloned: every instance looks at the view every tick while a war exists (review r2-tick-4).
        let view = self.zone.as_ref().and_then(|zone| zone.castle_war.as_ref());
        if !self.war_running_here_of(view) {
            return;
        }
        let Some(view) = self.zone.as_ref().and_then(|zone| zone.castle_war.as_ref()) else {
            return;
        };
        let mut has_sides = false;
        for placed in self.players.values_mut() {
            let clan = placed
                .player
                .clan
                .as_ref()
                .map(|tag| (tag.id, tag.alliance));
            if let Some(side) = view.side_of(clan) {
                placed.player.unit.combat.event_side = Some(side);
                has_sides = true;
            }
        }
        self.events.has_sides |= has_sides;
    }

    /// Whether the war of `view` runs in this instance: its zone and its level (K399 (1)).
    fn war_running_here_of(&self, view: Option<&CastleWarView>) -> bool {
        let Some(zone) = &self.zone else {
            return false;
        };
        view.is_some_and(|view| view.runs_on(zone.zone, &zone.level_path))
    }

    /// A player in the zone of a running war: without a clan it is put out; with one it asks the director for its seat
    /// once. Elsewhere nothing happens.
    pub(in crate::instance) fn seat_in_the_war(&mut self, id: PlayerId) {
        let view = self.zone.as_ref().and_then(|zone| zone.castle_war.clone());
        if !self.war_running_here_of(view.as_ref()) {
            return;
        }
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        if self.events.war_seats.contains(&character) {
            return;
        }
        let Some(tag) = placed.player.clan.clone() else {
            self.put_out(id);
            return;
        };
        let clan = WarClan {
            id: tag.id,
            alliance: tag.alliance,
            // The clan's place in the clan ranking, as the ranking service last told the player (`guessed`).
            place: (placed.player.ranks.knights != 0)
                .then_some(u32::from(placed.player.ranks.knights)),
        };
        let at = jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH);
        let is_punished = placed
            .player
            .punishments
            .forbids(crate::moderation::punishment::Forbidden::CastleWar, at);
        let instance = self.id;
        self.events.war_seats.insert(character);
        if let Some(service) = &self.events.service {
            service.send(EventReport::WarEntry {
                character,
                instance,
                clan: Some((clan, tag.name.clone())),
                is_punished,
            });
        }
    }

    /// The player `character` left the instance: a seat it had in the war is free.
    pub(in crate::instance) fn left_the_war(
        &mut self,
        character: CharacterId,
        clan: Option<ClanId>,
    ) {
        if !self.events.war_seats.remove(&character) {
            return;
        }
        if let (Some(clan), Some(service)) = (clan, &self.events.service) {
            service.send(EventReport::WarLeft { clan });
        }
    }

    /// Apply of the director's refusal: `character` leaves the war's zone, the Five Clan fight's (K394) or Sevenfold's
    /// (P11-098).
    pub(super) fn put_out_of_the_war(&mut self, character: CharacterId) {
        self.events.war_seats.remove(&character);
        self.events.five_clan_seats.remove(&character);
        self.events.sevenfold_seats.remove(&character);
        if let Some(id) = self.by_character.get(&character).copied() {
            self.put_out(id);
        }
    }

    /// Apply of the director's word that the castle war takes no part of `clans` any more: their players with a seat
    /// in it are sent out. The seat stays until the player is gone, so that its leave frees its clan's seat in the war.
    pub(super) fn put_out_clans_of_the_war(&mut self, clans: &[ClanId]) {
        let out: Vec<PlayerId> = self
            .events
            .war_seats
            .iter()
            .filter_map(|character| self.by_character.get(character).copied())
            .filter(|id| {
                self.players
                    .get(*id)
                    .and_then(|placed| placed.player.clan.as_ref())
                    .is_some_and(|tag| clans.contains(&tag.id))
            })
            .collect();
        for id in out {
            self.put_out(id);
        }
    }

    /// Sends player `id` out: home from a room (World's way back, as a player that leaves it; it counts as no leave of
    /// its own), else to the town of its nation in [`PUT_OUT_ZONE`].
    pub(super) fn put_out(&mut self, id: PlayerId) {
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let nation = placed.player.nation;
        if let Some(seat) = placed.player.room {
            let character = placed.character();
            if let Some(service) = &self.events.service {
                service.send(EventReport::Left {
                    room: seat.run,
                    character,
                    is_inside: true,
                    counts: false,
                });
            }
            return;
        }
        let content = std::sync::Arc::clone(&self.session.content);
        let points = content
            .zones
            .default_level(PUT_OUT_ZONE)
            .map(|level| {
                crate::teleport::floor::landing_disks(
                    content.zones.town_points(&level.level_path, nation),
                    &content,
                )
            })
            .unwrap_or_default();
        if points.is_empty() {
            tracing::warn!(player = ?id, "no town point to put a player out of an event");
            return;
        }
        let now = self.clock.now();
        // An order of the war, like a GM's: it costs nothing and nothing holds it back.
        self.start_transfer(
            UnitRef::Player(id),
            PUT_OUT_ZONE,
            &points,
            now,
            (Gold(0), true),
        );
    }

    /// Apply of a death: the castle's crystal that `killer` destroyed while the war runs here is reported with the
    /// killer's clan, and the castle's gates come back closed for the new holder (`event::castle_war::gates`). A killer
    /// without a clan takes nothing.
    pub(super) fn crystal_died(&mut self, npc: NpcKey, killer: Option<PlayerId>) {
        let is_crystal = self
            .npcs
            .get(npc)
            .and_then(|body| self.spawns.point_of(&body.spawn.point))
            .is_some_and(|point| point.class == SpawnerClass::CastleWarCrystal);
        let view = self.zone.as_ref().and_then(|zone| zone.castle_war.as_ref());
        if !is_crystal || !self.war_running_here_of(view) {
            return;
        }
        let clan = killer
            .and_then(|id| self.players.get(id))
            .and_then(|placed| placed.player.clan.as_ref().map(|tag| tag.id));
        let Some(clan) = clan else {
            return;
        };
        if let Some(service) = &self.events.service {
            service.send(EventReport::CrystalDestroyed { clan });
        }
        let gates = self.castle_gates();
        for gate in gates {
            self.bring_back_npc(gate);
        }
        self.set_castle_gates(false);
    }

    /// The bodies of the castle's gates in this instance (CW-DOOR).
    fn castle_gates(&self) -> Vec<NpcKey> {
        self.npcs
            .iter()
            .filter(|(_, npc)| npc.net.gate.is_some())
            .map(|(key, _)| key)
            .collect()
    }

    /// Opens or closes every gate of the castle here.
    fn set_castle_gates(&mut self, is_open: bool) {
        for key in self.castle_gates() {
            if let Some(gate) = self.npcs.get_mut(key).and_then(|npc| npc.net.gate.as_mut()) {
                gate.is_open = is_open;
            }
        }
    }

    /// The holder's toggle of the castle gate `gate` by a player of `clan` (PN 10.0.0 item 19, CW-DOOR): the gate
    /// opens or closes, and its door tells the clients (`DoorStatus`). The seam of the player's request that names the
    /// door, which the RE has not found yet (`event::castle_war::gates`); returns whether the gate is open now.
    ///
    /// # Errors
    /// [`GateRefusal`]: no war runs here, the clan does not hold the castle, the unit is no gate, or the gate is
    /// destroyed.
    pub fn toggle_castle_gate(
        &mut self,
        gate: NpcKey,
        clan: Option<ClanId>,
    ) -> Result<bool, GateRefusal> {
        let (here, view) = self
            .zone
            .as_ref()
            .map(|zone| {
                (
                    (zone.zone, zone.level_path.clone()),
                    zone.castle_war.clone(),
                )
            })
            .ok_or(GateRefusal::NoWar)?;
        may_toggle(view.as_ref(), (here.0, &here.1), clan)?;
        let npc = self.npcs.get_mut(gate).ok_or(GateRefusal::NoGate)?;
        if !matches!(npc.life, crate::npc::NpcLife::Alive) {
            return Err(if npc.net.gate.is_some() {
                GateRefusal::Destroyed
            } else {
                GateRefusal::NoGate
            });
        }
        let state = npc.net.gate.as_mut().ok_or(GateRefusal::NoGate)?;
        state.is_open = !state.is_open;
        Ok(state.is_open)
    }
}

#[cfg(test)]
mod tests {
    use ro_protocol::enums::ECastleDefenseWarStatement;

    use super::*;
    use crate::event::castle_war::war::WarStatus;

    fn view(statement: ECastleDefenseWarStatement, holder: Option<i32>) -> CastleWarView {
        CastleWarView {
            status: WarStatus {
                statement,
                next_change: None,
                holder: holder.map(ClanId),
            },
            owner_clan_name: String::new(),
            zone: None,
            level_path: None,
            holder_alliance: None,
        }
    }

    /// PN 12.0.1: a capture and a taking back change hands; the start of the fight and a status without a new holder
    /// do not.
    #[test]
    fn the_castle_changes_hands_with_its_holder_in_the_fight() {
        use ECastleDefenseWarStatement::{Finished, Running, WaitingPrepare};

        let changed = |before: CastleWarView, after: CastleWarView| {
            hands_changed(Some(&before), Some(&after))
        };
        assert!(
            changed(view(Running, Some(1)), view(Running, Some(2))),
            "a capture"
        );
        assert!(
            changed(view(Running, Some(2)), view(Running, Some(1))),
            "taken back"
        );
        assert!(
            changed(view(Running, None), view(Running, Some(2))),
            "a free castle taken"
        );
        assert!(
            !changed(view(Running, Some(1)), view(Running, Some(1))),
            "the same holder"
        );
        assert!(
            !changed(view(WaitingPrepare, Some(1)), view(Running, Some(1))),
            "the fight begins"
        );
        assert!(
            !changed(view(Running, Some(1)), view(Finished, Some(2))),
            "the end"
        );
        assert!(!hands_changed(None, Some(&view(Running, Some(1)))));
    }
}

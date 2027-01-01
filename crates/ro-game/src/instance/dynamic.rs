//! The instance side of the dynamic actors (plan Phase 3 Task 20, pre-flight M5): what interest
//! management asks of a dynamic actor by its unit reference, answered per kind
//! ([`DynamicKind`], `zone::dynamic_actors`), the projection of the dynamic actors into the world's
//! replication state and the movement broadcasts of the spawned NPCs (`npc::broadcast`). A new kind
//! (Task 30's loot box) adds its arm to each function here; `instance::visibility` and
//! `instance::observers` stay as they are.

use std::time::Instant;

use glam::Vec3;
use ro_content::MsKey;
use ro_protocol::TcpMessage;
use ro_protocol::tables::ClassInfo;

use super::Instance;
use crate::npc::broadcast::{StateTimes, interval_ticks, is_moving};
use crate::unit::UnitRef;
use crate::zone::dynamic_actors::DynamicKind;

impl Instance {
    /// The kind and position of the dynamic actor `unit`, if it exists.
    pub(crate) fn dynamic_placement(&self, unit: UnitRef) -> Option<(DynamicKind, Vec3)> {
        match (DynamicKind::of(unit)?, unit) {
            (DynamicKind::Npc, UnitRef::Npc(key)) => {
                let npc = self.npcs.get(key)?;
                Some((DynamicKind::Npc, npc.unit.position))
            }
            (DynamicKind::LootBox, UnitRef::LootBox(id)) => {
                let bx = self.loot.boxes.get(&id)?;
                Some((DynamicKind::LootBox, bx.position))
            }
            (DynamicKind::Pet, UnitRef::Pet(id)) => self
                .pets
                .get(id)
                .map(|pet| (DynamicKind::Pet, pet.position)),
            (kind, UnitRef::Merchant(key)) => {
                let standing = self.market.standing.get(&key)?;
                Some((kind, standing.position()))
            }
            _ => None,
        }
    }

    /// The class of the dynamic actor `unit` of `kind`, whose relevancy gives its interest radius: its kind's, or a
    /// spawned NPC's own (the class its point names: a portal gate, BATCH21-L).
    pub(crate) fn dynamic_class(&self, unit: UnitRef, kind: DynamicKind) -> &'static ClassInfo {
        match unit {
            UnitRef::Npc(key) => self
                .npcs
                .get(key)
                .map_or(kind.class(), |npc| npc.net.class.actor),
            _ => kind.class(),
        }
    }

    /// The id the appear and disappear lines name of the dynamic actor `unit`: a spawned NPC's actor
    /// id (never a name).
    pub(crate) fn dynamic_log_id(&self, unit: UnitRef) -> Option<i64> {
        match (DynamicKind::of(unit)?, unit) {
            (DynamicKind::Npc, UnitRef::Npc(key)) => {
                self.npcs.get(key).map(|npc| npc.actor_id.irep())
            }
            (DynamicKind::LootBox, UnitRef::LootBox(id)) => self
                .loot
                .boxes
                .get(&id)
                .and_then(|b| i64::try_from(b.id.0).ok()),
            (_, UnitRef::Pet(id)) => self.pets.get(id).map(|pet| pet.actor_id.irep()),
            (_, UnitRef::Merchant(key)) => Some(key.owner.0),
            _ => None,
        }
    }

    /// Every dynamic actor of the instance with its position (interest management files them when
    /// it is set up).
    pub(crate) fn dynamic_subjects(&self) -> Vec<(UnitRef, Vec3)> {
        self.npcs
            .iter()
            .map(|(key, npc)| (UnitRef::Npc(key), npc.unit.position))
            .chain(
                self.loot
                    .boxes
                    .iter()
                    .map(|(id, b)| (UnitRef::LootBox(*id), b.position)),
            )
            .chain(
                self.pets
                    .iter()
                    .map(|pet| (UnitRef::Pet(pet.id), pet.position)),
            )
            .chain(
                self.market
                    .standing
                    .iter()
                    .map(|(key, m)| (UnitRef::Merchant(*key), m.position())),
            )
            .collect()
    }

    /// Apply phase, end: projects every dynamic actor into the world's replication state (the
    /// entity writes its state, R-ARCH-4), then writes the movement broadcasts of the spawned NPCs
    /// and pets due at `now` to their observers (`npc::broadcast`): at most one state per NPC and tick, none
    /// for an NPC that nobody sees. A broadcast goes on the observers' zone TCP outboxes, sent in
    /// this tick's replicate phase.
    pub(crate) fn project_dynamic(&mut self, now: Instant) {
        let Some(zone) = self.zone.as_deref_mut() else {
            return;
        };
        zone.dynamic.project(
            &self.npcs,
            &self.loot.boxes,
            &self.market.standing,
            &self.pets,
        );
        let times = StateTimes {
            owner: zone.world_time_s(now),
            world: zone.world_time_s(now),
        };
        // `NpcMoveBroadcastIntervalMs` (200 ms, K146/K149) as whole ticks (`npc::broadcast`).
        let every = interval_ticks(
            self.session
                .content
                .mechanics
                .ms(MsKey::NpcMoveBroadcastIntervalMs),
            self.tick_hz,
        );
        let tick = self.ticks;
        let Some(interest) = self.interest.as_deref() else {
            return;
        };
        // No allocation per tick (R-RUST-7): the arena, the observer index and the outboxes are
        // distinct fields, so the states go straight to the observers' outboxes.
        for (key, npc) in self.npcs.iter_mut() {
            // An NPC without a NetGUID is not on the wire (it has no channel either).
            if !npc.net.is_replicated() || !npc.net.moves.wants(npc) {
                continue;
            }
            let viewers = interest.observers.observers_of(UnitRef::Npc(key));
            if viewers.is_empty() {
                continue;
            }
            let mut moves = npc.net.moves;
            let parts = moves.next(npc, tick, now, every);
            npc.net.moves = moves;
            let Some(parts) = parts else {
                continue;
            };
            let message =
                TcpMessage::PositionSmoothsyncBroadcast(npc.position_broadcast(parts, times));
            for viewer in viewers {
                if let Some(conn) = self.players.get_mut(*viewer).and_then(|p| p.conn.as_mut()) {
                    conn.outbox.push(message.clone());
                }
            }
        }
        // The pets (Phase 4 Task 13) in the same way, at the same interval (official: a state every
        // 0.25 to 0.33 s).
        for pet in self.pets.iter_mut() {
            let moving = is_moving(pet.velocity);
            if !pet.net.is_replicated() || !pet.net.moves.wants_of(moving) {
                continue;
            }
            let viewers = interest.observers.observers_of(UnitRef::Pet(pet.id));
            if viewers.is_empty() {
                continue;
            }
            let Some(parts) = pet.net.moves.next_of(moving, pet.yaw_deg, tick, now, every) else {
                continue;
            };
            let message = TcpMessage::PositionSmoothsyncBroadcast(pet.body().state(parts, times));
            for viewer in viewers {
                if let Some(conn) = self.players.get_mut(*viewer).and_then(|p| p.conn.as_mut()) {
                    conn.outbox.push(message.clone());
                }
            }
        }
    }
}

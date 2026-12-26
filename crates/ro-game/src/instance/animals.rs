//! The apply side of mounts and pets (Phase 4 Task 13, [`crate::animal`]), written in the apply phase
//! only (R-ARCH-2):
//!
//! - [`Effect::SetMount`]: the ridden mount (`activity.mount_item`), the mounted speed of the
//!   movement check without the run-cap push s2c 0x24 (the official server sent none in 26 mount
//!   changes; the client takes the speed from the mount itself), the run speed buff set aside for the
//!   ride (`instance::buffs`), and s2c 0x33 to the player and its observers; the 0x03 entries written
//!   later carry the mount by themselves. Order (capture 2026-12-22): 0x13, 0x11, 0x33 on the way up,
//!   0x33, 0x13, 0x23 on the way down.
//! - [`Effect::SetPet`]: the pet out, with its actor (`instance::pets`).
//! - A committed registration (`Outcome::carry_out` takes the entry): the client adds it
//!   (`ClientUpdateAnimal`, recorded; [`Instance::animal_added`]).
//! - [`Effect::AnimalsEnded`]: the list changes, is projected again and sent
//!   (`ClientReciveAnimalsInfo`, guessed); a mount or pet whose entry left ends.
//! - The ends the server decides: a death ends the ride (guessed) and not the pet, a teleport inside
//!   the zone neither (both observed, capture 2026-12-22; [`Instance::pet_teleports`]). A zone or
//!   channel change, a logout and a relog end them by themselves: the state is kept in memory only and
//!   a new entry starts on foot. A hit does not dismount: the rider only loses health (observed; K352
//!   (1)). Monsters choose a rider as they choose one on foot (guessed: K352 (1) saw both, one session
//!   without and one capture with hits on a rider).

use std::sync::Arc;

use ro_protocol::TcpMessage;
use ro_util::ItemId;

use super::Instance;
use crate::animal::AnimalEntry;
use crate::animal::ride::{self, ridden};
use crate::effect::Effect;
use crate::item::{Container, ItemCall, SlotChange};
use crate::player::Player;
use crate::player::tcp_out::MOUNT_NONE;
use crate::unit::{PlayerId, UnitRef};

/// Whether `player` holds a living entry of the item `item` at `now_unix_s`.
fn holds(player: &Player, item: ItemId, now_unix_s: i64) -> bool {
    player
        .animals
        .entries
        .iter()
        .any(|entry| entry.item == item && entry.lives_at(now_unix_s))
}

impl Instance {
    /// Apply of [`Effect::SetMount`] (module documentation). A mount whose entry left since the
    /// landing was judged is not ridden.
    pub(super) fn set_mount(&mut self, id: PlayerId, mount: Option<ItemId>) {
        let content = Arc::clone(&self.session.content);
        let now_unix_s = self.unix_s();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        // A duel is fought on foot (Phase 7 Task 19, guessed).
        if mount.is_some() && player.unit.combat.in_duel() {
            tracing::debug!(
                character_id = player.character.0,
                "mount in a duel not ridden"
            );
            return;
        }
        if let Some(item) = mount
            && !holds(player, item, now_unix_s)
        {
            tracing::debug!(
                character_id = player.character.0,
                item_id = item.0,
                "mount without a living entry not ridden"
            );
            return;
        }
        let number = mount.map_or(MOUNT_NONE, |item| item.0);
        if player.activity.mount_item == number {
            return;
        }
        if mount.is_some() {
            // A rider does not fish, as a fishing request of a rider is refused.
            self.stop_fishing(id);
        }
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.activity.mount_item = number;
        let modifiers = ride::modifiers(player, mount, &content.mounts);
        tracing::info!(
            character_id = player.character.0,
            mount_item = number,
            "mount changed"
        );
        // Directly, not through `Effect::SetSpeedModifiers`: no s2c 0x24 for a mount.
        player.unit.speed = modifiers;
        let msg = TcpMessage::PlayerChangeMount(player.change_mount());
        let unit = UnitRef::Player(id);
        if mount.is_some() {
            self.set_speed_aside(id);
        }
        let observers = self.observers_of(unit);
        self.queue_tcp(id, msg.clone());
        for viewer in observers.into_iter().filter(|viewer| *viewer != id) {
            self.queue_tcp(viewer, msg.clone());
        }
        if mount.is_none() {
            self.give_speed_back(id);
        }
    }

    /// Apply of [`Effect::SetPet`] (module documentation). A pet whose entry left since the landing
    /// was judged does not come out.
    pub(super) fn set_pet(&mut self, id: PlayerId, pet: Option<ItemId>) {
        let now_unix_s = self.unix_s();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        if pet.is_some_and(|item| !holds(player, item, now_unix_s)) || player.animals.pet == pet {
            return;
        }
        player.animals.pet = pet;
        tracing::info!(
            character_id = player.character.0,
            pet_item = pet.map(|item| item.0),
            "pet changed"
        );
        match pet {
            Some(item) => self.pet_out(id, item),
            None => self.pet_back(id),
        }
    }

    /// Ends the mount of the player `id` (a death; module documentation).
    pub(super) fn mount_down(&mut self, id: PlayerId) {
        if self
            .players
            .get(id)
            .is_some_and(|placed| ridden(&placed.player).is_some())
        {
            self.apply_effect(Effect::SetMount {
                player: id,
                mount: None,
            });
        }
    }

    /// Apply of [`Effect::AnimalsEnded`]: the entries whose time has passed leave the list (judged
    /// again: one may have ended in this pass already).
    pub(super) fn animals_ended(&mut self, id: PlayerId) {
        let now_unix_s = self.unix_s();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let entries = &mut placed.player.animals.entries;
        let before = entries.len();
        entries.retain(|entry| entry.lives_at(now_unix_s));
        let ended = before.saturating_sub(entries.len());
        if ended > 0 {
            tracing::info!(
                character_id = placed.player.character.0,
                ended,
                "animal entries ended"
            );
            self.animals_changed(id);
        }
    }

    /// The player `id` got the entry `entry` (a registration, a web shop order): the list is projected
    /// again and the client adds the entry (`ClientUpdateAnimal`, as recorded; the whole list is not sent).
    pub(super) fn animal_added(&mut self, id: PlayerId, entry: &AnimalEntry) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        placed.player.refresh_animals(&content.items);
        let call = ItemCall::AnimalAdded(crate::animal::added(
            entry,
            &content.items,
            placed.player.server_zone,
        ));
        self.queue_item_call(id, call);
    }

    /// Entries of the player `id` ended: the list is projected again and sent; a ridden mount or a pet
    /// out whose entry left ends.
    pub(super) fn animals_changed(&mut self, id: PlayerId) {
        let content = Arc::clone(&self.session.content);
        let now_unix_s = self.unix_s();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let player = &mut placed.player;
        player.refresh_animals(&content.items);
        let list = ItemCall::AnimalsInfo(player.animals_info());
        let mount_gone = ridden(player).is_some_and(|item| !holds(player, item, now_unix_s));
        let pet_gone = player
            .animals
            .pet
            .is_some_and(|item| !holds(player, item, now_unix_s));
        self.queue_item_call(id, list);
        if mount_gone {
            self.apply_effect(Effect::SetMount {
                player: id,
                mount: None,
            });
        }
        if pet_gone {
            self.apply_effect(Effect::SetPet {
                player: id,
                pet: None,
            });
        }
    }

    /// Compute: one [`Effect::AnimalsEnded`] per player with an entry whose time has passed (K191).
    /// Memory only (K171); it runs with the item sweep, once a second.
    pub(super) fn compute_animal_expiry(&self, out: &mut Vec<Effect>) {
        let now_unix_s = self.unix_s();
        for (id, placed) in &self.players {
            if placed
                .player
                .animals
                .entries
                .iter()
                .any(|entry| !entry.lives_at(now_unix_s))
            {
                out.push(Effect::AnimalsEnded { player: id });
            }
        }
    }

    /// After a carried-out item change of the player `id` with the slots `changes`: a change of the
    /// worn items lets a rider's set bonus follow (module [`crate::animal::ride`]).
    pub(super) fn animals_after(&mut self, id: PlayerId, changes: &[SlotChange]) {
        if !changes
            .iter()
            .any(|c| c.at.container() == Container::Equipment)
        {
            return;
        }
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let player = &placed.player;
        let mount = ridden(player);
        if mount.is_none() {
            return;
        }
        let modifiers = ride::modifiers(player, mount, &content.mounts);
        if modifiers != player.unit.speed {
            self.apply_effect(Effect::SetSpeedModifiers {
                unit: UnitRef::Player(id),
                modifiers,
            });
        }
    }
}

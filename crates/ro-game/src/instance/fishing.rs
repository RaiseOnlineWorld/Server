//! Fishing in the instance (Phase 4 Task 32, [`crate::craft::fishing`]; apply phase): the slots of the
//! areas and their clock. An angler waits for a bite, which uses one bait up, then for the pull, which
//! catches the fish or loses it. So it goes on until it stands up (its own request, a cast, `HizliKalk`),
//! strikes, mounts, dies, is moved or walks away, leaves, or lacks bait, room or rod: each of them ends
//! the stance, and the next [`Instance::fishing_pass`] drops an angler without it. The pass runs after the
//! effects of its tick, so a request of the tick (a leave among them) is applied before the clock is read.
//!
//! The bait is a use kept in memory (K176), the fish an Exchange. While an Exchange of the angler waits for its commit the
//! next bite waits with it.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::fishing::{Fish, FishingArea, FishingRod};
use ro_protocol::enums::{CraftSytemType, EGiveItemType, MmoFishingState, PlayerResHpType};
use ro_protocol::ue::ObjectRef;
use ro_util::ItemId;

use super::Instance;
use crate::craft::fishing::{self, FishingStop, STARTED, STARTED_KEY, STRAY_CM};
use crate::equipment::durability::WearKind;
use crate::event::collection_race::progress::RaceEvent;
use crate::item::request::{Exchange, Receive, TxnAction, TxnError, TxnLimits, TxnRequest};
use crate::item::txn::{Counterpart, EconomyReason, TxnId};
use crate::item::weight::weight_of;
use crate::item::{Container, ItemTxn, NewItem, TxnNotice, plan};
use crate::magic::type9::StealthEnd;
use crate::posture;
use crate::random_stream::FRandomStream;
use crate::unit::{PlayerId, UnitRef};

/// The duration of a fish given (`guessed`: the give body is stripped; every reward of the tables has 1).
const FISH_DURATION: i32 = 1;

/// One player in a slot of an area (`PossesFishingActor`).
#[derive(Debug, Clone)]
pub(super) struct Angler {
    player: PlayerId,
    /// The area by its actor name in the zone's level.
    area: String,
    /// `Item`: the rod it began with, by asset.
    rod: String,
    /// Where it stands.
    at: Vec3,
    /// `TurnTime`.
    since: Instant,
    /// `WatchWaitTime`, seconds.
    wait_s: f64,
    /// `WatchFish`: the fish that bit, by asset; `None` while it waits.
    bitten: Option<String>,
}

impl Instance {
    /// `Server_PossesFishSlot(PossesObject)`.
    pub(super) fn on_fish_slot(&mut self, id: PlayerId, area: Option<&ObjectRef>) {
        let (key, text) = match self.take_fish_slot(id, area) {
            Ok(()) => (Some(STARTED_KEY), STARTED),
            Err(stop) => {
                self.record_profession_refusal(id, stop.violation(), "fishing request");
                (stop.key(), stop.text())
            }
        };
        self.craft_call(id, fishing::message(key, text));
    }

    fn take_fish_slot(
        &mut self,
        id: PlayerId,
        reference: Option<&ObjectRef>,
    ) -> Result<(), FishingStop> {
        let content = Arc::clone(&self.session.content);
        let zone = self.zone.as_deref().ok_or(FishingStop::Failed)?;
        let area = reference
            .and_then(|reference| zone.named_level_actor(reference))
            .and_then(|name| content.fishing.area(zone.level_path(), &name))
            .ok_or(FishingStop::UnknownArea)?;
        if self.channel_rule().is_fishing_disabled {
            return Err(FishingStop::Disabled);
        }
        let placed = self.players.get(id).ok_or(FishingStop::Failed)?;
        if placed.transfer_pending()
            || placed.is_leaving()
            || placed.player.unit.is_frozen(self.tick_at)
        {
            return Err(FishingStop::Busy);
        }
        let taken = self
            .anglers
            .iter()
            .filter(|angler| angler.area == area.actor_name)
            .count();
        let is_fishing = self.anglers.iter().any(|angler| angler.player == id);
        let rod = fishing::admitted(&placed.player, area, &content, taken, is_fishing)?;
        let mut stream = FRandomStream::with_seed(self.rng.next_u32());
        let angler = Angler {
            player: id,
            area: area.actor_name.clone(),
            rod: rod.asset.clone(),
            at: placed.player.unit.position,
            since: self.tick_at,
            wait_s: fishing::first_wait_s(rod, &mut stream),
            bitten: None,
        };
        self.end_stealth(UnitRef::Player(id), StealthEnd::Cast);
        if let Some(placed) = self.players.get_mut(id) {
            let before = placed.player.activity.posture;
            posture::write(&mut placed.player, PlayerResHpType::PlayerUserIsFish);
            self.stance_changed(id, before);
        }
        self.anglers.push(angler);
        Ok(())
    }

    /// Apply phase, after the tick's effects: every angler's clock. An angler that is no longer in the
    /// stance leaves.
    pub(super) fn fishing_pass(&mut self) {
        if self.anglers.is_empty() {
            return;
        }
        let anglers = std::mem::take(&mut self.anglers);
        let mut kept = Vec::with_capacity(anglers.len());
        for mut angler in anglers {
            if !self.still_fishes(&angler) {
                continue;
            }
            match self.fish_on(&mut angler) {
                Ok(()) => kept.push(angler),
                Err(stop) => {
                    self.stop_fishing(angler.player);
                    self.craft_call(angler.player, fishing::message(stop.key(), stop.text()));
                }
            }
        }
        // A pass starts no slot, so nothing was added meanwhile.
        self.anglers = kept;
    }

    /// Whether the angler still stands where it began, in the stance; a player that
    /// strayed or is on its way out stands up.
    fn still_fishes(&mut self, angler: &Angler) -> bool {
        let Some(placed) = self.players.get(angler.player) else {
            return false;
        };
        if placed.player.activity.posture != PlayerResHpType::PlayerUserIsFish {
            return false;
        }
        let strayed = placed.player.unit.position.distance(angler.at) > STRAY_CM;
        if strayed || placed.transfer_pending() || placed.is_leaving() {
            self.stop_fishing(angler.player);
            return false;
        }
        true
    }

    /// Player `id` stands up if it fishes.
    pub(super) fn stop_fishing(&mut self, id: PlayerId) {
        let fishes = self.players.get(id).is_some_and(|placed| {
            placed.player.activity.posture == PlayerResHpType::PlayerUserIsFish
        });
        if fishes {
            self.stand_up(id);
        }
    }

    /// One look at the clock of `angler` (`0x145688E50`).
    fn fish_on(&mut self, angler: &mut Angler) -> Result<(), FishingStop> {
        let content = Arc::clone(&self.session.content);
        let passed = self
            .tick_at
            .saturating_duration_since(angler.since)
            .as_secs_f64();
        let level = self.zone.as_deref().map(|zone| zone.level_path());
        let area = level
            .and_then(|level| content.fishing.area(level, &angler.area))
            .ok_or(FishingStop::Failed)?;
        let rod = content.fishing.rod(&angler.rod).ok_or(FishingStop::NoRod)?;
        let holds = self
            .players
            .get(angler.player)
            .is_some_and(|placed| fishing::holds(&placed.player, rod));
        if !holds {
            return Err(FishingStop::RodSwapped);
        }
        match angler
            .bitten
            .as_deref()
            .and_then(|b| content.fishing.fish(b))
        {
            None if passed > angler.wait_s => self.bite(angler, area, rod),
            Some(fish) if passed > f64::from(fish.pull_seconds) => {
                let fish = fish.clone();
                self.pull(angler, area, rod, &fish)
            }
            _ => Ok(()),
        }
    }

    /// A fish bites: one bait is used up, in memory (K176: a use, written by the next save). Without a
    /// fish for the rod no bait is taken, and without the bait no fish bites.
    fn bite(
        &mut self,
        angler: &mut Angler,
        area: &FishingArea,
        rod: &FishingRod,
    ) -> Result<(), FishingStop> {
        let id = angler.player;
        let mut stream = FRandomStream::with_seed(self.rng.next_u32());
        let Some(fish) = fishing::bite(area, rod, &mut stream) else {
            tracing::error!(area = angler.area, rod = rod.asset, "no fish for this rod");
            return Err(FishingStop::Failed);
        };
        if let Some(bait) = area.bait {
            let used = self.plan_for(
                id,
                TxnAction::UseOf {
                    item: bait,
                    count: 1,
                },
            );
            match used {
                Some(Ok(txn)) => {
                    let started = self
                        .begin_kept_consume(id, txn, TxnNotice::Rob)
                        .ok_or(FishingStop::BaitGone)?;
                    self.finish_noticed_txn(started);
                }
                // An Exchange holds the only stack that could pay: the bite waits.
                _ if self.holds_locked(id, bait) => return Ok(()),
                _ => return Err(FishingStop::BaitGone),
            }
        }
        angler.since = self.tick_at;
        angler.bitten = Some(fish.to_owned());
        self.show_fish(id, MmoFishingState::FishWatch, fish);
        Ok(())
    }

    /// The pull: the fish is caught or escapes, and the angler waits again.
    fn pull(
        &mut self,
        angler: &mut Angler,
        area: &FishingArea,
        rod: &FishingRod,
        fish: &Fish,
    ) -> Result<(), FishingStop> {
        let content = Arc::clone(&self.session.content);
        let mut stream = FRandomStream::with_seed(self.rng.next_u32());
        let id = angler.player;
        let Some(placed) = self.players.get(id) else {
            return Ok(());
        };
        let player = &placed.player;
        if player.has_pending_txn() {
            return Ok(());
        }
        let wait_s = fishing::next_wait_s(player, rod, &content, &mut stream);
        let is_caught = fishing::is_caught(player, rod, fish, &content, &mut stream);
        let gained = fishing::catch_experience(player, rod, fish, &content, &mut stream);
        let count = fishing::catch_count(player, &content, &mut stream);
        angler.since = self.tick_at;
        angler.wait_s = wait_s;
        angler.bitten = None;
        if !is_caught {
            self.show_fish(id, MmoFishingState::FishEscape, &fish.asset);
            self.race_did(id, RaceEvent::FishEscaped);
            return Ok(());
        }
        self.race_did(id, RaceEvent::FishCaught);
        self.show_fish(id, MmoFishingState::FishPull, &fish.asset);
        self.profession_changed(id, CraftSytemType::FishCraft, gained.unwrap_or(0));
        self.give_fish(id, area, fish, count, &mut stream)
    }

    /// Gives up to `count` pieces of `fish`, one by one as the body does: each needs its slot and its
    /// `FishWeight`, and each wears the rod. The first that finds no room and a rod that breaks end the
    /// fishing; the pieces before that are given, in one Exchange.
    fn give_fish(
        &mut self,
        id: PlayerId,
        area: &FishingArea,
        fish: &Fish,
        count: u32,
        stream: &mut FRandomStream,
    ) -> Result<(), FishingStop> {
        let content = Arc::clone(&self.session.content);
        let mut given = None;
        let mut end = Ok(());
        for amount in 1..=count {
            match self.plan_fish(id, fish, amount) {
                Ok(txn) => given = Some((txn, amount)),
                Err(stop) => {
                    end = Err(stop);
                    break;
                }
            }
            let wear = fishing::rod_wear(stream);
            self.wear(UnitRef::Player(id), WearKind::Dealt, wear);
            let holds = self.players.get(id).is_some_and(|placed| {
                fishing::rod_in_hand(&placed.player, area, &content).is_some()
            });
            if !holds {
                end = Err(FishingStop::RodBroken);
                break;
            }
        }
        if let Some((txn, amount)) = given {
            let item = fish.item;
            let notice = TxnNotice::Give { item, amount };
            if !self.start_noticed_txn(id, txn, notice) {
                return Err(FishingStop::Failed);
            }
        }
        end
    }

    /// The Exchange that gives `amount` pieces of `fish`, if the last of them still finds its slot and its
    /// free weight.
    fn plan_fish(&self, id: PlayerId, fish: &Fish, amount: u32) -> Result<ItemTxn, FishingStop> {
        let item = fish.item;
        let placed = self.players.get(id).ok_or(FishingStop::Failed)?;
        let items = &self.session.content.items;
        let piece = items.get(item).and_then(|def| weight_of(def, 1));
        let before = piece
            .and_then(|piece| piece.checked_mul(amount.saturating_sub(1)))
            .and_then(|before| i32::try_from(before).ok())
            .ok_or(FishingStop::Failed)?;
        let weight = &placed.player.weight;
        let needed = weight
            .carried
            .saturating_add(before)
            .saturating_add(fish.weight);
        if needed > weight.maximum {
            return Err(FishingStop::NoRoom);
        }
        let exchange = Exchange {
            receive: vec![Receive::New(NewItem::plain(item, amount, FISH_DURATION))],
            give: Vec::new(),
            gold_delta: 0,
            reason: EconomyReason::ItemGain(EGiveItemType::ObjectDrop),
            counterpart: Counterpart::None,
        };
        match self.plan_for(id, TxnAction::Exchange(exchange)) {
            Some(Ok(txn)) => Ok(txn),
            Some(Err(TxnError::NoRoom | TxnError::Overweight)) => Err(FishingStop::NoRoom),
            Some(Err(error)) => {
                tracing::error!(item_id = item.0, %error, "a caught fish cannot be given");
                Err(FishingStop::Failed)
            }
            None => Err(FishingStop::Failed),
        }
    }

    /// Whether an Exchange that waits for its commit holds a stack of `item` in the inventory whose time
    /// is not over. A stack that ended pays nothing whatever its Exchange comes to (the expiry sweep's
    /// removal holds it until its commit), so the bite does not wait for it.
    fn holds_locked(&self, id: PlayerId, item: ItemId) -> bool {
        let now = Timestamp::from_second(self.unix_s()).unwrap_or(Timestamp::UNIX_EPOCH);
        self.players.get(id).is_some_and(|placed| {
            let inventory = &placed.player.inventory;
            inventory.iter(Container::Inventory).any(|(at, held)| {
                held.item == item && !held.has_ended(now) && inventory.is_locked(at)
            })
        })
    }

    /// Plans `action` for player `id` at the time now: a stack whose time is over pays nothing.
    pub(super) fn plan_for(
        &self,
        id: PlayerId,
        action: TxnAction,
    ) -> Option<Result<ItemTxn, TxnError>> {
        let content = &self.session.content;
        let player = &self.players.get(id)?.player;
        let now = Timestamp::from_second(self.unix_s()).unwrap_or(Timestamp::UNIX_EPOCH);
        Some(plan(
            &player.inventory,
            player.gold,
            &content.items,
            &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()).at(now),
            TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action,
            },
        ))
    }

    /// `Client_WacthFish` with the fish's asset.
    fn show_fish(&mut self, id: PlayerId, state: MmoFishingState, asset: &str) {
        let guid = self
            .zone
            .as_deref_mut()
            .zip(fishing::asset_object(asset))
            .and_then(|(zone, path)| zone.asset_guid(&path));
        match guid {
            Some(guid) => self.craft_call(id, fishing::watch(state, ObjectRef::new(guid.0))),
            None => tracing::error!(asset, "fish asset without a network id"),
        }
    }
}

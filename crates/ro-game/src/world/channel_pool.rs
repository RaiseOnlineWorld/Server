//! Channels opened and closed by load (Phase 8 Task 25, G-P8-17, K113 Q3): World applies
//! [`crate::channel_load::next_step`] to the zones it was given ([`super::WorldHandle::manage_channels`]),
//! after every message it handles.
//!
//! - **Open.** The channel's instance is started by the [`ChannelStarter`] on a blocking thread; World
//!   never waits for it. Until the start comes back the channel counts as open with free seats, so a
//!   second player at the limit opens nothing more. The started channel is opened like one of the boot
//!   ([`World::open_channel`]). A channel whose start failed leaves its zone's pool until the restart,
//!   with an `error` line, so a broken level is not started again and again.
//! - **Close.** A channel is closed in the same message that finds it empty long enough: from then on
//!   no selection, transfer or channel change can pick it, and nobody is moved. Its instance is then told
//!   to stop ([`InstanceInput::Shutdown`]); its supervisor reports the end as for every instance.
//! - The seats taken are the ones a selection counts: players in it, admissions in progress and live
//!   reservations (K34).
//! - **Stop.** When the server stops ([`World::stop_managing`], with the rooms), no channel opens or
//!   closes by load any more, and the instances of the channels opened by load are handed over to be
//!   stopped with the others; a start that comes back after it is stopped at once.
//!
//! - **A crash** (G-P8-24, K274 (3)). A channel whose instance panicked opens again by itself, in every zone,
//!   pooled or not: the same start as by load, a new instance with a new number. Its players come back from
//!   their last save (the panic disconnected them); the other channels are not touched. The brake is the
//!   held-back rule ([`super::hold`]): the character whose work broke the instance twice cannot enter
//!   again. A channel that panicked [`HELD_AFTER_PANICS`] times within [`PANIC_WINDOW`] without a character
//!   to blame (a bad row, a timer) stays closed until the restart, with an `error` line, so no loop of
//!   starts and panics runs (guessed; question P8-G24-1).
//!
//! Event and dungeon rooms are no channels of a pool and are never looked at here; a crashed room is not
//! opened again.

use super::channels::{ChannelKey, ChannelNo, ChannelOpen};
use super::hold::{HELD_AFTER_PANICS, PANIC_WINDOW};
use super::{Loaded, World};
use crate::channel_load::{ChannelPools, OpenChannel, Step, next_step};
use crate::instance::{
    ChannelStartError, ChannelStarter, InstanceHandle, InstanceId, InstanceInput,
};
use ro_db::CharacterRepo;
use ro_util::ZoneId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Instant;

/// World's side of the managed zones.
pub(super) struct ManagedChannels {
    /// Each managed zone's pool, ascending, without the channels whose start failed.
    pools: BTreeMap<ZoneId, Vec<ChannelNo>>,
    starter: Arc<dyn ChannelStarter>,
    /// The channels whose start is running.
    opening: BTreeSet<ChannelKey>,
    /// Since when each open channel of a managed zone has had no seat taken.
    empty_since: HashMap<InstanceId, Instant>,
    /// The instances of the channels opened by load or after a crash that are open: the boot does not
    /// know them.
    opened: BTreeSet<InstanceId>,
    /// The panics without a character to blame of the last [`PANIC_WINDOW`], by channel.
    blameless_crashes: HashMap<ChannelKey, Vec<Instant>>,
}

impl ManagedChannels {
    fn new(pools: ChannelPools) -> Self {
        let ChannelPools { zones, starter } = pools;
        let pools = zones
            .into_iter()
            .map(|(zone, mut channels)| {
                channels.sort_unstable();
                channels.dedup();
                (zone, channels)
            })
            .collect();
        Self {
            pools,
            starter,
            opening: BTreeSet::new(),
            empty_since: HashMap::new(),
            opened: BTreeSet::new(),
            blameless_crashes: HashMap::new(),
        }
    }

    /// Notes a panic of `key`'s instance at `now` that no character is blamed for. Whether the channel
    /// stays closed for it: the [`HELD_AFTER_PANICS`]-th within [`PANIC_WINDOW`].
    fn crashed_without_blame(&mut self, key: ChannelKey, now: Instant) -> bool {
        self.blameless_crashes.retain(|_, at| {
            at.retain(|at| now.saturating_duration_since(*at) < PANIC_WINDOW);
            !at.is_empty()
        });
        let crashes = self.blameless_crashes.entry(key).or_default();
        crashes.push(now);
        crashes.len() >= HELD_AFTER_PANICS
    }

    /// Takes `key` out of its zone's pool.
    fn drop_from_pool(&mut self, key: ChannelKey) {
        if let Some(pool) = self.pools.get_mut(&key.zone) {
            pool.retain(|channel| *channel != key.channel);
        }
    }
}

/// Tells an instance to stop, from a task of its own: World never awaits an instance queue. A closed
/// queue means the instance has ended already.
fn stop(handle: InstanceHandle) {
    tokio::spawn(async move {
        let _ = handle.tx.send(InstanceInput::Shutdown).await;
    });
}

impl<C: CharacterRepo + 'static> World<C> {
    /// From now on the channels of `pools`' zones open and close by load. A zone without an open
    /// channel opens its first one at once.
    pub(super) fn manage_channels(&mut self, pools: ChannelPools, now: Instant) {
        tracing::info!(
            zones = pools.zones.len(),
            "the channels of the pooled zones open and close by load"
        );
        self.managed_channels = Some(ManagedChannels::new(pools));
        self.review_channels(now);
    }

    /// One step per managed zone, if its load asks for one.
    pub(super) fn review_channels(&mut self, now: Instant) {
        let Some(mut managed) = self.managed_channels.take() else {
            return;
        };
        let taken = self.seats_taken(&managed, now);
        managed.empty_since = taken
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(id, _)| {
                let since = managed.empty_since.get(id).copied().unwrap_or(now);
                (*id, since)
            })
            .collect();
        let zones: Vec<ZoneId> = managed.pools.keys().copied().collect();
        for zone in zones {
            match self.zone_step(&managed, &taken, zone, now) {
                Some(Step::Open(channel)) => {
                    self.start_channel(
                        &mut managed,
                        ChannelKey::new(zone, channel),
                        "opening a channel: every open channel of its zone is at its load limit",
                    );
                }
                Some(Step::Close(channel)) => {
                    self.close_idle(&mut managed, ChannelKey::new(zone, channel), now);
                }
                None => {}
            }
        }
        self.managed_channels = Some(managed);
    }

    /// The seats taken in every open channel of a managed zone, counted in one pass.
    fn seats_taken(&self, managed: &ManagedChannels, now: Instant) -> HashMap<InstanceId, u32> {
        let mut taken: HashMap<InstanceId, u32> = self
            .registry
            .iter()
            .filter(|registered| managed.pools.contains_key(&registered.zone()))
            .map(|registered| {
                let id = registered.handle.id;
                let reserved = self
                    .tickets
                    .count_for(id, now)
                    .saturating_add(self.teleport_hashes.count_for(id, now));
                (id, u32::try_from(reserved).unwrap_or(u32::MAX))
            })
            .collect();
        let holders = self
            .in_game
            .values()
            .map(|player| player.instance)
            .chain(self.joining.values().map(|joining| joining.ticket.instance));
        for instance in holders {
            if let Some(count) = taken.get_mut(&instance) {
                *count = count.saturating_add(1);
            }
        }
        taken
    }

    /// What `zone`'s load asks for now.
    fn zone_step(
        &self,
        managed: &ManagedChannels,
        taken: &HashMap<InstanceId, u32>,
        zone: ZoneId,
        now: Instant,
    ) -> Option<Step> {
        let pool = managed.pools.get(&zone)?;
        let mut open: Vec<OpenChannel> = self
            .registry
            .of_zone(zone)
            .filter(|registered| pool.contains(&registered.key().channel))
            .map(|registered| {
                let id = registered.handle.id;
                OpenChannel {
                    channel: registered.key().channel,
                    seats: registered.capacity,
                    taken: taken.get(&id).copied().unwrap_or(0),
                    empty_since: managed.empty_since.get(&id).copied(),
                }
            })
            .collect();
        // A channel being started has every seat free: the seats it will get are not known yet, so
        // World's default stands for them.
        open.extend(
            managed
                .opening
                .iter()
                .filter(|key| key.zone == zone)
                .map(|key| OpenChannel {
                    channel: key.channel,
                    seats: self.capacity.max(1),
                    taken: 0,
                    empty_since: None,
                }),
        );
        next_step(pool, &open, now)
    }

    /// Starts `key`'s instance off World's task, `why` it opens; the result comes back as
    /// [`Loaded::Channel`].
    fn start_channel(&self, managed: &mut ManagedChannels, key: ChannelKey, why: &'static str) {
        managed.opening.insert(key);
        tracing::info!(zone_id = key.zone.0, channel = key.channel.get(), "{why}");
        let starter = Arc::clone(&managed.starter);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            let started = match tokio::task::spawn_blocking(move || starter.start(key)).await {
                Ok(started) => started,
                Err(error) => Err(ChannelStartError::Start(format!(
                    "the start of the instance ended without an answer: {error}"
                ))),
            };
            // A closed queue means World has ended; a started instance then ends with its handle.
            let _ = loads
                .send(Loaded::Channel {
                    key,
                    started: Box::new(started),
                })
                .await;
        });
    }

    /// The start of `key` came back.
    pub(super) fn on_channel_started(
        &mut self,
        key: ChannelKey,
        started: Result<ChannelOpen, ChannelStartError>,
    ) {
        let Some(managed) = self.managed_channels.as_mut() else {
            // The server stops: nothing opens any more, and nobody but World knows the instance.
            if let Ok(open) = started {
                tracing::info!(
                    instance_id = open.handle.id.0,
                    zone_id = key.zone.0,
                    channel = key.channel.get(),
                    "a channel started while the server stops: its instance stops"
                );
                stop(open.handle);
            }
            return;
        };
        managed.opening.remove(&key);
        let failed = match started {
            Ok(open) if open.entry.key == key => {
                let handle = open.handle.clone();
                match self.open_channel(open) {
                    Ok(()) => {
                        if let Some(managed) = self.managed_channels.as_mut() {
                            managed.opened.insert(handle.id);
                        }
                        return;
                    }
                    Err(error) => {
                        stop(handle);
                        error.to_string()
                    }
                }
            }
            Ok(open) => {
                stop(open.handle);
                format!(
                    "the starter answered with channel {} of zone {}",
                    open.entry.key.channel, open.entry.key.zone.0
                )
            }
            Err(error) => error.to_string(),
        };
        tracing::error!(
            zone_id = key.zone.0,
            channel = key.channel.get(),
            error = %failed,
            "a channel did not open by load; it is not tried again until the restart"
        );
        if let Some(managed) = self.managed_channels.as_mut() {
            managed.drop_from_pool(key);
        }
    }

    /// Channel `key`, whose instance `id` panicked at `now`, opens again (K274 (3), G-P8-24): `blamed` says
    /// whether a character's work broke it (World holds that one back). Without a starter (World was given
    /// none: tests, or the server stops) the channel stays closed.
    pub(super) fn reopen_crashed(
        &mut self,
        key: ChannelKey,
        id: InstanceId,
        blamed: bool,
        now: Instant,
    ) {
        let Some(mut managed) = self.managed_channels.take() else {
            tracing::error!(
                zone_id = key.zone.0,
                channel = key.channel.get(),
                "a crashed channel stays closed: no starter (the server stops)"
            );
            return;
        };
        managed.opened.remove(&id);
        managed.empty_since.remove(&id);
        let already = managed.opening.contains(&key) || self.registry.by_key(key).is_some();
        if !blamed && managed.crashed_without_blame(key, now) {
            tracing::error!(
                zone_id = key.zone.0,
                channel = key.channel.get(),
                panics = HELD_AFTER_PANICS,
                window_s = PANIC_WINDOW.as_secs(),
                "a channel crashed again with nobody to blame; it stays closed until the restart"
            );
            managed.drop_from_pool(key);
        } else if !already {
            self.start_channel(
                &mut managed,
                key,
                "opening a crashed channel again; its players come back from their last save",
            );
        }
        self.managed_channels = Some(managed);
    }

    /// The server stops: no channel opens or closes by load from now on. Returns the instances of the
    /// channels opened by load that are open, to be stopped like every other instance (the boot's own
    /// channels are the caller's).
    pub(in crate::world) fn stop_managing(&mut self) -> Vec<InstanceHandle> {
        let Some(managed) = self.managed_channels.take() else {
            return Vec::new();
        };
        managed
            .opened
            .iter()
            .filter_map(|id| self.registry.get(*id).map(|r| r.handle.clone()))
            .collect()
    }

    /// Closes `key`, which has been empty long enough, and stops its instance.
    fn close_idle(&mut self, managed: &mut ManagedChannels, key: ChannelKey, now: Instant) {
        let Some(handle) = self.registry.by_key(key).map(|r| r.handle.clone()) else {
            return;
        };
        match self.close_channel(key, now) {
            Ok(()) => {
                managed.empty_since.remove(&handle.id);
                managed.opened.remove(&handle.id);
                tracing::info!(
                    instance_id = handle.id.0,
                    zone_id = key.zone.0,
                    channel = key.channel.get(),
                    "channel closed by load: it stayed empty; its instance stops"
                );
                stop(handle);
            }
            // The count above said empty; whatever holds it now keeps it open.
            Err(error) => tracing::debug!(%error, "an empty channel was not closed"),
        }
    }
}

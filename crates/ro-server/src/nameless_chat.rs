//! The castle war's nameless chat (P11-100, RE 195fdbf56, `docs/phase-11/re-p11-100-castlewar-chat-names.md` on
//! phase-4-item): names are hidden on `L_CastleDefenceWar` (PN 10.0.0), and the client's chat widget shows a line's
//! `PlayerName` as it is, so the server sends the lines of that place without a name (`ro_social` `chat/lines.rs`).
//!
//! The war is fought in a room of its own on its event level (K399 (1)); a room of the war's zone lives only while the
//! war is prepared or fought, and the zone's channels stay Narungard's. So the nameless instances are the open rooms
//! of the zones of the castle war events, refreshed every [`NAMELESS_REFRESH`] from World's places (`guessed`: the
//! preparation counts as the war, and a line may keep its name up to that long after the room opened). The chat asks
//! [`ro_social::ChatDirectory::is_nameless`], which reads the last set without waiting.

use std::collections::BTreeSet;
use std::time::Duration;

use ro_content::Content;
use ro_content::event::definition::EventModuleKind;
use ro_game::world::{WorldError, WorldHandle};
use ro_util::ZoneId;
use tokio::sync::watch;

use crate::logging::subsystem;

/// How often the nameless rooms are looked up (`guessed`).
pub const NAMELESS_REFRESH: Duration = Duration::from_secs(5);

/// The zones of the castle war events of `content`.
pub fn war_zones(content: &Content) -> BTreeSet<ZoneId> {
    content
        .events
        .definitions()
        .filter(|definition| definition.module == EventModuleKind::CastleWar)
        .filter_map(|definition| definition.zone)
        .collect()
}

/// The instances of `places` (instance id, zone, whether it is a room) whose lines go nameless: the rooms of `zones`.
pub fn nameless_of(
    places: impl IntoIterator<Item = (u32, ZoneId, bool)>,
    zones: &BTreeSet<ZoneId>,
) -> BTreeSet<u32> {
    places
        .into_iter()
        .filter(|(_, zone, is_room)| *is_room && zones.contains(zone))
        .map(|(instance, _, _)| instance)
        .collect()
}

/// Starts the task that keeps `nameless` current; it ends when World closes or nobody reads the set any more. Without
/// a castle war event it does nothing.
pub fn spawn_nameless_watch(
    world: WorldHandle,
    zones: BTreeSet<ZoneId>,
    nameless: watch::Sender<BTreeSet<u32>>,
) -> Option<tokio::task::JoinHandle<()>> {
    if zones.is_empty() {
        return None;
    }
    Some(tokio::spawn(async move {
        let mut every = tokio::time::interval(NAMELESS_REFRESH);
        every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            every.tick().await;
            if nameless.is_closed() {
                return;
            }
            let places = match world.places().await {
                Ok(places) => places,
                Err(WorldError::Closed) => return,
                Err(error) => {
                    tracing::warn!(target: subsystem::SOCIAL, %error, "the castle war's rooms are not known");
                    continue;
                }
            };
            let now = nameless_of(
                places
                    .iter()
                    .map(|place| (place.handle.id.0, place.zone, place.room.is_some())),
                &zones,
            );
            nameless.send_if_modified(|known| {
                if *known == now {
                    return false;
                }
                *known = now;
                true
            });
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASTLE: ZoneId = ZoneId(5000);
    const DORION: ZoneId = ZoneId(1000);

    /// The castle war's room goes nameless; the war zone's channels (Narungard) and another zone's room do not.
    #[test]
    fn only_the_rooms_of_the_war_zone_go_nameless() {
        let zones = BTreeSet::from([CASTLE]);
        let places = [
            (1, CASTLE, false),
            (2, CASTLE, true),
            (3, DORION, true),
            (4, DORION, false),
        ];
        assert_eq!(nameless_of(places, &zones), BTreeSet::from([2]));
        assert_eq!(
            nameless_of(places, &BTreeSet::new()),
            BTreeSet::new(),
            "no war, no nameless room"
        );
    }
}

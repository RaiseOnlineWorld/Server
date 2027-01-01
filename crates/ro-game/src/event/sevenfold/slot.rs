//! A monster slot of Sevenfold held by both nations (WP-5.7; official staff post F 22130, 2025-12-04): when living
//! players of both nations stand in one of the monster slots for longer than `EventSevenfoldContestMs`, its monster
//! takes no damage (it still hits); it takes damage again as soon as one nation has nobody left in the slot. Dead
//! players do not count. Read-only: the caller feeds what it counted in the tick and applies the answer (R-ARCH-2).
//!
//! **The area of a slot** (RE A7, `docs/phase-11/re-p11-a7-sevenfold-slots.md` and `re-p11-a7-sevenfold-slots-live.md`
//! on phase-4-item, 2026-12-30): every monster slot of `L_SevenFold` is a `BP_SpawnerSlot_C`, and its area is the
//! slot's `SlotRadius` sphere, whose radius is the slot's `Radius` (200 uu on every slot, live and in the level
//! export). So a player holds a slot while its middle lies within the slot's spawn radius of the slot's place
//! ([`SlotArea`]), measured in three dimensions as a sphere is. The seven monsters 84001-84007 (Oakenna, Slythera,
//! Aqualon, Nightwatcher, Nysira, Kalemor, Lightwarden) stand on 46 of the level's 47 slots; the 47th holds DarKhan
//! 84008 (RegTime 10800). That DarKhan's slot follows the rule too is `guessed`: the forum names the seven monsters'
//! slots, and nothing in the level sets DarKhan's apart but its time.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::{Nation, SpawnPointId};

/// The living players of each nation inside one slot, as the caller counted them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SlotPresence {
    /// Living players of the first nation.
    pub karus: u32,
    /// Living players of the second nation.
    pub elmorad: u32,
}

impl SlotPresence {
    /// Whether both nations have somebody alive in the slot.
    pub const fn is_contested(self) -> bool {
        self.karus > 0 && self.elmorad > 0
    }
}

/// One monster slot: since when both nations hold it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContestedSlot {
    since: Option<Instant>,
}

impl ContestedSlot {
    /// The slot after `presence` was counted at `now`, and whether its monster takes no damage now: both nations
    /// held it without a break for longer than `contest`.
    #[must_use]
    pub fn observe(self, presence: SlotPresence, now: Instant, contest: Duration) -> (Self, bool) {
        if !presence.is_contested() {
            return (Self { since: None }, false);
        }
        let since = self.since.unwrap_or(now);
        let is_protected = now.saturating_duration_since(since) > contest;
        (Self { since: Some(since) }, is_protected)
    }
}

/// The area of one slot: the slot's `SlotRadius` sphere (RE A7), its centre the slot's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlotArea {
    /// The slot's place, cm.
    pub center_cm: Vec3,
    /// The slot's radius (`Radius`, the sphere's `SphereRadius`), cm.
    pub radius_cm: f32,
}

impl SlotArea {
    /// Whether `at` lies in the sphere, its surface included. A radius that is not a positive number holds nothing.
    pub fn holds(&self, at: Vec3) -> bool {
        self.radius_cm > 0.0
            && at.distance_squared(self.center_cm) <= self.radius_cm * self.radius_cm
    }

    /// The living players of each nation in the area; `living` lists each living player's place and nation once.
    pub fn presence<'a>(
        &self,
        living: impl IntoIterator<Item = &'a (Vec3, Nation)>,
    ) -> SlotPresence {
        let mut presence = SlotPresence::default();
        for (at, nation) in living {
            if !self.holds(*at) {
                continue;
            }
            match nation {
                Nation::Karus => presence.karus = presence.karus.saturating_add(1),
                Nation::Elmorad => presence.elmorad = presence.elmorad.saturating_add(1),
                Nation::All | Nation::None => {}
            }
        }
        presence
    }
}

/// Every monster slot of a Sevenfold instance whose monster stands: since when each is held by both nations, and
/// which monsters take no damage now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotWatch {
    slots: BTreeMap<SpawnPointId, ContestedSlot>,
    protected: BTreeSet<SpawnPointId>,
}

impl SlotWatch {
    /// One look at `now`: `standing` are the slots whose monster stands, with their areas; `living` the living
    /// players' places and nations. A slot that is not among `standing` (its monster died) starts anew.
    pub fn observe(
        &mut self,
        standing: impl IntoIterator<Item = (SpawnPointId, SlotArea)>,
        living: &[(Vec3, Nation)],
        now: Instant,
        contest: Duration,
    ) {
        let mut slots = BTreeMap::new();
        let mut protected = BTreeSet::new();
        for (point, area) in standing {
            let before = self.slots.get(&point).copied().unwrap_or_default();
            let (slot, is_protected) = before.observe(area.presence(living), now, contest);
            if is_protected {
                protected.insert(point.clone());
            }
            slots.insert(point, slot);
        }
        self.slots = slots;
        self.protected = protected;
    }

    /// Whether the monster of the slot `point` takes no damage now.
    pub fn protects(&self, point: &SpawnPointId) -> bool {
        self.protected.contains(point)
    }

    /// Forgets every slot (the instance is no Sevenfold one, or holds no slot).
    pub fn clear(&mut self) {
        self.slots.clear();
        self.protected.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTEST: Duration = Duration::from_secs(60);

    fn both() -> SlotPresence {
        SlotPresence {
            karus: 2,
            elmorad: 1,
        }
    }

    #[test]
    fn a_slot_held_by_both_nations_for_over_a_minute_protects_its_monster() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let (slot, protected) = ContestedSlot::default().observe(both(), at(0), CONTEST);
        assert!(!protected);
        let (slot, protected) = slot.observe(both(), at(60), CONTEST);
        assert!(!protected, "a minute is not more than a minute");
        let (slot, protected) = slot.observe(both(), at(61), CONTEST);
        assert!(protected);
        // One nation leaves wholly: the monster takes damage again, and the minute starts anew.
        let alone = SlotPresence {
            karus: 3,
            elmorad: 0,
        };
        let (slot, protected) = slot.observe(alone, at(62), CONTEST);
        assert!(!protected);
        let (slot, protected) = slot.observe(both(), at(63), CONTEST);
        assert!(!protected);
        let (_, protected) = slot.observe(both(), at(124), CONTEST);
        assert!(protected);
    }

    #[test]
    fn one_nation_alone_never_protects_the_monster() {
        let start = Instant::now();
        let mut slot = ContestedSlot::default();
        for seconds in [0, 61, 3_600] {
            let alone = SlotPresence {
                karus: 0,
                elmorad: 8,
            };
            let (next, protected) =
                slot.observe(alone, start + Duration::from_secs(seconds), CONTEST);
            assert!(!protected);
            slot = next;
        }
    }

    fn point(name: &str) -> SpawnPointId {
        SpawnPointId {
            level_path: "/Game/Maps/SevenFold/L_SevenFold".to_owned(),
            slot_object_name: name.to_owned(),
        }
    }

    /// RE A7: the 200 uu sphere of a slot.
    const AREA: SlotArea = SlotArea {
        center_cm: Vec3::new(-18_532.0, 30_285.0, 1_000.0),
        radius_cm: 200.0,
    };

    #[test]
    fn a_slot_holds_who_stands_in_its_sphere_and_counts_each_nation() {
        let center = AREA.center_cm;
        let living = [
            (center, Nation::Karus),
            (center + Vec3::new(200.0, 0.0, 0.0), Nation::Karus),
            (center + Vec3::new(0.0, 120.0, 160.0), Nation::Elmorad),
            // Just outside, and above it: a sphere, not a circle on the ground.
            (center + Vec3::new(0.0, 200.5, 0.0), Nation::Elmorad),
            (center + Vec3::new(0.0, 0.0, 250.0), Nation::Elmorad),
            (center, Nation::None),
        ];
        assert_eq!(
            AREA.presence(&living),
            SlotPresence {
                karus: 2,
                elmorad: 1
            }
        );
        let nothing = SlotArea {
            radius_cm: 0.0,
            ..AREA
        };
        assert_eq!(nothing.presence(&living), SlotPresence::default());
    }

    #[test]
    fn the_watch_protects_a_monster_whose_slot_both_nations_held_over_the_contest() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let held = [
            (AREA.center_cm, Nation::Karus),
            (AREA.center_cm, Nation::Elmorad),
        ];
        let far = SlotArea {
            center_cm: Vec3::new(0.0, 0.0, 0.0),
            radius_cm: 200.0,
        };
        let standing = || [(point("Turtle112_0"), AREA), (point("Turtle112_22"), far)];
        let mut watch = SlotWatch::default();
        watch.observe(standing(), &held, at(0), CONTEST);
        watch.observe(standing(), &held, at(61), CONTEST);
        assert!(watch.protects(&point("Turtle112_0")));
        assert!(
            !watch.protects(&point("Turtle112_22")),
            "nobody stands there"
        );
        // The monster dies: its slot is not standing, and its next body starts anew.
        watch.observe([(point("Turtle112_22"), far)], &held, at(62), CONTEST);
        assert!(!watch.protects(&point("Turtle112_0")));
        watch.observe(standing(), &held, at(63), CONTEST);
        assert!(!watch.protects(&point("Turtle112_0")), "a new minute");
        watch.observe(standing(), &held, at(124), CONTEST);
        assert!(watch.protects(&point("Turtle112_0")));
        watch.clear();
        assert!(!watch.protects(&point("Turtle112_0")));
    }
}

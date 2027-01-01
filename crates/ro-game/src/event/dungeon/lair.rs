//! Dragon's Lair's key gates and its elevator (K415 (8), K416; RE 638859d9b
//! `docs/phase-11/re-p11-b17-5-dragonslair-keys.md`, A6 `docs/phase-11/re-p11-a6-dragonslair-timed-doors.md`, both on
//! phase-4-item; `docs/phase-11/dragons-lair-key-gates.md`).
//!
//! **What is known.** A gate takes one "Missing Bones" ([`MISSING_BONES`]) from the bag of the player who opens it
//! (K416 (1)). The player walks up to the world object and the client sends `ServerRecvObjeTrigger` with the actor it
//! touched and nothing else; the client checks no key and holds no count, so the server validates and takes the key
//! (RE 638859d9b Q1, Q2). A gate's success brings the next section: `EventRoom_Dungeon_C` force-spawns its switched-off
//! slots, the region mechanism of A6 (RE 638859d9b Q3). "Missing Mechanical Part" ([`MISSING_MECHANICAL_PART`])
//! works the elevator, a move of position (K416 (2)). The second "Missing Bones" 800010020 has no source in any shipped
//! table (no drop, exchange, quest or craft row): nothing here takes or gives it.
//!
//! **Counted from the map** (K416 (2); the level Dragon's Lair borrows, `L_ClanDungeon`, K316): its slot names carry
//! their section's number ([`stage_of`]: `1Nd…`, `2nd…`/`2Box…`, `3nd…`, `4nd…`, `6nd…`). Only the two key slots of
//! section 1 (`1NdKey1` 90001-90004 and 90060, `1NdKey2` 90005-90008 and 90061) hold the monsters that drop Missing
//! Bones, and only the box points of section 2 (`2Box…`, Scared Rae 90027/90028) hold the ones that drop the part
//! (RATE_INFO_MONSTER). So the map asks for one gate, at the end of section 1, which brings section 2 (the level's only
//! switched-off slot is section 2's `2ndBoss`), and for one elevator, in section 2 ([`plan`]).
//!
//! **Open** (R-PROTO-1; `docs/phase-11/open-list.md`): the world object the player clicks. `L_ClanDungeon` places no
//! gate, door, elevator or trigger actor (A6: 478 exports, none of them), Dragon's Lair's own level is not shipped, and
//! the client's Blueprints name no class for them (RE 638859d9b Q1): so neither the actor (its class, a spawner of it,
//! or a placed one), nor where it stands, nor the elevator's destination is known. A room therefore has no device
//! ([`LairRoom::default`]) and every use is refused as before; the rest (the check, the key, what a gate brings, the
//! move) waits for those values.
//!
//! **Guessed** (`docs/phase-8/guessed-values.md`, section "Dragon's Lair key gates"): the reach ([`REACH_CM`]); a gate
//! opens once a run and a second use takes no key; the elevator moves its user alone (RE 638859d9b says "the party",
//! untraced); a refusal of our own (the gate is open, no destination) shows the client's "object destroyed" message.
//!
//! Pure: the instance takes the key and spawns or moves.

use std::collections::BTreeSet;

use glam::Vec3;
use ro_protocol::enums::EObjectErrorMessageType;
use ro_util::{ItemId, ZoneId};

use super::objects::{ObjectRefusal, ObjectRule, ObjectState, ObjectUser, check_use};

/// Dragon's Lair (`DT_DungeonInfoDB` row 2, zone 15500; RE P9-016).
pub const ZONE: ZoneId = ZoneId(15_500);

/// "Missing Bones": "Missing part of the skeleton to activate the gate." (ITEMEXT_22, Kind 104, countable); dropped by
/// 90001-90008, 90060 and 90061 (RATE_INFO_MONSTER; RE 638859d9b).
pub const MISSING_BONES: ItemId = ItemId(800_010_010);

/// "Missing Mechanical Part": "Missing part of the mechanical system for the elevator." (ITEMEXT_22, Kind 104);
/// dropped by Scared Rae 90027 and 90028 (RATE_INFO_MONSTER; RE 638859d9b).
pub const MISSING_MECHANICAL_PART: ItemId = ItemId(800_010_030);

/// How near a device the player must stand, cm (`guessed`: the level's NPCs are clicked from 1000, `NpcClickMesafe`).
pub const REACH_CM: u32 = 1_000;

/// The marker after a section's number in a slot name (`1NdKey1`, `2ndBoss`, `3ndBoss2`).
const STAGE_MARKER: &str = "nd";

/// The marker after section 2's number in the names of its box points (`2Box1`, `2Box3_7`).
const BOX_MARKER: &str = "Box";

/// The marker of the key slots in a slot name (`1NdKey1`, `1NdKey2`).
const KEY_MARKER: &str = "Key";

/// The section a slot of the borrowed level belongs to by its name: `1NdKey1` 1, `2ndBoss` and `2Box1` 2, `3ndBoss2`
/// 3, `4ndZehir10` 4, `6ndBoss` 6. A name without a number and its marker (`DGolem1`) carries none.
pub fn stage_of(slot_object_name: &str) -> Option<u8> {
    let mut chars = slot_object_name.chars();
    let digit = chars.next()?.to_digit(10)?;
    let rest = chars.as_str();
    let has_marker = rest
        .get(..STAGE_MARKER.len())
        .is_some_and(|marker| marker.eq_ignore_ascii_case(STAGE_MARKER))
        || rest.starts_with(BOX_MARKER);
    if !has_marker {
        return None;
    }
    u8::try_from(digit).ok()
}

/// A device of the lair.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LairDevice {
    /// A gate of the skeleton: one Missing Bones; its use brings the switched-off slots of the section `opens`.
    Gate {
        /// The section it brings.
        opens: u8,
    },
    /// The elevator of the section `stage`: one Missing Mechanical Part; its use moves the user to `to`. `None`: the
    /// destination is not known (open), and the elevator takes nothing. RE 134783bb1: the official elevator is the
    /// `Asansor` moving platform, which the server moves with every player standing on it, not a teleport; the move
    /// to `to` is therefore guessed and stays unwired (no device is placed and no `to` is known, P11-109).
    Elevator {
        /// The section it stands in.
        stage: u8,
        /// Where it takes its user.
        to: Option<Vec3>,
    },
}

impl LairDevice {
    /// The key it takes.
    pub const fn key(self) -> ItemId {
        match self {
            Self::Gate { .. } => MISSING_BONES,
            Self::Elevator { .. } => MISSING_MECHANICAL_PART,
        }
    }
}

/// The devices the borrowed level's slots ask for, in their order (K416 (2)): a gate after each section that has a key
/// slot (`<n>NdKey…`), bringing the next section the names carry; an elevator in each section that has box points
/// (`<n>Box…`), whose destination the names do not give.
pub fn plan<'a>(slot_object_names: impl IntoIterator<Item = &'a str>) -> Vec<LairDevice> {
    let mut stages = BTreeSet::new();
    let mut keyed = BTreeSet::new();
    let mut boxed = BTreeSet::new();
    for name in slot_object_names {
        let Some(stage) = stage_of(name) else {
            continue;
        };
        stages.insert(stage);
        if name.contains(KEY_MARKER) {
            keyed.insert(stage);
        }
        if name
            .get(1..)
            .is_some_and(|rest| rest.starts_with(BOX_MARKER))
        {
            boxed.insert(stage);
        }
    }
    let mut devices = Vec::new();
    for stage in stages.iter().copied() {
        if keyed.contains(&stage)
            && let Some(next) = stages.range(stage.saturating_add(1)..).next()
        {
            devices.push(LairDevice::Gate { opens: *next });
        }
        if boxed.contains(&stage) {
            devices.push(LairDevice::Elevator { stage, to: None });
        }
    }
    devices
}

/// A device that stands in a room: the actor the client names (its NetGUID) and where it stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedDevice {
    /// The actor's NetGUID, as `ServerRecvObjeTrigger.TriggerActor` names it.
    pub actor: u64,
    /// Where it stands.
    pub position: Vec3,
    /// What it is.
    pub device: LairDevice,
}

/// What a use does once its key is taken.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LairOutcome {
    /// The switched-off slots of this section come.
    OpenStage(u8),
    /// The user moves here.
    Move(Vec3),
}

/// A use that may go ahead: the key to take, then the outcome.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LairUse {
    /// The key it takes, one piece.
    pub key: ItemId,
    /// What it does then.
    pub outcome: LairOutcome,
}

/// Why a device is not used. Nothing changed, and no key was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LairRefusal {
    /// The room has no device of that actor.
    #[error("no such device")]
    NoSuchDevice,
    /// The gate was opened already.
    #[error("the gate is open")]
    Opened,
    /// The elevator's destination is not known.
    #[error("the elevator has no destination")]
    NoDestination,
    /// The object's own conditions.
    #[error(transparent)]
    Object(ObjectRefusal),
}

impl LairRefusal {
    /// `Client_ObjectEventLogMessage.errType`; ours show "object destroyed" (`guessed`), `None` = a chat line.
    pub const fn code(self) -> Option<EObjectErrorMessageType> {
        match self {
            Self::NoSuchDevice | Self::Opened | Self::NoDestination => {
                Some(EObjectErrorMessageType::ObjectHasBeenDestoreyed)
            }
            Self::Object(refusal) => refusal.code(),
        }
    }
}

/// The devices of one run of the lair, and the gates opened.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LairRoom {
    devices: Vec<PlacedDevice>,
    /// The sections a gate brought.
    opened: BTreeSet<u8>,
}

impl LairRoom {
    /// A room with `devices`.
    pub fn new(devices: Vec<PlacedDevice>) -> Self {
        Self {
            devices,
            opened: BTreeSet::new(),
        }
    }

    /// The device of `actor`.
    pub fn device_of(&self, actor: u64) -> Option<&PlacedDevice> {
        self.devices.iter().find(|placed| placed.actor == actor)
    }

    /// Whether `user` may use the device of `actor` now; answers the key to take and the outcome.
    ///
    /// # Errors
    /// [`LairRefusal`]: the device, then its own state, then the object's conditions (reach, the key).
    pub fn check(&self, actor: u64, user: &ObjectUser) -> Result<LairUse, LairRefusal> {
        let placed = self.device_of(actor).ok_or(LairRefusal::NoSuchDevice)?;
        let outcome = match placed.device {
            LairDevice::Gate { opens } if self.opened.contains(&opens) => {
                return Err(LairRefusal::Opened);
            }
            LairDevice::Gate { opens } => LairOutcome::OpenStage(opens),
            LairDevice::Elevator { to: Some(to), .. } => LairOutcome::Move(to),
            LairDevice::Elevator { to: None, .. } => return Err(LairRefusal::NoDestination),
        };
        let key = placed.device.key();
        let object = ObjectState {
            position: placed.position,
            is_gone: false,
            rule: ObjectRule {
                reach_cm: REACH_CM,
                item: Some(key),
                minimum_level: 0,
                minimum_gear_score: 0,
            },
        };
        check_use(&object, user).map_err(LairRefusal::Object)?;
        Ok(LairUse { key, outcome })
    }

    /// The gate that brings `stage` was opened (its key is taken); `false` when it was open already.
    pub fn open(&mut self, stage: u8) -> bool {
        self.opened.insert(stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 29 `dungeonSpawner_C` and 10 `bossSpawner_C` slot names of `L_ClanDungeon` (level export of build
    /// 2026-12-23).
    const LEVEL: [&str; 39] = [
        "1NdKey1",
        "1NdKey2",
        "2ndBoss",
        "3ndBoss",
        "3ndBoss2",
        "3ndBoss3_4",
        "4ndBoss",
        "4ndZehir10",
        "4ndZehir11",
        "4ndZehir3",
        "4ndZehir4_1",
        "4ndZehir5_3",
        "4ndZehir6_5",
        "4ndZehir7_7",
        "4ndZehir8_9",
        "4ndZehir9_11",
        "6ndBoss",
        "DGolem1",
        "DGolem10",
        "DGolem11",
        "DGolem12",
        "DGolem2",
        "DGolem3",
        "DGolem4",
        "DGolem5",
        "DGolem6",
        "DGolem7",
        "DGolem8",
        "DGolem9",
        "2Box1",
        "2Box1_5",
        "2Box1_6",
        "2Box1_7",
        "2Box2",
        "2Box3",
        "2Box3_5",
        "2Box3_6",
        "2Box3_7",
        "2Box4",
    ];

    const GATE: u64 = 41;
    const LIFT: u64 = 42;
    const UP: Vec3 = Vec3::new(1_207.0, 35_565.0, 3_410.0);

    fn user() -> ObjectUser {
        ObjectUser {
            position: Vec3::new(500.0, 0.0, 0.0),
            level: 1,
            gear_score: 0,
            holds_item: true,
        }
    }

    fn room(to: Option<Vec3>) -> LairRoom {
        LairRoom::new(vec![
            PlacedDevice {
                actor: GATE,
                position: Vec3::ZERO,
                device: LairDevice::Gate { opens: 2 },
            },
            PlacedDevice {
                actor: LIFT,
                position: Vec3::ZERO,
                device: LairDevice::Elevator { stage: 2, to },
            },
        ])
    }

    /// K416 (2): the sections are read off the slot names; a name without its section's marker carries none.
    #[test]
    fn the_slot_names_carry_their_section() {
        let stages: BTreeSet<u8> = LEVEL.iter().filter_map(|name| stage_of(name)).collect();
        assert_eq!(stages.into_iter().collect::<Vec<_>>(), [1, 2, 3, 4, 6]);
        for (name, stage) in [
            ("1NdKey1", Some(1)),
            ("2ndBoss", Some(2)),
            ("2Box3_7", Some(2)),
            ("3ndBoss3_4", Some(3)),
            ("4ndZehir10", Some(4)),
            ("6ndBoss", Some(6)),
            ("DGolem1", None),
            ("1Goblinler", None),
            ("2", None),
            ("", None),
            ("And", None),
        ] {
            assert_eq!(stage_of(name), stage, "{name:?}");
        }
        let without: Vec<&str> = LEVEL
            .iter()
            .copied()
            .filter(|name| stage_of(name).is_none())
            .collect();
        assert_eq!(without.len(), 12, "vacuum guard: the twelve DGolem slots");
        assert!(without.iter().all(|name| name.starts_with("DGolem")));
    }

    /// K416 (2): the borrowed level asks for one gate, after section 1 (its key slots), bringing section 2, and one
    /// elevator, in section 2 (its box points), whose destination it does not give.
    #[test]
    fn the_map_asks_for_one_gate_and_one_elevator() {
        assert_eq!(
            plan(LEVEL),
            [
                LairDevice::Gate { opens: 2 },
                LairDevice::Elevator { stage: 2, to: None },
            ]
        );
        // A key slot in the last section has no section to bring; a level without keys or boxes asks for nothing.
        assert_eq!(
            plan(["1NdKey1", "6ndBoss", "6NdKey"]),
            [LairDevice::Gate { opens: 6 }]
        );
        assert!(plan(["DGolem1", "3ndBoss"]).is_empty());
        assert!(plan([]).is_empty());
    }

    /// K416 (1): the gate takes one Missing Bones and brings its section; the elevator one Missing Mechanical Part.
    #[test]
    fn each_device_takes_its_key() {
        let room = room(Some(UP));
        assert_eq!(
            room.check(GATE, &user()),
            Ok(LairUse {
                key: MISSING_BONES,
                outcome: LairOutcome::OpenStage(2),
            })
        );
        assert_eq!(
            room.check(LIFT, &user()),
            Ok(LairUse {
                key: MISSING_MECHANICAL_PART,
                outcome: LairOutcome::Move(UP),
            })
        );
        assert_eq!(LairDevice::Gate { opens: 2 }.key(), ItemId(800_010_010));
        assert_eq!(
            LairDevice::Elevator { stage: 2, to: None }.key(),
            ItemId(800_010_030)
        );
    }

    /// R-PROTO-7: an actor the room does not have, a gate opened already, an elevator without a destination, too far,
    /// no key: refused, nothing taken.
    #[test]
    fn every_refusal_takes_nothing() {
        let mut open = room(None);
        assert!(open.open(2));
        assert!(!open.open(2), "a gate opens once");
        let far = ObjectUser {
            position: Vec3::new(1_000.5, 0.0, 0.0),
            ..user()
        };
        let empty = ObjectUser {
            holds_item: false,
            ..user()
        };
        let cases = [
            (room(None).check(43, &user()), LairRefusal::NoSuchDevice),
            (open.check(GATE, &user()), LairRefusal::Opened),
            (room(None).check(LIFT, &user()), LairRefusal::NoDestination),
            (
                room(None).check(GATE, &far),
                LairRefusal::Object(ObjectRefusal::Distance),
            ),
            (
                room(None).check(GATE, &empty),
                LairRefusal::Object(ObjectRefusal::Item),
            ),
            (
                room(Some(UP)).check(LIFT, &empty),
                LairRefusal::Object(ObjectRefusal::Item),
            ),
        ];
        for (index, (answer, refusal)) in cases.iter().enumerate() {
            assert_eq!(*answer, Err(*refusal), "case {index}");
        }
        assert_eq!(cases.len(), 6, "vacuum guard");
        assert_eq!(
            LairRefusal::Object(ObjectRefusal::Item).code(),
            Some(EObjectErrorMessageType::RequiredUseItemNotFound)
        );
        assert_eq!(
            LairRefusal::Opened.code(),
            Some(EObjectErrorMessageType::ObjectHasBeenDestoreyed)
        );
    }

    /// The open part (R-PROTO-1): no actor of the borrowed level is known, so a room has no device and refuses all.
    #[test]
    fn a_room_knows_no_device_yet() {
        let room = LairRoom::default();
        assert_eq!(room.device_of(GATE), None);
        assert_eq!(room.check(GATE, &user()), Err(LairRefusal::NoSuchDevice));
    }
}

//! The members of the level export the seed does not read, each with its reason (`spawn_point.md`
//! 2b, the dropped list of section 7). A member of a seeded actor, its root component or a boss point
//! that is neither read nor listed here stops the seed: a new member after a client patch is never
//! lost silently. Other component exports of an actor (billboards, arrows, meshes, collision) hold no
//! spawn data and are not read.

use super::export::SpawnerClass;

/// Members dropped for one reason.
#[derive(Debug, Clone, Copy)]
pub struct Drop {
    pub members: &'static [&'static str],
    pub reason: &'static str,
}

const ENGINE: Drop = Drop {
    members: &[
        "BlueprintCreatedComponents",
        "UberGraphFrame",
        "PrimaryActorTick",
    ],
    reason: "engine bookkeeping of the Blueprint actor (created components, event-graph frame, tick settings)",
};
const OLD_NAME: Drop = Drop {
    members: &["OldSlotname"],
    reason: "previous slot name, written by the editor save (spawn_point.md 2b)",
};
const EDITOR: Drop = Drop {
    members: &[
        "SlotDebug",
        "SlotRadius",
        "SlotTest",
        "NavigationInvoker",
        "Extent",
    ],
    reason: "editor and engine components and debug switches of the spawner (spawn_point.md 2b)",
};
const FIELD_STATE: Drop = Drop {
    members: &[
        "RandomLocatioSucc",
        "LocationSucces",
        "SpawnTime",
        "isMapActive",
    ],
    reason: "runtime state of the slot Blueprint (zero at placement)",
};
const DEAD_SLOT_STATE: Drop = Drop {
    members: &["SpawnWaitTimer", "WaitSpawnList"],
    reason: "runtime state of the dead-spawner slot (empty timer and wait list at placement)",
};
const TIME_BOSS_FIELDS: Drop = Drop {
    members: &["BeginTime", "EndTime", "TimeEnd"],
    reason: "time-boss fields (0, 0, false on every spawner): a time boss's hour is trunc(RegTime) (boss_NPC_Base_Child) and becomes an event schedule (spawn_point.md 2b)",
};
const COOLDOWN_STATE: Drop = Drop {
    members: &["TimeColdown", "CurrentTime"],
    reason: "runtime cooldown state (0 ticks at placement); the hour-window settings come from MMOServerGlobalSetting.GetBosTime",
};
const PORTAL_STATE: Drop = Drop {
    members: &["SpamnGate"],
    reason: "runtime reference to the portal actor the spawner created",
};
const DIFFICULTY_STATE: Drop = Drop {
    members: &["Difficulty", "IsBeginPlayed", "Array Index"],
    reason: "runtime state set by the room: the difficulty of an entry is its list position (spawn_point.md section 7)",
};
const ROOM_ACTOR: Drop = Drop {
    members: &["Billboard", "DefaultSceneRoot", "initActor", "MapName"],
    reason: "editor icon, root reference (the root is read through RootComponent), runtime reference to the spawned actor, and the empty map label of an event-room actor",
};
const TOWER_SETTINGS: Drop = Drop {
    members: &["m_unitType", "m_bNation", "SpawnCollisionHandlingMethod"],
    reason: "unit type, nation byte and engine spawn settings (spawn_point.md 2b)",
};
const TOWER_COMPONENTS: Drop = Drop {
    members: &[
        "mesh",
        "CharacterMovement",
        "CapsuleComponent",
        "PawnReplicationComponet",
        "InstanceComponents",
        "Dissolve",
        "TargetArrow",
        "SpawnedTargetDecal",
        "ArenaCursor",
    ],
    reason: "components of the character (mesh, movement, capsule, replication, timeline, decals)",
};
const TOWER_RESPAWN: Drop = Drop {
    members: &["MaxRTime", "ReSpawn"],
    reason: "respawn switches of the character Blueprint: the tower's times are read from RespawnTime and OnDeathDisappearTime (Phase 11 BATCH21-M, as a placed pawn's, K390 (3)); its point never respawns (no slot, is_map_npc false), as ReSpawn false says",
};
const PAWN_RESPAWN: Drop = Drop {
    members: &[
        "MaxRTime",
        "ReSpawn",
        "ActorDisappearTime",
        "DeadEventSucces",
    ],
    reason: "respawn switches of the character Blueprint: the placed pawn's times are read from ActorRespawnTime, RespawnTime and OnDeathDisappearTime (K390 (3))",
};
const PAWN_PARTS: Drop = Drop {
    members: &[
        "Box",
        "Sphere",
        "Orta_Crystal_FX",
        "MeshDoorLeft",
        "MeshDoorRight",
        "Lever",
        "Open",
        "Close",
        "PawnBoundSize",
        "Tags",
        "UpdateCallbackIntervalSeconds",
        "thUpdateTimer",
    ],
    reason: "components, effects, open and close sequences, the paired lever, the attackable tag and the update timer of the placed pawn (RE G5E-Q1: the tag is PawnAtack, the lever is a local cosmetic)",
};
const FIVE_CLAN_CRYSTAL: Drop = Drop {
    members: &[
        "Box1",
        "Lunaskar_Crystal_FX",
        "MapName",
        "RoomActor",
        "SpawnSSid_Mage",
        "bHidden",
    ],
    reason: "the Five Clan crystal's second box and effect, its empty map name and room, its mage copy of the NPC (the same 4317 in every crystal of v10) and its hidden state in the level (the mode shows it; K390 (3))",
};
const DOOR_STATE: Drop = Drop {
    members: &["DoorStatus", "DoorControl"],
    reason: "the door's open state, which the server sets during the war (RE G5E-Q1); both false in the level",
};
const TOWER_CHARACTER: Drop = Drop {
    members: &[
        "AIControllerClass",
        "AIOwnerPlayer",
        "ArenaSkill",
        "ArenaSkillRange",
        "AtackEnabled",
        "AtackTime",
        "AttackRange",
        "AttackSounds",
        "AutoPossessAI",
        "AutoRun",
        "BankaArray",
        "BaseLookUpRate",
        "BowAttackRange",
        "BoxLifeTime",
        "CameraShakeOynatTime",
        "CanCheckForLoot",
        "ChanceOfSound",
        "CurrentRotation",
        "CurrentTarget",
        "Dissolve__Direction_91560D9A45C4A60371813293F32A0307",
        "Dissolve_effect_91560D9A45C4A60371813293F32A0307",
        "EquipmentArray",
        "Filter Class",
        "FindTarget",
        "Hostility",
        "ImpacLocation",
        "InventoryArray",
        "IsAIBeginDestroy",
        "IsAxisEnable",
        "IsDisableSlotDonus",
        "IsMoster",
        "IsRadiusAtack",
        "IsRotateArenaSkill",
        "KuleInitTarget",
        "LMBLocked",
        "LootActionPoints",
        "LootCoin",
        "LootExp",
        "LootLoyalty",
        "LootRights",
        "MagicSkill1",
        "MagicSkill2",
        "MagicSkill3",
        "MoveSkillLocked",
        "MovementLocked",
        "NeedToRestoreMouse",
        "OyunPlayerMaxSpeed",
        "PainSounds",
        "PazarItemler",
        "RValue",
        "RepRotateStart",
        "RepRotateTarget",
        "RepRotationTime",
        "RepRotationTime_Alpha_4F8CC6EC4931F9DA438DAF8BAEF1AAFF",
        "RepRotationTime__Direction_4F8CC6EC4931F9DA438DAF8BAEF1AAFF",
        "RotationLocation",
        "SavedMouseX",
        "SavedMouseY",
        "SlotRadiou",
        "SpawnLocation",
        "SurfaceBuoyancy",
        "Target",
        "TargetCameraArmLength",
        "TargetDecalSize",
        "TargetGoz",
        "TargetList",
        "TargetLock",
        "TargetTosladi",
        "WaitStopMovementLocked",
        "WalkForward",
        "WalkRight",
        "bNetLoadOnClient",
        "bUseControllerRotationYaw",
        "deadPawn",
        "inCombat",
    ],
    reason: "character state, AI, combat, loot and input settings of the AICharacter_C Blueprint chain: NPC properties come from the npc_id (K62)",
};

/// The dropped members of an actor of `class`.
pub fn actor_drops(class: SpawnerClass) -> &'static [Drop] {
    use SpawnerClass as C;
    match class {
        C::FieldSlot => &[ENGINE, OLD_NAME, EDITOR, FIELD_STATE],
        C::DeadFieldSlot => &[ENGINE, OLD_NAME, EDITOR, FIELD_STATE, DEAD_SLOT_STATE],
        C::Boss | C::Monument => &[ENGINE, OLD_NAME, EDITOR, TIME_BOSS_FIELDS],
        C::HourWindowBoss => &[ENGINE, OLD_NAME, EDITOR, TIME_BOSS_FIELDS, COOLDOWN_STATE],
        C::Portal => &[
            ENGINE,
            OLD_NAME,
            EDITOR,
            TIME_BOSS_FIELDS,
            COOLDOWN_STATE,
            PORTAL_STATE,
        ],
        C::Dungeon | C::Wave => &[ENGINE, OLD_NAME, EDITOR, DIFFICULTY_STATE],
        C::EventRoomActor => &[ENGINE, ROOM_ACTOR],
        C::Tower => &[
            ENGINE,
            TOWER_SETTINGS,
            TOWER_COMPONENTS,
            TOWER_RESPAWN,
            TOWER_CHARACTER,
        ],
        C::FiveClanCrystal => &[
            ENGINE,
            TOWER_SETTINGS,
            TOWER_COMPONENTS,
            PAWN_RESPAWN,
            TOWER_CHARACTER,
            PAWN_PARTS,
            FIVE_CLAN_CRYSTAL,
        ],
        C::CastleWarCrystal | C::CastleWarDoor | C::SevenfoldMonument => &[
            ENGINE,
            TOWER_SETTINGS,
            TOWER_COMPONENTS,
            PAWN_RESPAWN,
            TOWER_CHARACTER,
            PAWN_PARTS,
            DOOR_STATE,
        ],
    }
}

/// The dropped members of a root component (its location, and the rotation where it is a facing,
/// are read).
pub const ROOT_DROPS: &[Drop] = &[
    Drop {
        members: &["RelativeScale3D"],
        reason: "scale of the root component: it does not move the spawn position",
    },
    Drop {
        members: &["CreationMethod", "UCSSerializationIndex", "bNetAddressable"],
        reason: "engine bookkeeping of the component",
    },
    Drop {
        members: &[
            "AreaClassOverride",
            "BodyInstance",
            "CapsuleHalfHeight",
            "CapsuleRadius",
            "bUseSystemDefaultObstacleAreaClass",
        ],
        reason: "collision capsule of the character",
    },
];

/// The dropped members of a boss point and of its root component.
pub const BOSS_POINT_DROPS: &[Drop] = &[
    Drop {
        members: &[
            "Billboard",
            "DefaultSceneRoot",
            "BlueprintCreatedComponents",
        ],
        reason: "editor icon, root reference (read through RootComponent) and created components of the boss point",
    },
    Drop {
        members: &["RelativeRotation"],
        reason: "facing of a boss point: the boss spawns there with a random yaw (boss_NPC_Base_Child)",
    },
];

/// The dropped members of an event room (`EventRoom*_C`); its running time, winning score and reward
/// lists are read.
pub const ROOM_DROPS: &[Drop] = &[
    Drop {
        members: &[
            "BeraberDescription",
            "EndWidgetDescription",
            "LooserDescription",
            "WinnerDescription",
            "GiftText",
        ],
        reason: "texts of the end widget, client display (event_completion_reward.md 2b)",
    },
    Drop {
        members: &["EventGiftManagerID", "EventGiftManagerName"],
        reason: "Rise gift-manager key (0, a type default, in every room) and its name; the rewards are keyed by the event number",
    },
    Drop {
        members: &[
            "Billboard",
            "DefaultSceneRoot",
            "BlueprintCreatedComponents",
            "UberGraphFrame",
            "RootComponent",
            "Tags",
        ],
        reason: "editor icon, components, engine bookkeeping and actor tags of the room; its position is not used",
    },
    Drop {
        members: &[
            "IsPauseNow",
            "IsEventPause",
            "PauseTimeStamp",
            "ResumeTimeLimit",
            "WaitEndTime",
            "BosSpawn",
            "IsCinematicPlayed",
            "IsKalebLoadingWidgetRemoved",
            "OnlinePlayersCount",
            "TotalMonsters",
            "TotalSwampMonsters",
            "bossReference",
            "CurrentCrystalID",
            "DefenceTime",
        ],
        reason: "runtime state of the room (zero, false or empty at placement)",
    },
    Drop {
        members: &[
            "RoomID",
            "RoomType",
            "KillPlayerPoints",
            "WidgetType",
            "TeamPointClass",
            "TeamASecondaryPoint",
            "TeamBSecondaryPoint",
            "TeamATeleport",
            "TeamBTeleport",
            "MapType",
            "MapPort",
            "ZoneNamePacket",
            "IsDungeonTypeRooms",
            "IsSwampDungeon",
            "bIsSurrenderableRoom",
        ],
        reason: "room settings no 14h column holds (room number and kind, kill points, end widget, team points and teleports, map kind and port, zone packet name, dungeon and surrender switches); module configuration of a later phase",
    },
];

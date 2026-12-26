# Questions for the RE peer: Phase 7, answerable from the Blueprints of the old build

Build 2026-12-04, **bytecode and placed actors only**; nothing here needs native code. Where the bytecode ends in a native call, the name of the call and its arguments are the answer. Paths are below `RiseOnline/Content/` and stand in the file list of the old build; none of the actors below is among the decoded packages I had. Names marked (?) I took from the file list by their name and did not open.

**About the placements.** Our level export (`data/levels/level-actors.jsonl`) holds only a list of classes (`docs/data/level-export.md`). That the monuments, gates and doors are missing there says nothing about the maps, so the maps themselves have to be looked at.

**For every actor asked for:** level (or generated cell), actor name, location, rotation, scale, and the properties that differ from the class.

## 1. Sevenfold: the Monument of Order and the gate

Assets: `MMO/AI/BP_SevenfoldMonument`, `MMO/Blueprints/GateActor/BP_SevenFoldGate`, `Maps/DeathValley/L_IsleOfConquest_Revize` (its actors may stand in the cells below `_Generated_`), `Maps/SevenFold/L_SevenFold`.

| # | Question | What we do with it |
|---|---|---|
| S1 | Where do `BP_SevenfoldMonument_C` and `BP_SevenFoldGate_C` stand? The official text says "Death Valley Central" | the actor of our level |
| S2 | The parent chain of the monument: is it an AI character with an NPC number (`SSid`), or an actor of its own? Which number, health, level, nation and defence do its defaults hold? | decides whether our NPC code can carry it |
| S3 | How does a hit reach it: `ReceiveAnyDamage`, `ReceivePointDamage`, a call of its own? What does the graph check first (state of the event, nation, distance), and does it cap or replace the damage? | the hit path |
| S4 | What runs at its death: which function gets the last attacker, and what is read of it (clan, nation)? Is the last hit used, as PN 11.0.1 says? | the owner |
| S5 | Which of its variables are replicated, and what do their `OnRep` functions show (health bar, destroyed mesh)? | what the server must send |
| S6 | Does it come back by itself, and what resets it? | the next occurrence |
| S7 | The gate: which component opens the window, at what distance, and does it send anything beside the `event-action` of the window? | the way in |

## 2. Castle Defence War

Assets: `MMO/AI/BP_CastleDefenseWarCrystal`, `MMO/AI/BP_CastleDefenseWarInteractableDoor`, `MMO/AI/BP_CastleDefenseWarInteractableDoorLever`, `Maps/CastleDefenceWar/L_CastleDefenceWar`, `MMO/Blueprints/UserInterface/CDW/WBP_CastleDefenseWar`, `MMO/Blueprints/UserInterface/CDW/WBP_CDW_ScoreBoard`.

| # | Question | What we do with it |
|---|---|---|
| C1 | Where do the crystal, the doors and the levers stand, and which lever names which door? | the actors of our level |
| C2 | The crystal ("Hearth of Castle"): questions S2, S3 and S5 for it. Does it die and come back for the new holder, or does it change the holder at zero health? With how much health? | capture |
| C3 | Which function sets the holder, and what does it read of the attacker: the clan, the alliance, the nation? | whose clock runs |
| C4 | The door: what opens it (the lever, health at zero, the state of the war)? Can it be destroyed, and with how much health? Does it close again, and after how long? | the doors |
| C5 | The lever: which call goes from the client to the server (`ServerRecvObjeTrigger` or another), with which distance and which cast time? Who may use it? | the doors |
| C6 | Which variables of door and lever are replicated, and what does `OnRep` show? | what the server must send |
| C7 | Every way in: does any widget, NPC dialog or gate send a request for this level? The level holds `GateActor_Child2_C`, `GateActor_Child3_C` and `GateActor_Child5_C`: which gate numbers do they carry, and what do their classes check? | entry and exit |
| C8 | The two windows: which functions fill them, and what are the arguments of the score board? Does the main window send anything, for example to register or to set the tax? | status, score, tax |
| C9 | `BP_SpecialSkillArea_C` (one in the level): does its graph look at the state of the war? | Task 23c |

## 3. Kaleb's Dungeon

Assets: `Maps/KalebDungeon/L_KalebDungeon` (its level Blueprint too), `MMO/AI/AIBehaviorToolkit/Blueprints/EgyptionEventSpawner`, `MMO/AI/AIBehaviorToolkit/Blueprints/dungeonSpawner`, `MMO/Blueprints/EventActor/EventRoom_Dungeon`, `MMO/Blueprints/EventActor/EvennRoomActorSpawner`, `Blueprints/PuzzleActors/Dungeon2/KalebDoor` (?), `Blueprints/PuzzleActors/Dungeon2/TekliDoor` (?), `Blueprints/PuzzleActors/Kaleb/KapaliArenaCinematic` (?), `Blueprints/PuzzleActors/CinematicSystem/Kaleb/CinematicTrigger` (?).

| # | Question | What we do with it |
|---|---|---|
| K1 | The Crystal of Balance: is it the one `EvennRoomActorSpawner_2` of the level (`SpawnSId` 4311, `ObjeType` `NewEnumerator2` = TeamAKristal, respawn 1800 s)? Which class does the spawner create for it (`MMO/AI/ATeam_Kristal`?), and with which health? | the object that is protected |
| K2 | What happens when it is destroyed: does the run fail, does it come back, does anybody count it? | the rule of the arena |
| K3 | `EgyptionEventSpawner`: which event starts the timer (overlap of `SlotRadius`, or something else)? Does one turn of `TimerMonsterSpawner` spawn one row of the list, the whole list, or one body? What follows the last row? Does a break stop the timer or skip turns? | corrects `event/dungeon/waves.rs`, where this is guessed |
| K4 | Do the monsters of the waves attack the crystal: is a target set when they are spawned? | their behaviour |
| K5 | What does `SetDefenceTimer` end in: which door opens, and by which call or replicated variable? Is it `KalebDoor`? Where do the doors of the level stand? | the door |
| K6 | "Kill the following monsters to open the gate to the Kaleb's room": which kills open it, and does `EventRoom_Dungeon` or the level Blueprint count them? | the last door |
| K7 | Everything of `Blueprints/PuzzleActors` that is placed in the level (traps, buttons, elevators), with what each does to a player | "Pass through the traps" |

## 4. The slots that are switched off

`dungeonSpawner_C` actors with `EnableSlot` false: `2ndBoss` (95001 to 95005) and `2ndBoss2` (95221 to 95225) in `L_KalebDungeon`; `2ndBoss` (97021 to 97024, 97121) in `Maps/Svaland/L_Svaland`; `2ndBoss` (90017 to 90020, 90062) in `Maps/ClanDungeon/L_ClanDungeon`. The final bosses with `IsFinalBoss` are answered.

| # | Question | What we do with it |
|---|---|---|
| B1 | Who calls `ForceSpawn` of these slots, or sets `EnableSlot`: the level Blueprint, a trigger, `EventRoom_Dungeon`, another spawner? At what moment? | when they appear |
| B2 | Does `EventRoom_Dungeon` add their counts to `TotalMonsters`? If it does and nothing spawns them, the final boss could never come | our count leaves them out |
| B3 | Are they left over, that is, does nothing refer to them? | then they stay off |

## 5. Dragon's Lair

Assets: `Maps/ClanDungeon/L_ClanDungeon` (its level Blueprint too), `MMO/MMOObje/ObjectSpawner`, `MMO/MMOObje/GameObject/İnciBluenormal`, `incipurplenormal`, `incirednormal`, `incigreennormal`, `inciBlueFake`, `incipurplefake`, `inciredfake`, `inciGreenFake`, `MMO/AdvancedSocialSystem/Blueprints/GroupDungeon_DynamicTownLocation`, `MMO/AI/AIBehaviorToolkit/Blueprints/bossSpawner`, `Blueprints/PuzzleActors/KAPI/Door` (?), `Blueprints/PuzzleActors/KAPI/Dugme` (?), `Blueprints/PuzzleActors/Dungeon2/GiftBox` (?).

| # | Question | What we do with it |
|---|---|---|
| D1 | The pearls: eight `ObjectSpawner_C`, four real kinds and four false ones. What does a player do with one, which call goes to the server, and which item or effect does each give? What does a false one do? | the puzzle |
| D2 | `ObjectSpawner`: what do `SpawnCount` (2 or 4) and `ForceSpawn` mean, and who calls the ones with `ForceSpawn` false? | when they appear |
| D3 | The slots `1NdKey1` (90001 to 90004, 90060) and `1NdKey2` (90005 to 90008, 90061): what is their key, an item or a counter? What does it open? | keys |
| D4 | The ten `bossSpawner_C` `2Box…` with 90027 and 90028: which class do these NPCs have, how is a box opened (killed, used), and what is the difference between the two numbers? | boxes |
| D5 | The nine slots `4ndZehir…` (90041): does their death end the poison, as in the Darkness Cavern (`IsSwampMonster` is false here)? | poison |
| D6 | The seven `GroupDungeon_DynamicTownLocation_C`, `RoomNumber` 2 to 8: does an overlap move the place of the revival, for the player alone or for the group? (Kaleb has nine, named `ReloginTrigger1` to `9`.) | revive and coming back |
| D7 | Doors and buttons in the level: place, what opens each, the replicated state | doors |

## Already answered (please do not repeat)

- The windows' own requests: `docs/phase-7/re-events.md` ("The kingdom window's own code"), `docs/phase-7/re-dungeons.md` ("The clan boss and the loading window", "The Sevenfold gate").
- `Client_SevenFoldStatusUpdate`, `Client_CastleDefenseWarStatusUpdate`, both state enums, the four numbers of the wave spawner, the final boss by `ForceSpawn`.

## The answers of part A (2026-12-23, `docs/phase-7/re-partA-events.md` A9)

Read from the Blueprint tree of the old build (kismet), not from the maps. What is still open needs the placed actors of the `.umap` files or native code, not this tree: the classes of the monument, the gate, Kaleb's doors, `ObjectSpawner`, the KAPI door and button, the gift box and `EgyptionEventSpawner` are not in it.

| # | Answer | Status | What changes for us |
|---|---|---|---|
| B1 | A `dungeonSpawner` slot spawns when its replicated `EnableSlot` is true and it is not done; the class comes from `GetSpawnClass(SpawnSSid)`. Nothing inside the spawner sets `EnableSlot` or calls `ForceSpawn`: it is a trigger, the level Blueprint or `EventRoom_Dungeon` | partly | the `2ndBoss` slots stay off; still open who switches them on (the map) |
| B2, B3 | not answered | open | our count still leaves them out |
| K1 | the class of the Crystal of Balance is set by the placed spawner's own values (map data), not by `EvennRoomActorSpawner` | partly | read it from the map |
| K5 | the room runs the timer (`OnSetDefenceTimer`, `UpdateDefenceTime`); the door it opens is another actor, not in the tree | partly | no wire for it: no row of the catalog names either call |
| K6 | `EventRoom_Dungeon` counts the kills itself, by slot name (`BP_KillPawn(IsSwampMonster, SlotName)`), for the slots it owns | verified | what `event/dungeon/run.rs` does |
| D4 | 90027 and 90028 are two `SpawnSSid`s of `bossSpawner`, so two classes of box; how a box opens is on the box's own class, not in the tree | partly | still open |
| S1, S2, C2, D1, D2 | the classes are not in the tree | open | map or native |

**Order, if time is short:** S1 to S4 (Sevenfold can then be wired), K1 to K6 (Kaleb can open), C1 to C5 and C7, D1 to D4, B1 to B3.

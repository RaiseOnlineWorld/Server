# Dragon's Lair key gates and the elevator (Phase 11 BATCH18-D; K415 (8), K416)

Sources: K415 (8) and K416 (decision log); RE 638859d9b `docs/phase-11/re-p11-b17-5-dragonslair-keys.md` and A6
`docs/phase-11/re-p11-a6-dragonslair-timed-doors.md` (both on phase-4-item); the level export of build 2026-12-23
(`data/builds/2026-12-23/data/levels/level-actors.jsonl`, package `L_ClanDungeon`, the level Dragon's Lair borrows by
K316). Code: `ro_game::event::dungeon::lair` (pure), `ro_game::instance::dungeon` (`use_object`, `use_lair_device`,
`open_lair_stage`), `ro_game::event::dungeon::run` (`force_held`, `forced_came`).

## 1. What is known

| Fact | Source |
|---|---|
| A gate takes 1 "Missing Bones" (800010010) from the bag of the player who opens it | K416 (1) |
| The player triggers the world object; the client sends `MMOPlayerController_C.ServerRecvObjeTrigger(TriggerActor)` and nothing else; no client Blueprint checks the key or holds a count | RE 638859d9b Q1, Q2 |
| A gate's success brings the next section: `EventRoom_Dungeon_C` force-spawns its switched-off slots (A6's region mechanism) | RE 638859d9b Q3, A6 |
| "Missing Mechanical Part" (800010030, from Scared Rae 90027/90028) works the elevator, a move of position | K416 (2), RE 638859d9b Q3 |
| 800010020 ("Missing Bones", same name, text and icon as 800010010) has no source in any shipped table; nothing here takes or gives it | RE 638859d9b Q4 |

## 2. Counted from the map (K416 (2))

`L_ClanDungeon` has 29 `dungeonSpawner_C` and 10 `bossSpawner_C` slots. Their names carry the section's number
(`lair::stage_of`): sections 1, 2, 3, 4 and 6 (no 5); the twelve `DGolem…` slots carry none.

| Section | Slots | Gate key / part droppers |
|---|---|---|
| 1 | `1NdKey1` (90001-90004, 90060; 5 bodies), `1NdKey2` (90005-90008, 90061; 1 body) | all Missing Bones droppers of RATE_INFO_MONSTER (90001-90008, 90060, 90061) |
| 2 | `2ndBoss` (switched off, `EnableSlot` false: the level's only one), the ten box points `2Box1` … `2Box4` (Scared Rae 90027/90028) in two groups (Y about 35,500 and 56,500) | all part droppers (90027, 90028) |
| 3 | `3ndBoss`, `3ndBoss2`, `3ndBoss3_4` | none |
| 4 | `4ndBoss`, nine `4ndZehir…` (poison plants 90041) | none |
| 6 | `6ndBoss` (the final boss, Diabolic Dragon) | none |

So the map asks for **one gate**, at the end of section 1 (its key slots), which brings section 2 (its switched-off
`2ndBoss`), and **one elevator**, in section 2 (its box points) (`lair::plan`). The level also places seven
`GroupDungeon_DynamicTownLocation_C` (`RoomNumber` 2 to 8) with a `LocationPoint_C` beside each, at the starts of the
later sections; nothing ties one of them to the elevator.

## 3. What a use does (built)

1. `ServerRecvObjeTrigger` names an actor. When the room is Dragon's Lair and holds a device of that actor, the
   instance checks it (`LairRoom::check`): the device exists, a gate was not opened yet, the elevator has a
   destination, the player stands within the reach and holds an unlocked piece of the key. A dead, leaving or
   transferring player is refused. Every refusal takes nothing and answers `Client_ObjectEventLogMessage`.
2. One key is taken by a Consume (`TxnAction::UseOf`, carried out on the inventory at once).
3. A gate marks its section opened and force-spawns the section's switched-off slots still in the run's queue
   (`DungeonRun::force_held`); their bodies join the run's points. Without a gate the run brings `2ndBoss` itself once
   every point before it is gone (RE P9-015), as before.
4. The elevator moves its user within the zone (`teleport_within_zone`, the same-zone gate's form).

## 4. Open (R-PROTO-1)

The room has **no device** (`LairRoom::default`), so every use is still refused as before:

- **The clickable object.** `L_ClanDungeon` places no gate, door, elevator or trigger actor (A6: none of its 478
  exports), Dragon's Lair's own level is not shipped (P11-054), and no client Blueprint names a class for them (RE
  638859d9b Q1). Missing: the actor's class (a server-spawned one, an `ObjectSpawner_C`, or a placed actor of the real
  level), how the server spawns it if it does, and where it stands. The eight `ObjectSpawner_C` of the level
  (`ObjectZoneID` 15500, `SpawnCount` 2 or 4) stand about 19,400 cm below the floor and are the pearl spawners of
  P9-016 D1, not gates.
- **The elevator's destination.** No data names it; one of the seven town locations is a candidate, not a source.
- **The party question.** RE 638859d9b says the elevator moves "the party"; ours moves the user (guessed).

What settles them: an official run of Dragon's Lair recorded (the gate's and the elevator's actor in the replication
stream, the position after the elevator), or the real level if a later client ships it.

## RE 134783bb1 (BATCH18 join, 2026-12-31)

The elevator is the `Asansor` puzzle actor: a replicated moving platform (`OnRep_ServerLocation`, `PlatformState`, a
timeline up and down, no network function) that the server moves with every player standing on it (a sphere overlap
rider list), not a teleport with a named destination. The gate is the `GateActor_Child_C` family, opened through
`ServerRecvObjeTrigger` with the key. Both are level-placed net-startup actors of Dragon's Lair's own level, which is
not shipped, so their NetGUIDs and positions need the live game. The elevator's move of the user alone in
`instance/dungeon.rs` is therefore guessed and stays unwired: no device is placed and no destination is known.

## The way in on our server (BATCH24-Q, 2026-12-31)

"clan_dungeon cannot run on this server" had three causes, none of them a fault of the room itself:

1. **The operator's event start** (`/events` start of the admin API, `EventDirectorHandle::start`) refuses every
   dungeon by design: a dungeon is opened, ended and paid by the dungeon desk (`event::module::is_built`,
   `EventModuleKind::Dungeon` false), so the answer is `EventCommandError::NotRunnable`, "the event "clan_dungeon"
   cannot run on this server". Dragon's Lair opens through the dungeon window (H > Dungeon & Raids), as a group.
2. **The dungeon window** needs a group of 8 (`minimum_players` 8, PN 4.0.0; the client's `DT_DungeonInfoDB` row 2:
   zone 15500, group mode only, at most 8), so one test character is refused with `TooFew(8)`.
3. **A GM's zone change** (`/zonechange 15500`) moves into a served field zone; 15500 is a dungeon room, opened per
   group, so the move is refused.

Fixed (cause 2, `guessed` GM tooling, `docs/phase-11/guessed-values-b24q.md`): a full game master who enters alone
through the dungeon window visits a dungeon that takes a group, as it already visits a cave whose key is unknown:
alone, free, counting no entry (`desk/door.rs` `judge`; tests `ro-game --test rooms
dungeons::a_group_dungeon_is_closed_to_one_player_and_open_to_a_game_master_alone`,
`dungeons::a_game_master_in_a_group_enters_as_the_group_does`). The window sends the group mode for Dragon's Lair; the
GM needs no party (a request without a party is the GM alone). Not checked: whether the client's window lets a
player without a party press the group entry at all; if it does not, a party of the GM and one other character is
the way, and then the group's rule (8) holds again.

What the visit can and cannot show: the room runs on the borrowed `L_ClanDungeon` (K316), and A6 finds no gate,
elevator or trigger actor among its 478 exports. A live read inside can still tell whether the client loads them from
packages the level export does not hold (external actors of a World Partition level, or a streamed sublevel); if it
does not, only an official run settles their positions.

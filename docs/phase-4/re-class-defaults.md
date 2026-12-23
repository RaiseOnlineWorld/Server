# Class defaults — live reads (A10) (2026-12-21, PID 30200, local server, read-only)

Live `Default__*` class-default objects (and their layout offsets). These are the shipped Blueprint class defaults — authoritative for field offsets/types; runtime values come from the server.

## DropBox_C (the dropped loot box) — `Default__DropBox_C` @0x7FEF3E700400
Package `/Game/MMO/Blueprints/DropBox/DropBox`, `props_size` 922. The actor a killed NPC leaves for looting (what the pet and the Magical Looter open).

| Field | Offset | Type | Default | Meaning |
|---|---|---|---|---|
| `Box` | 712 | Object | null | the box mesh actor/component |
| `BoxMesh` | 720 | Object | null | static mesh |
| `BoxType` | 737 | byte | 0 | box kind (the `BoxDropType` the controller sets via `InitNpcClinet`; raw byte, no enum bound on the default) |
| `BoxOwnerNPC` | 744 | Object | null | the NPC the box dropped from (loot-owner resolution) |
| **`BoxInventory`** | 752 | `TArray<InventorySlotInfo>` | empty | **the loot items** (stride 104, same `InventorySlotInfo` struct as the inventory/equipment) |
| `BoxLife` | 904 | double | 0 | box lifetime (despawn timer) |

- **Loot connection:** `Pet_C.GetLootNpc` picks the nearest dead monster and calls `AIOwnerPlayer.AIGetLootItem(index, LootNpc)`; the `LootNpc`'s drop box is this `DropBox_C`, and `BoxInventory[index]` is the item taken (see `re-mount-pet.md` §13.4). The Magical Looter fairy scans these same boxes within 20 m.
- Sibling packages present: `/Game/MMO/Blueprints/DropBox/SpecialBox`, `DropBoxWidget` (`Default__DropBoxWidget_C` @0x7FEFFE12C000, the open-box UI; functions `OpenDropBoxWidget`/`DropBoxOpenWidget`). Native drop spawners: `PlayerSpecilDropBox`, `OnNpcDropBoxSpawn`.

## Pet_C — `Default__Pet_C` @0x2AB5D0000
Only the class template exists live (no spawned pet — the pet bug, §13). Pawn-owned via `AIPet` (+13568); client-local spawn via `OnSpawnPetActor` → `BeginDeferredActorSpawnFromClass(Pet_C)` → `InitializeSpawnerData(owner, OwPlayerID, OwPartyID, OwClanID)`. (Full pet analysis in `re-mount-pet.md` §13.)

## BP_NPC_Base_C (monster) — layout reference
Pawn offsets (from live reads, `re-monster-aggro.md` §15): `SpawnerPlayerID`@4164 / `SpawnerPartyID`@4168 / `SpawnerClanID`@4172 (=-1 for a server monster; set for a player-owned pet), `CurrentTarget`@13424, `SpawnLocation`(Transform)@13520, `RespawnTime`@13320, `BehaviorComponent`@13824, `SpawnSSid`@13856, `IsNpcSleep`@13968, `SleepFx`@13976. AI runs in a `BP_BehaviorComponent_C` whose `BehaviorTree`@3432 is **null on the client** — the client does not run the AI (server-authoritative; §15).

## A2 — live anvil actors (2026-12-21)
In Dorion the forge/anvil is **`DorionAnvil_C`** (a map-specific subclass of `Bp_Anvil_C`), live instance `DorionAnvil_2` @0x7FEF3EE5F000. `AvnilNpcName` (TextProperty @824) = **"Vintair [Blacksmith]"**; it carries a `NameWidget` (WidgetComponent, nameplate) @768 and `NetDriverName`=GameNetDriver. There is **no numeric upgrade-level field** on the actor — the anvil is the fixed map blacksmith object (not a per-instance tiered anvil); its position is the map POI (see `worldmap-pois`). `Bp_Anvil_C` itself exists only as the class default here (the concrete actors are the map subclasses like `DorionAnvil_C`). A2 for other maps = the analogous `<Map>Anvil_C` actor; to be read per map when visited.

## MMOEventRoom (two-team event state) — `Default__MMOEventRoom` @0x7FE8DE7B31B8
The event-room actor that owns `CmdModifyEventScore`/`CmdModifyEventTime` (A11). Two-team PvP/event model:
- `TeamAScore`@804 / `TeamBScore`@808 — the `CmdModifyEventScore(NewTeamAScore, NewTeamBScore)` targets.
- `TeamA_COM_KilledMonsters`@812 / `TeamB_COM_KilledMonsters`@816; `TeamAKilledCrystals`@1064 / `TeamBKilledCrystals`@1068 — per-team objective counters.
- `TeamAName`@1024 / `TeamBName`@1040 (FString); `TeamALeaderPlayer`@1744 / `TeamBLeaderPlayer`@1752 (Object); `TeamASecondaryPoint`@936 / `TeamBSecondaryPoint`@944 / `TeamPointClass`@960.
- `TeamATeleport`@776 = 7001, `TeamBTeleport`@780 = 7002 (per-team spawn/teleport zone ids).
- `IsEventStart`@952 / `IsEventPause`@953 / `IsEventResume`@954 (native bools) — the event run-state (CmdModifyEventTime adjusts the timer; start/pause/resume gate the run).

## Dungeon actors
Dungeon classes present (defaults): `ClanDungeon_C` @0x7FF0BEF32800, `EventRoom_Dungeon_Interface_C`, plus UI (`WD_DungeonLoading_C`, `DungeonText_C`) and FX (`SwampDungeonFX_C`). Not deep-read (low value); available if a dungeon record needs them.

## Still pending (A10 remainder)
`BoxType`/`BoxDropType` value meanings are server-side (bare byte on the default, set by `InitNpcClinet`); mount/quest actor defaults can be read on request. A10 core (DropBox + Pet_C + NPC + event room + dungeon list) is done.

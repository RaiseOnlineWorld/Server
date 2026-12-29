# P9-015 — the switched-off 2ndBoss dungeon slots and who enables them (asset, 2026-12-26)

Source: offline `.umap` export (CUE4Parse, the P9-469 tool) of L_KalebDungeon, L_Svaland, L_ClanDungeon,
plus BP dumps of `dungeonSpawner_C` and `EventRoom_Dungeon_C`. All values read from the build-17 cooked maps.

## The slots (dungeonSpawner_C level actors, EnableSlot = false)
Each slot is a placed `dungeonSpawner_C` actor with a `SlotName`, a `SIDSlotAIList` (per-monster `SSid`,
`Count`, `Name`, `RegTime`, `DisappearTime`), `EnableSlot`, `ZoneID`, `Radius`. The switched-off ones:

**L_KalebDungeon** (ZoneID 9000, Count 1, RegTime 20 / DisappearTime 60 each):
- `1Goblinler` (the main Kaleb slot) — SSid **95301-95305** "Kaleb", EnableSlot=false.
- `2ndBoss` — SSid **95001-95005** "Kaleb's Servant", EnableSlot=false.
- `2ndBoss2` — SSid **95221-95225** "Macebearer", EnableSlot=false.

**L_Svaland** (ZoneID 9000): the `2ndBoss` slot(s), SSid **97021-97024** and **97121**, EnableSlot=false.

**L_ClanDungeon** (ZoneID 9000): the `2ndBoss` slot(s), SSid **90017-90020** and **90062**, EnableSlot=false.

(All SSid lists match the peer's list; the dump is authoritative. KalebDungeon has the fully-named
breakdown above; Svaland/ClanDungeon were confirmed by the SSid set + the `2ndBoss` SlotObjeName.)

## How a spawner spawns, and what EnableSlot does
`dungeonSpawner_C` (/Game/MMO/AI/AIBehaviorToolkit/Blueprints/dungeonSpawner):
- Spawning is gated on **`IsDedicatedServer`** — the spawn runs on the dedicated server; the client-side
  placed spawner is inert (placement/visualisation only). So these slots are server-spawn slots.
- On begin-play it spawns the `SIDSlotAIList` monsters only when its slot is enabled; `EnableSlot = false`
  suppresses that auto-spawn. It also exposes a **`ForceSpawn`** function (and `SpawnSlot`, `SpawnAI`,
  `SpawnMosterSlotTask`, `GetSlotRandomTransform`, `Load/SaveSlotDb`).

## Who enables them — EventRoom_Dungeon_C
`EventRoom_Dungeon_C` is the dungeon controller that drives the disabled slots: it resolves spawners by
`SlotName` (custom events `K2Node_CustomEvent_SlotName`) and **calls `ForceSpawn` on a held `bossReference`**
spawner. So a switched-off 2ndBoss slot is NOT auto-spawned at dungeon start; `EventRoom_Dungeon` activates
it on demand (at the dungeon phase it decides) by `ForceSpawn`ing that spawner. That answers P9-015's two
parts: **who enables them** = `EventRoom_Dungeon_C` via `ForceSpawn(SlotName)`; and **yes, EventRoom_Dungeon
tracks/drives them** (by `SlotName`, as its `bossReference`).

## The trigger condition (EventRoom_Dungeon_C ubergraph)
Traced the `ForceSpawn(bossReference)` call site (ubergraph statement 3610). What drives it:
- It is **event-driven by a per-slot monster-clear event**, not a trigger volume and not a standalone
  timer. The relevant events are `K2Node_Event_SlotName` / `K2Node_CustomEvent_SlotName` (a slot identified
  by name) carrying a `K2Node_Event_Reason` param (the death/clear reason), plus an **`IsFinalBoss`** bool on
  the spawner. (A separate `OnSetDefenceTimer` / `EventWaitTimer` / `DefenceTime` path exists for the
  defence phase, but it is not what gates the 2ndBoss ForceSpawn.)
- The ForceSpawn is reached after a **ForEach count loop** — `while (Temp_int_Loop_Counter < Array.Length)`
  over the room's slot/monster array (`CallFunc_Array_Length_ReturnValue_2`, `Array_Get_Item_3`), so the
  room **counts its slots by iterating that array**.
- So: when a monster slot is reported cleared (its monsters dead, via the SlotName+Reason event), the room
  iterates/counts its slots, and if the cleared slot is **not the final boss** (`IsFinalBoss` false) it
  `ForceSpawn`s the held `bossReference` — i.e. it opens the next (2ndBoss) slot on the **prior boss's
  death**, progression-counted, not on a timer or a volume.

Residual (needs deeper bytecode tracing, or the eventual full disassembly): the exact array member the loop
counts, and the precise numeric/`IsFinalBoss` branch that selects *which* bossReference is force-spawned.

Server side: our dungeon logic must `ForceSpawn` these SSid groups (same ZoneID 9000) **on the prior slot's
clear**, counted by the room's slot list — not spawn them at room start, and not on a timer.

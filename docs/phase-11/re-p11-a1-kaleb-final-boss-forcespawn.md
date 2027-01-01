# A1 — Kaleb's Dungeon: the final boss `1Goblinler` is ForceSpawned after the 2nd boss, not at entry

**Build:** 2026-12-23. **Method:** offline level-actors export + BP kismet of
`EventRoom_Dungeon_C` and `dungeonSpawner_C`. No client.

## Actors (L_KalebDungeon)

690 exports; 36 `dungeonSpawner_C` (named `Slot1`..`Slot29`, `2ndBoss`, `2ndBoss2`, **`1Goblinler`**),
12 `NPC_C`, 9 `GroupDungeon_DynamicTownLocation_C`, `EgyptionEventSpawner_C` (`EgyptionSpawner_Kaleb`),
and **1 `EventRoom_Dungeon_C`** (the room controller). `1Goblinler` is the final-boss slot (its own
name, distinct from the `Slot*` waves).

## Begin-play gate — the final boss is skipped at start

`dungeonSpawner_C.ExecuteUbergraph` on `ReceiveBeginPlay`: sets a `clanBossSpawnCheck` timer, then
auto-spawns a slot **only if `Not(IsFinalBoss) AND EnableSlot`** (prints "Slot Begin", spawns the AI,
stamps `IsFinalBoss`/`IsSwampMonster`/`SlotName` on the spawned actor). So a slot that is the **final
boss** (`IsFinalBoss = true`) and/or has **`EnableSlot = false`** — which is `1Goblinler` (the
switched-off final-boss slot) — is **not** spawned when the room loads.

`dungeonSpawner_C.ForceSpawn` is a separate entry (ubergraph[5979]) that spawns the slot **regardless**
of that gate — the path used to bring the final boss in later.

## When it spawns — EventRoom_Dungeon_C after the 2nd-boss stage

`EventRoom_Dungeon_C.ExecuteUbergraph` holds `bossReference` (the final-boss spawner), a `BosSpawn`
flag, `IsFinalBoss`, and counts `TotalMonsters` / `SIDSlotAIList`; `BP_KillPawn` fires on each kill.
When the preceding stage is cleared (the `2ndBoss`/`2ndBoss2` wave down, monster count condition met),
it flips `BosSpawn` and **ForceSpawns** the final boss via `bossReference` — i.e. the controller
force-spawns `1Goblinler` **after the 2nd boss**, not at entry.

## Answer

**Yes** — `EventRoom_Dungeon_C` ForceSpawns the switched-off `1Goblinler` final-boss slot. It is
excluded from the begin-play spawn (gate `!IsFinalBoss && EnableSlot`), and the room controller
brings it in with `dungeonSpawner_C.ForceSpawn` (via `BosSpawn`/`bossReference`) **once the 2nd-boss
stage (2ndBoss2) is cleared**. So the server's Kaleb dungeon must ForceSpawn the final boss on the
2nd-boss-death trigger, not spawn it at room load.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

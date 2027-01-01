# A8 (part 3) — Thalgor (RE-5.2): boss id 94011, distinct from the Death Valley monument/portal NPCs

**Build:** 2026-12-23. **Method:** offline `data/database/monster-info.jsonl` (decrypted DB-pak). No client.

## Finding
`Thalgor` = MonsterInfoDb **id 94011** (rowKey 94011), **ssidColumn 8916**, `npcRank` 255 (boss tier),
`familyType` 24, `nation` None, `npcTitle` 0. `worldMapPlacements` is a scalar int (placement flag/count).

## Relation to the Death Valley spawners
A spawner slot's `SIDSlotAIList.SSid` references the monster's **ssid**, not its id. The Death Valley
spawners read in A8 part 1/2 use SSid **65001** (monument, NPC 65001) and **65014 / 65015 / 65016**
(the three portals). Thalgor's ssid is **8916**, which is none of those — so **Thalgor is not spawned
by the Monument of Fate or the Void/Lava/Toxic portals**. It is a separate rank-255 boss slot
(SSid 8916) belonging to its own spawner/level.

## Answer
Thalgor (id 94011 / ssid 8916, rank 255, family 24) is an independent boss, not part of the Death
Valley monument/portal set. Its spawn path is a `bossSpawner_C` / `dungeonSpawner_C` whose
`SIDSlotAIList.SSid` = 8916 in Thalgor's own map — resolvable with a live read while standing in that
map (the placed `SIDSlotAIList` is DB-populated at runtime, so it is not in the static umap). If the
peer supplies Thalgor's zone, the exact spawner (RegTime/point/time-gate) can be read live the same
way as A8 parts 1/2.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

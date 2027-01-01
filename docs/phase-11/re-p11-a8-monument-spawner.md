# A8 (part 1) — Death Valley Monument of Fate: monomentSpawner_C live config + RiseMonomentType enum

**Build:** 2026-12-23. **Method:** live read-only dumper of `monomentSpawnernat7_0` (placed actor,
PersistentLevel) while the character stood beside it in Death Valley (ZoneID 6000). No debugger.

## monomentSpawner_C live fields (RE-5.1)

| Field | Value | Meaning |
|---|---|---|
| `SlotName` / `SlotObjeName` | `monomentSpawnernat7` / `monomentSpawnernat7_0` | slot identity (`nat7` = nation slot 7) |
| `MapName` | `Cz` | Death Valley internal map code |
| `ZoneID` | 6000 | Death Valley |
| `SIDSlotAIList` (SlotAIInfo) | SSid=**65001**, Count=1, RegTime=5400, DisappearTime=5 | the NPC it spawns: **65001**, one at a time, 5400 reg / 5 disappear |
| `pointList` | 1 × `bossPoint_C` `MonumentPoint_64` | the single spawn point |
| `Radius` | 5000 | slot activation radius (uu) |
| `Give Radius` | 7000 | reward radius (uu) |
| `Item ID` | **508160104** | the reward item the monument grants |
| `Maxgive` | 255 | max players rewarded |
| `Moniment Type` | **RiseMonomentType::DeadtPlayerNationSpawn (4)** | monument behaviour mode |
| `EnableSlot` / `Map Npc` / `IsLoadDB` | true / true / true | active at begin-play; persistent map NPC; row-driven |
| `IsFinalBoss` / `Is Dungeon` | false / false | not a dungeon/final-boss slot |

## RiseMonomentType enum (live)
`0 HiggerPlayer`, `1 DeadtPlayer`, `2 DeadPlayerNation`, `3 HiggerPlayerNationSpawn`,
`4 DeadtPlayerNationSpawn`, `5 SpawnOnly`, `6 _MAX`. The Monument of Fate uses **4** — spawn keyed to
the dead player's nation.

## Answers
- The monument is **not event-gated**: `Map Npc=true` + `EnableSlot=true` means `monomentSpawner_C`
  activates on level load and keeps NPC **65001** present (1 at a time, re-registered on RegTime). No
  start/event code drives it — it is a persistent Death Valley world spawner. The server just needs
  NPC 65001's row + the spawn point.
- Reward: on the monument condition it grants **Item 508160104** to up to **255** players within
  `Give Radius` 7000; the `Moniment Type` (4, DeadtPlayerNationSpawn) selects which players
  (dead-player-nation logic, server-side).
- `nat7` = the nation slot; sibling monuments (nat1..) are the per-nation copies.

Portal spawners (`PortalTimeSpawner_C`) are covered in A8 part 2 (separate live read at the Void portal).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

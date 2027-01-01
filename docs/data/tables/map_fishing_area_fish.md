# `content.map_fishing_area_fish` — catch table of a fishing area per tier

Mapping: [`../mapping/map_fishing_area_fish.toml`](../mapping/map_fishing_area_fish.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOFishingArea.Level1Drop .. Level4Drop (FishDropSetting) |
| Table status | guessed |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = fishing_area_fish); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 2,361 elements (+ empty slots) -> 2,361 (build 2026-12-23, 17.0.1: 3,139, `fishing_17_0_1`, P9-471) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors | Level1Drop .. Level4Drop of the 148 areas | catch tables | verified |
| SDK struct | `FishDropSetting` {FishInfo, DropCount} | types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 9 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 66 distinct, 0 NULL |
| `tier` | `N of LevelNDrop` | smallint | N of LevelNDrop (1..4; 5 and 6 since build 2026-12-17, empty in every area, K264); what selects the tier (rod or profession level) is unresolved | — | — | no | guessed | 1 .. 4, 4 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position in the array | — | — | no | verified | 0 .. 15, 16 distinct, 0 NULL |
| `fish_asset` | `FishInfo` | text | catch (FK fish) | — | — | no | verified | 41 distinct, 0 NULL |
| `drop_count` | `DropCount` | integer | weight of the catch in the draw (1..) | — | — | no | verified (Dorion, Lunaskar, Protean: equal to the official shares, forum F 31235 2026-12-23 and F 20948 2024-12-24); elsewhere guessed | 1 .. 40, 14 distinct, 0 NULL |

### 2a. Guessed columns

- `tier`: number from the Rise field name; meaning of the tier unresolved
- `drop_count`: the weight meaning is verified for the Dorion and kingdom areas (their lists equal the official percentages, F 31235, F 20948); the Haddar, Hagard and Death Valley weights differ from the official ones and the loader lays the official values over them (decision 1)

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `elements with FishInfo null and DropCount 0` | empty slots (counted by the extractor) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_fishing_area_fish_pkey` | (level_path, actor_name, tier, position) | 2361 rows, 2361 distinct keys (validated) |
| Foreign key | `map_fishing_area_fish_level_path_actor_name_fkey` | (level_path, actor_name) → content.map_fishing_area `ON DELETE RESTRICT` | 0 of 2361 rows violate it |
| Foreign key | `map_fishing_area_fish_fish_asset_fkey` | fish_asset → content.fish(fish_asset) `ON DELETE RESTRICT` | 0 of 2361 rows violate it |
| Index | `map_fishing_area_fish_fish_asset_idx` | (fish_asset) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The official weights of Haddar, Hagard (8 fish) and Death Valley (9 fish), and the Elite rod's catch of every Death Valley tier, are laid over the imported rows by the content loader (`ro_content::fishing::official`); the rows themselves stay the client's | the import keeps the client's data; K411 applies the forum's fishing weights with their source | forum F 31235 (2026-12-23), F 20948 (2024-12-24); K411 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~What selects tier 1..4~~ resolved 2026-12-22: the rod's `ItemLevel` (below 10, 20, 30, above), and a tier includes every lower one (`docs/phase-4/re-professions-server.md`) | coded | - |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** FishArea10 tier 1 position 0: GreenStarfish, drop_count 5.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

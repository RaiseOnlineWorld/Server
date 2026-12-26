# `content.map_gathering_node_tool` — tools that can gather a node, with experience and turn time per tool

Mapping: [`../mapping/map_gathering_node_tool.toml`](../mapping/map_gathering_node_tool.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | NativeObjeActor.PlayerEquipItems (CareerRequiredItems) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = gathering_node_tool); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 17,221 (33 nodes have none; 2, 4, 6 or 7 per node) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors / class defaults | PlayerEquipItems of the 3,387 nodes (instance 3,111, class default 276) | tool requirements | verified |
| SDK struct | `CareerRequiredItems` | types (DropTime double) | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 14 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 1852 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position in PlayerEquipItems | — | — | no | verified | 0 .. 6, 7 distinct, 0 NULL |
| `equipment_asset` | `EquipItemID` | text | tool asset that must be equipped (FK gathering_equipment); NULL in 172 entries (gathering without a tool) | — | — | yes | verified | 49 distinct, 172 NULL |
| `use_item_id` | `UseItemID` | integer | item needed in the inventory; 0 (none) in all 17,221 entries -> NULL | — | — | yes | verified | all NULL |
| `gain_experience` | `GainXP` | bigint | profession experience per turn (int32 in Rise, bigint by N-16) | — | — | no | verified | 0 .. 4800, 21 distinct, 0 NULL |
| `drop_time` | `DropTime` | double precision | time of one gathering turn with this tool (Rise double: 2 .. 36, shorter for better tools: Kazma3 15, Kazma4 12 on the same node); seconds (`guessed`: a timed official turn fits seconds, [`re-gathering.md` section 1d](../../phase-5/re-gathering.md); register "P5 T15b") | s | — | no | verified | 2.0 .. 36.0, 18 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `DropItem` | exploded into map_gathering_node_drop |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gathering_node_tool_pkey` | (level_path, actor_name, position) | 17221 rows, 17221 distinct keys (validated) |
| Foreign key | `map_gathering_node_tool_level_path_actor_name_fkey` | (level_path, actor_name) → content.map_gathering_node `ON DELETE RESTRICT` | 0 of 17221 rows violate it |
| Foreign key | `map_gathering_node_tool_equipment_asset_fkey` | equipment_asset → content.gathering_equipment(equipment_asset) `ON DELETE RESTRICT` | 0 of 17049 rows violate it |
| Index | `map_gathering_node_tool_equipment_asset_idx` | (equipment_asset) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Tool given as the equipment asset | Rise references the CareerRequiredItemsEquip asset, not the item; gathering_equipment maps it to the +0 item | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do upgraded tools (+1..+10, other item ids) count as their +0 asset? | tool check of Phase 4 | observation |
| 2 | Unit of drop_time (seconds?) and how DropSpeedBonus shortens it | **answered as guessed 2026-12-22** ([`re-gathering.md` section 1d](../../phase-5/re-gathering.md)): seconds, twice that without a premium, divided by 1 + the sum of the speed percents; a turn of another node class, timed, would settle it | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** Silver_C_1 (L_KalebDungeon) position 0: Kazma3, gain_experience 3600, drop_time 15.0; position 1: Enhanced_Kazma3.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

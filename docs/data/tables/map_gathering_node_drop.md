# `content.map_gathering_node_drop` — what one gathering turn can give, per node and tool

Mapping: [`../mapping/map_gathering_node_drop.toml`](../mapping/map_gathering_node_drop.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CareerRequiredItems.DropItem (CarftDropItem) |
| Table status | guessed |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `level_actor` (part = gathering_node_drop); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 98,101 (1 to 200 per tool) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Level actors / class defaults | DropItem lists of the 17,221 tool entries | items per turn | verified |
| SDK struct | `CarftDropItem` | types | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `level_path` | `LevelPath` | text | level package, e.g. /Game/Maps/Dorion/L_Dorion (as 14f zone_map.level_path) | — | — | no | verified | 14 distinct, 0 NULL |
| `actor_name` | `ActorName` | text | actor name in the level | — | — | no | verified | 1852 distinct, 0 NULL |
| `tool_position` | `—` | smallint | position of the tool in PlayerEquipItems | — | — | no | verified | 0 .. 6, 7 distinct, 0 NULL |
| `position` | `array position` | smallint | 0-based position in DropItem | — | — | no | verified | 0 .. 199, 200 distinct, 0 NULL |
| `item_id` | `ItemId` | integer | item of the node drop list; the list has no rate and repeats items (Worm 650007010 x20 on an excavation site); NULL where 0 (80 entries) | — | — | yes | guessed | 389043000 .. 650012350, 77 distinct, 80 NULL |
| `item_flag` | `FlagItem` | smallint | flag of the given item (10 NOT_TRADEMERCHANT in 889, else none) | — | ItemFlag | no | verified | 0 .. 10, 2 distinct, 0 NULL |
| `duration` | `Duration` | integer | item duration (0 in all) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `expiration_time` | `ExpirationTime` | integer | item expiry (0 in all) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |
| `rental_time` | `RentalTime` | integer | rental time (0 in all) | unresolved | — | no | verified | 0 .. 0, 1 distinct, 0 NULL |

### 2a. Guessed columns

- `item_id`: weak: the list may only be the candidate or display list; the official server probably draws from its own GATHERING_ITEM / GATHERING_ITEM_GROUP tables, which carry rate, count, rune, secondary and sub-group drops that the node list lacks (approval paper D7); repetition as weight is a fallback only

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `map_gathering_node_drop_pkey` | (level_path, actor_name, tool_position, position) | 98101 rows, 98101 distinct keys (validated) |
| Foreign key | `map_gathering_node_drop_level_path_actor_name_tool_fkey` | (level_path, actor_name, tool_position) → content.map_gathering_node_tool(level_path, actor_name, position) `ON DELETE RESTRICT` | 0 of 98101 rows violate it; the conventional name `..._tool_position_fkey` has 64 characters, one more than PostgreSQL keeps, so it is shortened (Task 14i implementation) |
| Foreign key | `map_gathering_node_drop_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 98021 rows violate it |
| Index | `map_gathering_node_drop_item_id_idx` | (item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Repetitions kept as rows (Rise shape) | the list order and repetition are the Rise data; a weight column would be our invention | K33 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is one entry drawn uniformly per turn (weight = repetition)? | status of item_id | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** Excavation_Site4_C_1 (L_KalebDungeon) tool 0: 20 entries of item 650007010 (Worm).
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

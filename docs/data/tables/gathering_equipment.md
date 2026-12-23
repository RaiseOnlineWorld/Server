# `content.gathering_equipment` — gathering tools as the nodes reference them

Mapping: [`../mapping/gathering_equipment.toml`](../mapping/gathering_equipment.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | CareerRequiredItemsEquip (49 data assets) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = CareerRequiredItemsEquip); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 49 -> 49 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | 49 `CareerRequiredItemsEquip` (`MineObjects/MineItemsDataAsset`: Axe, Hammer, Kazma, Knife, Kurek, Makas, Secateurs 1-4 and Enhanced 2-4) | all members | verified |
| 14e | `gathering_tool` (979 rows, every grade) | same item ids; bonuses equal in all 49 | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `equipment_asset` | `asset object path` | text | object path; map_gathering_node_tool references it | — | — | no | verified | 49 distinct, 0 NULL |
| `item_id` | `ItemId` | integer | tool item (+0 grade; FK item and 14e gathering_tool) | — | — | no | verified | 191331000 .. 191497000, 49 distinct, 0 NULL |
| `item_level` | `ItemLevel` | smallint | Rise ItemLevel; equals 14e gathering_tool.item_level in 19 of 49 (Axe, Makas: 1/10/20/30); the others hold 1..4 (Hammer, Kazma) or 1 (Knife, Kurek, Secateurs) where 14e has 10/20/30: which one the server checks is unresolved | — | — | no | verified | 1 .. 30, 7 distinct, 0 NULL |
| `gain_experience_bonus` | `GainXPBonus` | integer | experience bonus (0, 5, 7, 10); equals 14e gathering_tool.experience_bonus_percent in all 49 | — | — | no | verified | 0 .. 10, 4 distinct, 0 NULL |
| `drop_speed_bonus` | `DropSpeedBonus` | integer | turn speed bonus (0, 5, 7, 10); equals 14e gathering_tool.speed_bonus_percent in all 49 | — | — | no | verified | 0 .. 10, 4 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_equipment_pkey` | (equipment_asset) | 49 rows, 49 distinct keys (validated) |
| Unique | `gathering_equipment_item_id_key` | item_id | 49 distinct |
| Foreign key | `gathering_equipment_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 49 rows violate it |
| Import check | equipment_bonus_matches_tool | gain_experience_bonus, drop_speed_bonus = 14e gathering_tool experience_bonus_percent, speed_bonus_percent of item_id | 49 of 49 equal today; a difference is reported |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table although bonuses repeat 14e | the nodes reference the asset, and item_level differs from 14e in 30 of 49 | data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which tool level does the server check: asset ItemLevel or 14e item_level? | tool check | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** Kazma3: item_id 191393000, item_level 3, bonuses 0.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

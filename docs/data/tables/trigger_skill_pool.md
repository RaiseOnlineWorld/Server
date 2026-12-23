# `content.trigger_skill_pool` — random trigger skill pools of set items

Group facts, classification and the overlap comparison: `docs/data/pak-datatable-classification.md`, `task-14g-report.md`. Mapping: `docs/data/mapping/trigger_skill_pool.toml`.

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14g |
| Table status | verified |
| Approval | approved 2026-12-07 (K65) |
| Extractor | [`pak_datatable`](../pak-datatable-extractor.md); params and dropped paths in the mapping |
| Rows | 13 -> 13 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Skill/DT_TriggerSkillPoolWithItem` (one record per path, P66) | rows | verified |
| SDK struct | `TriggerSkillWithItem` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | field types | verified |
| RAM | `SET_ITEM.ReceiveDamageSkillPlayer`, `CauseDamageSkillPlayer` | values 1..13 = pool id (e.g. 9 on "Acc_PlusWillpower" = pool "3lüsetwillpower"), larger values = a skill id | observed |

Only one source exists for these values; no conflict.

### 1b. Inspiration (HDKO, K40)

none. The table is fully defined by Rise.

## 2. Columns

All values validated over all rows (`task-14g-report.md` §3).

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `trigger_pool_id` | `_row` | integer | pool id | — | — | no | verified | row key = TriggerPool.TriggerID (key_field) |
| `description` | `Description` | text | designer label | — | — | no | verified | FText source string; designer label naming the set (e.g. 3lüsetwillpower); not sent to players |

### 2a. Guessed columns

none

### 2b. Source columns not imported

The paths dropped by the extractor (with their reasons) are listed in the block `params` of the mapping and printed by `ro-import report`; `[[source.ignored]]` lists output fields not mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `trigger_skill_pool_pkey` | `(trigger_pool_id)` | 13 distinct |

No other index: content is loaded completely at boot (spec 11.4).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The label is an FText that is never shown; kept as the only name. | data | DataTable, SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Confirm in the combat phase that a set column value 1..13 means a pool (the label match is strong but read from data only). | nothing in Phase 0 | observation (K33) |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** key 9: '3lüsetwillpower'.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every enum column value exists in the catalog enum (checked against the SDK dump: 0 misses).

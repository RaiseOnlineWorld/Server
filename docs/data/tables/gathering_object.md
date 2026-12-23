# `content.gathering_object` — kinds of gatherable objects (trees, ores, plants, animals, digs, pearls)

Mapping: [`../mapping/gathering_object.toml`](../mapping/gathering_object.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | DT_GatheringObjectInfo (MMOCraftObjectInfo) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_datatable` (row_struct MMOCraftObjectInfo; 14g contract `pak-datatable-extractor.md`) |
| Rows | 101 -> 101 |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| DataTable | `data/database/pak_mmo_datatables.jsonl`: `/Game/MMO/DataTables/Gathering/DT_GatheringObjectInfo` (row struct MMOCraftObjectInfo) | 101 rows | verified |
| Cross-check | `C:\riseonlinepoc\data\raw\dt-runtime-json\DT_GatheringObjectInfo.json` | same rows | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `gathering_object_id` | `ID` | integer | object id (1000 woodcutting, 2000 archaeology, 3000 harvesting, 4000 skinning, 5000 herbalism, 6000 mining, 7000 quarrying, 8000 pearls) | — | — | no | verified | 1000 .. 8007, 101 distinct, 0 NULL |
| `row_name` | `row key` | text | row key, e.g. Dill(Lv2); unique; the client indexes by it | — | — | no | verified | 101 distinct, 0 NULL |
| `name` | `Name` | text | display name | — | — | no | verified | 101 distinct, 0 NULL |
| `crafting_type` | `CraftingType` | smallint | gathering profession | — | CraftSytemType | no | verified | 2 .. 18, 7 distinct, 0 NULL |
| `object_level` | `ObjectLevel` | integer | object level 1..5 | — | — | no | verified | 1 .. 5, 5 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_object_pkey` | (gathering_object_id) | 101 rows, 101 distinct keys (validated) |
| Unique | `gathering_object_row_name_key` | row_name | 101 distinct |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Key = ID, row name unique | 14g key kept; nodes refer to ID (ObjectDropID) | 14g |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none | | |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** 1001: OakTree(Lv1), Oak Tree (Lv1), crafting_type 2, object_level 1.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

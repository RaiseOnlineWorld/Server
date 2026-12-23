# `content.gathering_item` — server drop rule per gathering object (operator, created empty)

Mapping: [`../mapping/gathering_item.toml`](../mapping/gathering_item.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14i (professions, K60, K70) |
| Rise name | GATHERING_ITEM (server database table) |
| Table status | guessed |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (operator) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK | `ServerDataBase.LoadGatheringItemTable`, `LoadGatheringItemGroupTable`, `LoadGatheringItemSubGroupTable`; structs `GATHERING_ITEM`, `GATHERING_ITEM_GROUP`, `GATHERING_DROPDATA`, `GATHERING_DROPITEMDATA`; `MMOUtility.DumpQueryGatheringDropData_v2(object, min zone, max zone, zone name)` | the server database tables and how the server assembles a drop | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

`mining_fishing_items` (flat list per activity and zone) seen; not used: Rise has its own shape (K33).

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `gathering_item_id` | `ID` | integer | row id | — | — | no | verified | — |
| `gathering_object_id` | `ObjectId` | integer | object (FK gathering_object) | — | — | no | verified | — |
| `object_level` | `ObjectLevel` | integer | object level (Rise int32) | — | — | no | verified | — |
| `crafting_type` | `GatheringType` | smallint | gathering profession | — | CraftSytemType | no | verified | — |
| `equip_item_id` | `EquipItem` | integer | tool item that must be equipped (GATHERING_DROPDATA pairs it with a GatheringTools row) | — | — | no | verified | — |
| `use_item_id` | `UseItem` | integer | item needed in the inventory (GATHERING_ACTORITEM.UseItemTable) | — | — | no | verified | — |
| `gain_experience` | `GainXP` | bigint | profession experience per turn (int32, bigint by N-16) | — | — | no | verified | — |
| `drop_time` | `DropTime` | integer | time of one turn (int32 here; double in the node data, float in GATHERING_ACTORITEM) | unresolved | — | no | verified | — |
| `item_group_id` | `iItem` | integer | drop group of the turn (gathering_item_group.group_id) | — | — | no | guessed | — |
| `secondary_item_group_id` | `iSecondaryItem` | integer | group of the secondary drop (GATHERING_DROPDATA.SecondaryDropItem) | — | — | no | guessed | — |

### 2a. Guessed columns

- `item_group_id`: GATHERING_DROPDATA has exactly one group list (DropItems) and one secondary item; iItem and iSecondaryItem are the only references in GATHERING_ITEM; not observed
- `secondary_item_group_id`: as item_group_id

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_item_pkey` | (gathering_item_id) | operator rows, one per gathering_item_id |
| Foreign key | `gathering_item_gathering_object_id_fkey` | gathering_object_id → content.gathering_object(gathering_object_id) `ON DELETE RESTRICT` | no rows yet |
| Index | `gathering_item_gathering_object_id_idx` | (gathering_object_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Rise shape, created empty, filled by the operator (like the 14e drop groups, K51) | the official server loads these tables from its own database; the client has no rows | SDK, K51 |
| 2 | iItem / iSecondaryItem coded as guessed group references | GATHERING_DROPDATA has one group list and one secondary item; nothing else in GATHERING_ITEM can point to them (approval paper D7 option) | SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Do the node drop lists (C4) or these tables drive the official drop? | which data Phase 4 draws from | observation of gathering on the official server |
| 2 | Meaning of iItem / iSecondaryItem confirmed? | status of two columns | observation; Node peer |

## 6. Verification

- **Mapping vs migration:** the mapping columns, `ty` and `nullable` equal `information_schema.columns`.
- Operator / server rows are never touched by the import (K52).

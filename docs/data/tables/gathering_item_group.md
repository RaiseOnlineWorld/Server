# `content.gathering_item_group` — items of a gathering drop group per zone range, with chance (operator, created empty)

Mapping: [`../mapping/gathering_item_group.toml`](../mapping/gathering_item_group.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14i (professions, K60, K70) |
| Rise name | GATHERING_ITEM_GROUP (server database table) |
| Table status | verified |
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

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `gathering_item_group_id` | `ID` | integer | row id | — | — | no | verified | — |
| `group_id` | `GroupID` | integer | group number | — | — | no | verified | — |
| `crafting_type` | `GatheringType` | smallint | gathering profession | — | CraftSytemType | no | verified | — |
| `minimum_zone_id` | `MinZoneID` | integer | lowest zone the row applies to (node object_drop_zone_id falls in MinZoneID .. MaxZoneID) | — | — | no | verified | — |
| `maximum_zone_id` | `MaxZoneID` | integer | highest zone the row applies to | — | — | no | verified | — |
| `item_id` | `ItemId` | integer | item given (FK item) | — | — | no | verified | — |
| `item_duration` | `ItemDuration` | integer | item duration | unresolved | — | no | verified | — |
| `item_count` | `ItemCount` | integer | number of items given | — | — | no | verified | — |
| `rune_type` | `RuinType` | integer | rune type of the item (Rise int32, no enum declared) | — | — | no | verified | — |
| `item_flag` | `ItemFlag` | smallint | item flag (Rise byte here; GATHERING_DROPITEMDATA declares the enum ItemFlag for the same value) | — | ItemFlag | no | verified | — |
| `item_expiration_time` | `ItemExpirationTime` | integer | item expiry | unresolved | — | no | verified | — |
| `drop_rate` | `Droprate` | integer | chance; scale not proven (N-15) | unresolved | — | no | verified | — |
| `verified_on` | — | date | the day of the recording the chance was measured in; NULL = not measured by a recording (K239 (1), (4)) | — | — | yes | verified | — |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `gathering_item_group_pkey` | (gathering_item_group_id) | operator rows, one per gathering_item_group_id |
| Foreign key | `gathering_item_group_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | no rows yet |
| Index | `gathering_item_group_item_id_idx` | (item_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Zone range per row | MinZoneID..MaxZoneID: node object_drop_zone_id (1000 .. 17000) fits; DumpQueryGatheringDropData_v2 queries by object and zone range | SDK, data |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Row struct of LoadGatheringItemSubGroupTable (no GATHERING_ITEM_SUBGROUP struct in the SDK; GATHERING_DROPDATA.SubGroupDropItems is a map) | a sub-group table cannot be designed yet (R-PROTO-1) | SDK of a later build; observation |
| 2 | Scale of drop_rate, units of item_duration and item_expiration_time | units | observation |

## 6. Verification

- **Mapping vs migration:** the mapping columns, `ty` and `nullable` equal `information_schema.columns`.
- Operator / server rows are never touched by the import (K52).

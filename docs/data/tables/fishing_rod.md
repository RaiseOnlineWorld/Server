# `content.fishing_rod` — fishing rods: level, catch time window, bonuses

Mapping: [`../mapping/fishing_rod.toml`](../mapping/fishing_rod.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOFishEquip (29 data assets) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = MMOFishEquip); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 29 -> 29 (build 2026-12-04); 59 -> 59, 33 of them `Enhanced` (build 2026-12-23, 17.0.1, `fishing_17_0_1`, P9-471) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | 29 `MMOFishEquip` (`FishSystem/FishAsset`) | all members | verified |
| SDK struct | `MMOFishEquip : DataAsset` | types | verified |
| 14e | `gathering_tool` holds the same rods (132 rows) with tool bonuses | item side | verified |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `fishing_rod_asset` | `asset object path` | text | object path; fishing areas list allowed rods by it | — | — | no | verified | 29 distinct, 0 NULL |
| `item_id` | `ItemId` | integer | rod item (FK item) | — | — | no | verified | 191381000 .. 191389010, 29 distinct, 0 NULL |
| `item_level` | `ItemLevel` | smallint | rod level (1, 10, 20, 30, 40) | — | — | no | verified | 1 .. 40, 5 distinct, 0 NULL |
| `minimum_watch_fish_time` | `MinWatchFishTime` | real | start of the catch time window; absent in BigRodLevel3 and Enhanced_BigRodLevel3 = native default 10.0 (between the 12-18 of level 2 and the 8-12 of level 4) | unresolved | — | no | verified | 5.0 .. 16.0, 5 distinct, 0 NULL |
| `maximum_watch_fish_time` | `MaxWatchFishTime` | real | end of the catch time window; absent in the same 2 rods = native default 15.0 | unresolved | — | no | verified | 6.0 .. 20.0, 6 distinct, 0 NULL |
| `watch_speed_bonus` | `WachSpeedBonus` | real | Rise WachSpeedBonus (typo of Watch); set in 3 rods, else 0 | — | — | no | verified | 0.0 .. 7.0, 4 distinct, 0 NULL |
| `rate_bonus` | `RateBonus` | real | Rise RateBonus; set in 13 rods, else 0 | — | — | no | verified | 0.0 .. 20.0, 10 distinct, 0 NULL |
| `experience_bonus` | `XpBonus` | real | Rise XpBonus; set in 13 rods, else 0 | — | — | no | verified | 0.0 .. 20.0, 10 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `fishing_rod_pkey` | (fishing_rod_asset) | 29 rows, 29 distinct keys (validated) |
| Unique | `fishing_rod_item_id_key` | item_id | 29 distinct |
| Foreign key | `fishing_rod_item_id_fkey` | item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 29 rows violate it |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table next to 14e gathering_tool | different data: catch time window and fishing bonuses | data |
| 2 | BigRodLevel3 and Enhanced_BigRodLevel3 get the native window 10..15 | Default__MMOFishEquip MinWatchFishTime 10.0, MaxWatchFishTime 15.0 (not 0/0) | memory dump |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Units of the watch times; unit of the bonuses | unit unresolved | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `.../FishAsset/BasicRodLevel1.BasicRodLevel1`: item_id 191382000, item_level 1, minimum 16, maximum 20.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

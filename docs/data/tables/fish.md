# `content.fish` — fish and other catches

Mapping: [`../mapping/fish.toml`](../mapping/fish.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14i (professions, K60, K70) |
| Rise name | MMOFishInfo (41 data assets) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`) |
| Extractor | `pak_data_asset` (class = MMOFishInfo); contract: [profession-sources.md](../profession-sources.md) |
| Rows | 41 -> 41 (riserehberi lists 39: 2 pak-only, another EXP for Shrimp) (build 2026-12-23, 17.0.1: the same 41, P9-471) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Data asset | 41 `MMOFishInfo` (`/Game/MMO/MMOObje/FishSystem/FishAsset/Baliklar`; the gap analysis assumed none in the pak) | all members | verified |
| SDK struct | `MMOFishInfo : DataAsset` | types | verified |
| Fan guide | riserehberi fishing page, 39 fish (P55) | cross-check: 35 of 36 EXP equal | guessed |
| Memory dump | `RiseOnline_InZone_20261203_173509.dmp`: native class default object `Default__<class>` read with `tools/ro-ramtables` (throwaway reader, profession-sources.md section 3a) | values of members the assets do not store | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `fish_asset` | `asset object path` | text | object path; fishing areas reference it | — | — | no | verified | 41 distinct, 0 NULL |
| `name` | `Name` | text | display name (FText source string) | — | — | no | verified | 41 distinct, 0 NULL |
| `drop_item_id` | `DropItem` | integer | item given for the catch (FK item) | — | — | no | verified | 650004010 .. 650014106, 41 distinct, 0 NULL |
| `is_countable` | `bIsCountable` | boolean | Rise bIsCountable; absent in all 41 = native default true (memory dump) | — | — | no | verified | true 41, false 0 |
| `fish_weight` | `FishWeight` | integer | 2 (38 fish) or 10 (3) | — | — | no | verified | 2 .. 10, 2 distinct, 0 NULL |
| `watch_minimum` | `WatchMin` | real | Rise WatchMin; set in 4 fish (10, 20), the other 37 = native default 5.0 | — | — | no | verified | 5.0 .. 20.0, 3 distinct, 0 NULL |
| `watch_rate` | `WatchRate` | real | 5 .. 95 | — | — | no | verified | 5.0 .. 95.0, 18 distinct, 0 NULL |
| `fish_experience` | `FishExp` | real | profession experience per catch; float in Rise (integral values), kept real although N-16 asks bigint for experience (reviewer note); riserehberi lists the same value for 35 of 36 fish | — | — | no | verified | 4.0 .. 4960.0, 35 distinct, 0 NULL |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `Icon, FishMesh` | client visuals |
| `Description` | client text |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `fish_pkey` | (fish_asset) | 41 rows, 41 distinct keys (validated) |
| Unique | `fish_drop_item_id_key` | drop_item_id | 41 distinct |
| Foreign key | `fish_drop_item_id_fkey` | drop_item_id → content.item(item_id) (14b) `ON DELETE RESTRICT` | 0 of 41 rows violate it |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Imported from the pak instead of the riserehberi seed of K60 | Rise's own 41 assets exist; riserehberi only confirms them (one difference: the EXP of Shrimp) | export (user decision asked) |
| 2 | fish_experience stays real: recorded exception to N-16 | Rise declares FishExp as a float; a bigint column would change the source type; all 41 values are integral | R-DATA-1, reviewer |
| 3 | The Shrimp teaches 32 a catch, not the row's 50: the content loader lays the official value over it (`ro_content::fishing::official`); every other fish equals the guide | the official guide lists 32 | forum F 31235 (2026-12-23); K411 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `bIsCountable` (true for every fish through the native default) | nothing; imported as stored | observation |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** `.../Baliklar/HorseMackerel.HorseMackerel`: Horse Mackerel, drop_item_id 650004050, fish_weight 2, watch_rate 90, fish_experience 24.
- **Mapping vs migration:** the mapping columns and types equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum (checked by the prototype against the SDK enum dump).

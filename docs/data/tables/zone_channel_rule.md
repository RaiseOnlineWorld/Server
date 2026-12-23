# `content.zone_channel_rule` — rules of one channel of a zone (crafting, fishing, drops)

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned) |
| Rows | 21 (observed, section 7; migration `content/0090`, K211) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `ChannelSpesificRulesData` | columns | verified |
| Memory dumps | MMOGameState.zoneChannelInfo empty in both dumps | no rows in the client | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `m_nZoneNumber` | integer | zone (content.zone_definition) | — | — | no | verified |  |
| `channel_id` | `ChannelId` | integer | channel number (KanalID) | — | — | no | verified |  |
| `is_row_enable` | `IsRowEnable` | boolean | the ROW Assistant (player helper) may run on the channel (Phase 4 Task 33; read as "rule row active" before) | — | — | no | verified |  |
| `is_crafting_disabled` | `IsCraftingDisabled` | boolean | crafting disabled | — | — | no | verified |  |
| `is_fishing_disabled` | `IsFishingDisabled` | boolean | fishing disabled | — | — | no | verified |  |
| `is_all_drop_disabled` | `IsAllDropDisabled` | boolean | all drops disabled | — | — | no | verified |  |
| `is_item_drop_disabled` | `IsItemDropDisabled` | boolean | item drops disabled | — | — | no | verified |  |
| `is_gold_drop_disabled` | `IsGoldDropDisabled` | boolean | gold drops disabled | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `zone_channel_rule_pkey` | (zone_id, channel_id) |  |
| Foreign key | `zone_channel_rule_zone_id_fkey` | -> content.zone_definition(zone_id) ON DELETE RESTRICT |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Own table | rules differ per channel (struct carries ChannelId) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Values per channel | crafting/fishing/drops | observation |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** -.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

## 7. Observed rows (Phase 4 Task 33, K211)

`zoneChannelInfo` and `CurrentChannelSpesificRules` of the official sessions of 2026-12-06, 2026-12-10 and 2026-12-12 (`ro-pcap walk-zone`). Every other flag was false. Two game servers were seen.

| Zone | `IsRowEnable` true | false |
|---|---|---|
| 2000 Lunaskar Kingdom | 3, 4, 5, 7; 2 on the smaller server | 1 |
| 3000 Haddar Highlands | 3, 4, 5, 7, 8 | 1 |
| 6000 Death Valley | 1 | |
| 7000 Dorion | 1 to 10 | 1 and 2 on the smaller server |

This fits the official guide: the assistant runs "except on the first channels". A false channel has no row. With `[items] helper_every_channel = true` the assistant runs on every served channel and the rows decide nothing for it.

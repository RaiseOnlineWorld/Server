# `content.zone_requirement` — battle point range a character needs to enter a zone; empty until observed

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14f |
| Table status | verified |
| Approval | approved 2026-12-07 (K63; group decisions D1-D5 K62), recorded in `docs/data/tables/_approvals.md` |
| Extractor | none (server_owned) |
| Rows | 0 (schema only until observed) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `ZoneRequirement`; `MMOGameState.m_ZoneRequirementInfo : TMap<int32, ZoneRequirement>` | columns | verified |
| Memory dumps | the map is empty in both dumps | no rows | verified |

Authority: Rise client data (authoritative-source-map); where values of the same field disagree, the wire (observed) wins over client defaults.

### 1b. Inspiration (HDKO, K40)

none.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `zone_id` | `ZoneID` | integer | zone (content.zone_definition) | — | — | no | verified |  |
| `minimum_battle_point` | `MinBattlePoint` | integer | lowest battle points | — | — | no | verified |  |
| `maximum_battle_point` | `MaxBattlePoint` | integer | highest battle points | — | — | no | verified |  |
| `minimum_seasonal_battle_point` | `MinSeasonalBattlePoint` | integer | lowest seasonal battle points | — | — | no | verified |  |
| `maximum_seasonal_battle_point` | `MaxSeasonalBattlePoint` | integer | highest seasonal battle points | — | — | no | verified |  |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none: every source column is mapped.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `zone_requirement_pkey` | (zone_id) | map key |
| Foreign key | `zone_requirement_zone_id_fkey` | -> content.zone_definition(zone_id) ON DELETE RESTRICT |  |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Battle points stay integer | not in the N-16 list (int32 in Rise) | data / SDK |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which zones have requirements | zone entry | observation |

## 6. Verification

- **No import:** server-owned; the import never touches the table.
- **Seed check:** -.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Enum values:** every value of each enum column exists in the catalog enum.

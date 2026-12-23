# `content.zone_bonus` — experience, gold and battle point bonus per zone

Mapping: [`../mapping/zone_bonus.toml`](../mapping/zone_bonus.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | schema_only |
| Task group | 14e |
| Table status | verified |
| Approval | approved 2026-12-07 as an empty design (K56; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (no source rows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `ZONE_BONUS` | declared columns and types | verified |
| SDK struct | `ZONE_BONUS_PERCENT : TableRowBase` | shape (all int32) | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `zone_id` | `nZoneNo` | integer | Zone | — | — | no | verified |
| `experience_percent` | `nExpPercent` | smallint | Experience percentage of the zone | percent_x1 | — | no | verified |
| `noah_percent` | `nNoahPercent` | smallint | Gold percentage of the zone | percent_x1 | — | no | verified |
| `loyalty_percent` | `nLoyaltyPercent` | smallint | Battle point percentage of the zone | percent_x1 | — | no | verified |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `m_MilitaryCount` | meaning not resolved (name only, no reader in the client); not coded (R-PROTO-1) |
| `m_ZoneKickCount` | meaning not resolved (name only, no reader in the client; SDK m_KickCount); not coded (R-PROTO-1) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `zone_bonus_pkey` | `(zone_id)` | one row per zone; the source declares no key |
| Foreign key | `zone_bonus_zone_id_fkey` | → `content.zone_definition(zone_id)` (14f) `ON DELETE RESTRICT` | a bonus for an unknown zone is refused; created by the cross-group migration content 0011 (ruling P64) |
| Check | `zone_bonus_experience_percent_check`, `zone_bonus_noah_percent_check`, `zone_bonus_loyalty_percent_check` | each `>= 0` | a negative percentage would take something away |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `zone_id integer` although the schema says smallint | Shared type of all groups; the SDK struct is int32 | design contract; SDK |
| 2 | The `note` column of the `_format.md` example is dropped | Not in Rise and not needed | R-DATA-6 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is 100 "normal", or is 0 "no bonus"? An operator who guesses wrong doubles or removes all experience | first rows | observation; must be answered before the first row is written |
| 2 | Meaning of `m_MilitaryCount` and `m_ZoneKickCount`; they are re-added as columns once resolved | nothing until resolved | observation |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.

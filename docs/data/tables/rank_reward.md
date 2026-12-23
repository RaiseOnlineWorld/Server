# `content.rank_reward` — items for the first places of a ranking

Mapping: [`../mapping/rank_reward.toml`](../mapping/rank_reward.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | imported |
| Task group | 14e |
| Table status | guessed (see 2a) |
| Approval | approved 2026-12-07 with data (K55/K56; `_approvals.md`) |
| Extractor | none |
| Rows | 10 → 10 (the client loads only rows with `ItemID > 0`) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema | `signature_scan/sqlite_master_game_db.sql`: `RANK_REWARDS` | declared columns and types | verified |
| Client memory | `dump_ram_RANK_REWARDS.jsonl` (10 rows) | row data | verified |
| SDK struct | `PlayerRankingRewardInfo` | shape | verified |
| Client code | `GetRankingRewardInfo`, loader filter `ItemID > 0` (E-11) | matching of place, nation, class, zone | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `rank_reward_id` | `Id` | integer | Row number | — | — | no | verified |
| `reward_group_id` | `GroupID` | integer | Ranking group; 0 in all rows. EPlayerRankingGroups is the likely enum, not proven | — | — | no | guessed |
| `ranking_index` | `RankingIndex` | integer | Place in the ranking that gets the item (1..10) | — | — | no | verified |
| `zone_id` | `ZoneID` | integer | Zone of the ranking; 0 = every zone. 6000 in all rows | — | — | no | verified |
| `nation` | `Nation` | integer | 1 or 2 = only that nation; any other value = both | — | Nation | no | verified |
| `player_job` | `PlayerJob` | integer | 0 = every class, else only that class; 0 in all rows | — | — | no | verified |
| `item_id` | `ItemID` | integer | Full item number of the reward | — | — | no | verified |
| `item_duration` | `ItemDuration` | integer | Written to the Duration member of the created item (durability or charges, defined by the item); for equipment the client shows the item default instead | unresolved | — | no | verified |
| `item_count` | `ItemCount` | integer | Number of pieces | — | — | no | verified |
| `rune_type` | `RuinType` | integer | Presumably the rune the item carries; 0 in all rows | — | — | no | guessed |
| `item_flag` | `ItemFlag` | integer | Trade restriction of the created item | — | ItemFlag | no | verified |
| `item_expiration_time` | `ItemExpirationTime` | integer | 0 = never expires; below 10,000,000 = MINUTES after the item is received; from 10,000,000 on = Unix time in seconds (client tooltip, evidence E-8); it has no unit because the value is either minutes or a Unix time | — | — | no | verified |
| `drop_rate` | `DropRate` | integer | Chance of the reward; 10000 in all rows, which fits "always" on the 1/10,000 scale of other Rise rates | unresolved | — | no | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `reward_group_id` | only value 0 exists; the enum link is inferred from the name |
| `rune_type` | only value 0 exists; Rise uses "Ruin" for "Rune" (RuinStoneRuneTypes.RuneType is an ERuinType) |
| `drop_rate` | scale inferred from one value |

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `GroupDescription` | schema column; not kept by the client |
| `Status` | schema column; not kept by the client and not used as a filter when it loads the table |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `rank_reward_pkey` | `(rank_reward_id)` | 10 rows, 10 distinct ids (12..21) |
| Foreign key | `rank_reward_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | 0 of 10 rows violate it |
| Index | `rank_reward_item_id_idx` | `(item_id)` | foreign key |

No checks on values: an import must not fail because a newer client adds a value (N-19).

`zone_id`: no foreign key, because 0 means every zone; 6000 is also missing in the prototype zone list (10 of 10 rows), reported to 14f.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `GroupID` → `reward_group_id` | `group_id` alone would not say which group (N-9) | naming standard |
| 2 | All matching rows belong to the reward, not only the first | The client function returns a list | E-11 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | `Status` is unknown, so a row may be switched off on the official server | Phase 7 rankings | observe the reward window of zone 6000 |
| 2 | Which zone is 6000? | Phase 7 | 14f; observation |
| 3 | Scale of `drop_rate` and meaning of `rune_type`, `reward_group_id` | Phase 7 | rows with other values are needed |

## 6. Verification

- **Parity:** `ro-import report` diff for this table is 0.
- **Sample row:** rank_reward_id 14 equals the source row column by column.
- **References:** the counts in section 3 are asserted by the group test.
- **Mapping vs migration:** columns and types equal `information_schema.columns`.
- **Enum values:** every value exists in the catalog enum.

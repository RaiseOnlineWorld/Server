# `content.item_drop_limit` — per-item drop cap (operator table, modelled on the Rise struct DopLimit)

Mapping: [`../mapping/item_drop_limit.toml`](../mapping/item_drop_limit.toml). Client evidence (E-n): [economy-client-evidence.md](../economy-client-evidence.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14e |
| Table status | guessed (the two reset periods, see 2a; the caps are verified) |
| Approval | approved 2026-12-07 as an empty operator table (K61; `_approvals.md`) |
| Extractor | none |
| Rows | 0 (no source rows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `DopLimit` (ItemId, ItemMaxDrop, ResetMinutes, ItemRuinMaxDrop, ResetRuinMinutes, ItemCurrentDrop, ItemCurrentRuinDrop, CurrentTime, CurrentTimeRuin) | members | verified |
| Client code | drop generator body 0x1457921B0, `direct_item` and `group_pick` (`docs/phase-3/formulas-progression-loot.md` = `fpl` §5.3) | `ItemMaxDrop` and `ItemRuinMaxDrop` are caps compared with the running counters `ItemCurrentDrop` / `ItemCurrentRuinDrop`; 0 means no cap; a capped item stops every capped drop while a pending item is set; the reset periods are not read | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `item_id` | `ItemId` | integer | Item whose drops are capped | — | — | no | verified |
| `item_maximum_drop` | `ItemMaxDrop` | integer | Cap on the drops of the item, against the running counter `ItemCurrentDrop`; 0 = no cap (`if lim.ItemMaxDrop != 0`, `fpl` §5.3) | — | — | no | verified |
| `reset_minutes` | `ResetMinutes` | integer | Length of the period in minutes (not read by the generator) | minutes | — | no | guessed |
| `item_rune_maximum_drop` | `ItemRuinMaxDrop` | integer | Cap on the drops of the item with rune slots, against `ItemCurrentRuinDrop`; 0 = no cap; once reached, the item still drops without rune slots | — | — | no | verified |
| `reset_rune_minutes` | `ResetRuinMinutes` | integer | Length of that period in minutes | minutes | — | no | guessed |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `reset_minutes` | member name only; the generator does not read it, and the code that clears the pending item (`ServerDropLimitUpdate` / `ClinetDropLimitUpdate`) was not read (`fpl` O10) |
| `reset_rune_minutes` | as `reset_minutes` |

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `item_drop_limit_pkey` | `(item_id)` | one cap per item |
| Foreign key | `item_drop_limit_item_id_fkey` | → `content.item(item_id)` (14b) `ON DELETE RESTRICT` | a wrong item number is refused |
| Check | `item_drop_limit_item_maximum_drop_check`, `item_drop_limit_item_rune_maximum_drop_check` | each `>= 0` | a negative cap has no meaning |
| Check | `item_drop_limit_reset_minutes_check`, `item_drop_limit_reset_rune_minutes_check` | each `> 0` | a period of 0 would never reset |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | The four counter members are not content | `ItemCurrentDrop`, `ItemCurrentRuinDrop`, `CurrentTime`, `CurrentTimeRuin` change while the server runs; they are runtime state | SDK |
| 2 | 0 = no cap, as the client reads it | the generator tests each cap only when it is not 0 (Task 13b; the former open question "no drop at all, or no cap?" is answered). Loaded as `ro_content::DropLimit::{item_cap, rune_cap}` (`None` for 0) | `fpl` §5.3 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is the cap per server, per channel or per zone? Must the counters survive a restart (then a `game` table)? | Phase 4 drops | observation |
| 2 | When does a capped item drop again (the reset periods, the pending item)? | Task 30 | the decompile of `ClinetDropLimitUpdate` and `ServerDropLimitUpdate` (`fpl` O10) |

## 6. Verification

- **Empty:** the table has 0 rows after an import, and an import does not change rows added by hand.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Loader (db):** `drop_limit_zero_means_no_cap` (`crates/ro-content/tests/phase3_drops.rs`).
- **Mapping vs migration:** columns and types equal `information_schema.columns`.

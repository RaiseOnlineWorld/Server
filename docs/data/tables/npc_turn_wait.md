# `content.npc_turn_wait` — the measured wait of a monster's scripted turn

Mapping: [`../mapping/npc_turn_wait.toml`](../mapping/npc_turn_wait.toml). Evidence: [`docs/phase-9/k357-data/k357-monster-skills.csv`](../../phase-9/k357-data/k357-monster-skills.csv) and [`docs/phase-4/monster-skills.md`](../../phase-4/monster-skills.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 9, P9-258 |
| Table status | guessed |
| Approval | 2026-12-29 (K407 (4), user: the Snowman gets its own measured wait; `MonsterTurnWaitPercent` stays 100); migration content 0925 |
| Extractor | none |
| Rows | 2 (the Snowman 62002) |

## 1. Sources

| Source | What it gives | Status |
|---|---|---|
| Official recording of 2026-12-25 (client build 2026-12-17), K357 per-monster file | the time between two casts of each of the Snowman's two turns below full health: 29951060 (`MultiCastAgreeAlanSkill`) median 3548 ms of 20 (2544 to 9671), 29951061 (`AIFlyAtack`) median 4216 ms of 15 (3408 to 6585) | observed (the intervals); the wait taken from them is guessed |
| `content.npc_agree_mode` | the two rows' columns: health trigger, 10 to 20 s | verified (client data) |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status |
|---|---|---|---|---|---|---|---|
| `row_name` | — | text | the `npc_agree_mode` row (the monster number, or a variant row such as `8325_0`) | — | — | no | guessed |
| `magic_id` | — | integer | every turn of that row that casts this skill | — | — | no | guessed |
| `minimum_wait_milliseconds` | — | integer | the shortest wait before the turn fires and between two of its casts | ms | — | no | guessed |
| `maximum_wait_milliseconds` | — | integer | the longest (equal to the minimum: a fixed wait) | ms | — | no | guessed |
| `row_status` | — | text | `verified`, `observed` or `guessed` | — | — | no | guessed |
| `row_basis` | — | text | the evidence of the row | — | — | no | guessed |

### 2a. Guessed columns

All: each wait is the median of the recorded intervals, and the casts of the two turns hold each other back (one cast at a time), so the true wait may be a little shorter.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `npc_turn_wait_pkey` | `(row_name, magic_id)` | one wait for each turn skill of a row |
| Check | `npc_turn_wait_minimum_check`, `npc_turn_wait_maximum_check` | minimum above 0, maximum not below it | the loader stops the boot on the same |
| Foreign key | none | — | the import fills `npc_agree_mode` after the migrations |

## 4. How it is used

`ro_content::load::ai` reads the rows and sets `AgreeNumbers::measured_waits` on every turn of the row that casts the skill; `AgreeTurn::cast` then takes it in place of the pair the turn's trigger reads (health, random time or time). The health window, the aim and every other column stay. A row that names no turn of the build changes nothing. `MonsterTurnWaitPercent` (100) still applies to the result.

## 5. Open questions

| # | Question | Who |
|---|---|---|
| 1 | A boss recording (step 18) measures a boss's turns; then the bosses get their rows here, or the shared percent changes | controller |

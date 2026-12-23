# `game.character_helper` — the ROW Assistant time of a character

> **Approved by the user on 2026-12-22 (K211)**, with the two balances split into bought and used the same day (decision 3). Phase 4 Task 33; migration `migrations/game/0080_character_helper.sql`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 4 (Task 33; closes G-P4-18) |
| Table status | verified (what is kept); decided by the user (the owner) |
| Approval | approved 2026-12-22 (K211; `_approvals.md`) |
| Extractor | none |
| Rows | none at install; one row per character that used the assistant or one of its items, written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK | `PlayerControllerNative.PlayerAIDb` (+0xCE0): `MMOPlayerHelperDb` | the record the server keeps per player | verified |
| Captures | 20 `ClinetGetStatus` and 4 s2c 0x83 of three official sessions (`phase3/official/player-helper.jsonl`) | the values: 338 Magic Puppet minutes, 117 free minutes left, 455 in total, 205 seconds used, period start 2024-06-12 22:00:00; on the other game server every value 0 and the date 0001-01-01 | verified |
| Client windows | `AutomaticAttack_C`, `Automatic_Main_C` (cooked Blueprints) | what each number means | verified |
| Official guides | forum, "R.o.w Assistant Guide"; patch notes 3.0.3 | the daily limits, the reset at 22:00, Power Up 3 hours, Magic Puppet 7 hours | official text, older than the build |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | owner | — | — | no | decided | K211: the character |
| `period_started_at` | `FreeBegin`, `PremiumBegin` | timestamptz | start of the daily period the "left" and "today" values belong to; NULL = the assistant never ran. 22:00 at UTC+3, 19:00 UTC (K219 (5)); a period saved with the earlier hour (22:00 UTC) keeps its numbers up to the next reset | — | — | yes | verified | both members are equal in every capture; one column |
| `magic_puppet_bought_seconds` | from `HelperTotalMinutes` | bigint | every second ever added by a Magic Puppet | s | — | no | verified | written only by the item transaction that uses the item up; `HelperTotalMinutes` is bought minus used |
| `magic_puppet_used_seconds` | from `HelperTotalMinutes` | bigint | what of it ran | s | — | no | verified | written only by the character save; seconds, so that a stop loses no part of a minute |
| `power_up_bought_seconds` | from `HelperPowerTotalMinutes` | bigint | every second ever added by a Power Up | s | — | no | verified | as Magic Puppet |
| `power_up_used_seconds` | from `HelperPowerTotalMinutes` | bigint | what of it ran | s | — | no | verified | as Magic Puppet |
| `free_left_seconds` | `HelperFreeCurrentMinutes` | integer | daily free time left; set at the first start of a period | s | — | no | verified | 117 minutes beside 205 seconds used: 120 minutes at the start |
| `magic_puppet_day_left_seconds` | `HelperPremiumLimit` | integer | Magic Puppet time that may still be used in the period | s | — | no | guessed | the window calls it "Daily Magic Puppet time left"; the captures hold 0, so what the official server writes there is open |
| `power_up_day_left_seconds` | `HelperPremiumPowerCurrentMinutes` | integer | Power Up time that may still be used in the period | s | — | no | guessed | the window calls it "Daily Power Up time left"; 0 in the captures |
| `used_today_seconds` | `HelperTotalDailyMinutes` | integer | time the assistant ran in the period | s | — | no | verified | seconds, whatever the name says: the window shows it as "h:m:s / 10:00:00" |

`HelperPremiumCurrentMinutes` ("Total Minutes") is not stored: free time left plus both balances (455 = 117 + 338 + 0).

### 2a. Guessed columns

`magic_puppet_day_left_seconds`, `power_up_day_left_seconds`.

### 2b. Source columns not imported

| Source value | Reason |
|---|---|
| `HelperFreeLimit`, `HelperPremiumPowerLimit` | 0 in every capture; no window reads them |
| `IsUpdate`, `IsActive` | false in every capture; no script read uses them |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_helper_pkey` | `(character_id)` | one balance per character |
| Foreign key | `character_helper_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Check | `character_helper_magic_puppet_check` | `magic_puppet_used_seconds BETWEEN 0 AND magic_puppet_bought_seconds` | no more is used than was bought |
| Check | `character_helper_power_up_check` | `power_up_used_seconds BETWEEN 0 AND power_up_bought_seconds` | same |
| Check | `character_helper_seconds_check` | the four other second columns `>= 0` | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Read with the character's entry, the used time written with its save and only once it changed | no database access per event | K171 |
| 2 | A missing row means every value 0 | the captured state of a player that never used the assistant | captures |

| 3 | Each balance is two columns with one writer each: the item transaction adds to "bought" in the transaction that uses the item up, the save writes "used" | one balance column would be written by both. A save built before an item use, or the final save after a commit whose answer was lost, would then take the bought time back. With the split it can do neither that nor add it twice | K211, controller 2026-12-22 |
| 4 | A save clamps "used" to "bought" and logs an error, it does not fail | the rest of the character must be saved whatever happens here | controller 2026-12-22 |
| 5 | The hours come from the item row (`Duration`: Magic Puppet 7, Power Up 3), when the item is used, not when it is bought or delivered | patch notes 3.0.3 name the same hours; the user confirms the use from the official game | user 2026-12-22 |
| 6 | The daily free time is the setting `HelperFreeDailyMinutes`, 0 since `content/0091` (120 in `content/0090`); a premium row with `daily_row_assistant_gift_hours` above 0 counts instead | the official game has none since patch 14.0.0, and the client's rows hold 0 | K219 (6), before K211 (2) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What the official server writes to the two "day left" fields: the captures hold 0 | nothing | a capture of a running assistant (G-P4-130) |

## 6. Verification

- **Two writers:** `ro-db::item_repo` and `ro-db::repo_memory` run the same steps: purchases, saves, a stale save after a purchase, the clamp, and the checks of the table.
- **Lost commit answer:** `ro-game::item_services` (`helper.rs`): the item use, an unknown outcome, then the final save twice.
- **Captured answers:** `ro-game::helper_golden`.

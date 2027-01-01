# `content.king_title_bonus` — single bonuses of a title of the king

Mapping: [`../mapping/king_title_bonus.toml`](../mapping/king_title_bonus.toml). Title: [`king_title`](king_title.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 26 |
| Table status | observed |
| Approval | approved 2026-12-22 (K240 (1); P14 of the Phase 7 plan, changed: decision 1); migration `migrations/content/0361_king_title.sql` |
| Extractor | none |
| Rows | 25 (content/1005, WP-2.1): the roles page of the official king guide F 18550 (2023-09-26, read 2026-12-29). A database whose operator wrote rows of its own keeps them |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `ExternalTitleBonuses`, `ExtraBonusInfo` (`Tag`, `Value`, `IsPercent`) | the form of a bonus | verified |
| Enum | `EExternalBonusTypes` | the kinds | verified |
| Client data | `content.bonus_clamp_limit` | the bounds of each kind | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `title_id` | — | smallint | The title | — | — | no | guessed | server: new |
| `bonus_type` | `Tag` | integer | Kind of bonus | — | EExternalBonusTypes | no | verified | |
| `value` | `Value` | integer | Percent points when `is_percent`, else an amount; bounded at the load | — | — | no | verified | for the kinds 36, 37, 45, 46: above 0 = the privilege is on |
| `is_percent` | `IsPercent` | boolean | Whether `value` is a percentage | — | — | no | verified | |

### 2a. Guessed columns

`title_id`.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_title_bonus_pkey` | `(title_id, bonus_type)` | one value per kind, as in the client's struct |
| Foreign key | `king_title_bonus_title_id_fkey` | `(title_id)` → `content.king_title(title_id)` ON DELETE RESTRICT | |
| Check | `king_title_bonus_bonus_type_check` | `bonus_type BETWEEN 1 AND 50` | the kinds of the enum |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | No column for a rule text (the plan had `rule_key`) | the client's enum has the rules as kinds: 36 no auction tax, 37 no merchant tax, 45 lucky draw ticket, 46 no tax at all | `EExternalBonusTypes` |
| 2 | A kind without a row in `bonus_clamp_limit` is dropped | the client's store does the same (`0x145742A60`) | `docs/phase-4/re-sets-runes.md` |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~The official values~~ settled by F 18550 (content/1005); newer official values, if any, would replace them | nothing | a newer official source |

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks), `ro-content` (`king_title.rs`), `ro-game::gear` (`held_titles.rs`, with values of its own).

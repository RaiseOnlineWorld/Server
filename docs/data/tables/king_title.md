# `content.king_title` — the titles a king gives

Mapping: [`../mapping/king_title.toml`](../mapping/king_title.toml). What each gives: [`king_title_bonus`](king_title_bonus.md). Who holds it: [`king_title_holder`](king_title_holder.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 7, Task 26 |
| Table status | guessed |
| Approval | approved 2026-12-22 (K240 (1); P14 of the Phase 7 plan, changed: decision 1); migration `migrations/content/0361_king_title.sql` |
| Extractor | none |
| Rows | 16; Queen women only, Warlord Warriors, Bounty Hunter Rogues, Archmage Mages, Healer Priests (content/1005, official king guide F 18550) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Enum | `EExternalTitleTag` | 1 King to 15 Scholar | verified |
| SDK struct | `KingTitleOwnerInfo` (`docs/phase-7/re-events.md` 7-05) | 16 places a nation in the same order; the last is Foolish | verified |

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `title_id` | `EExternalTitleTag` | smallint | The title, 1 to 16; 16 (Foolish) has no tag in the client | — | — | no | verified | also the place in the holder list |
| `title_name` | — | text | English name for logs; never sent | — | — | no | guessed | server: new |
| `required_class` | — | smallint | Only this class line may hold it; NULL = any | — | ClassType (1 to 4) | yes | guessed | server: new |
| `required_gender` | — | smallint | Only this gender may hold it; NULL = any | — | ECharacterGender (1, 2) | yes | guessed | server: new |

### 2a. Guessed columns

`title_name`, `required_class`, `required_gender`.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `king_title_pkey` | `(title_id)` | |
| Check | `king_title_title_id_check` | `title_id BETWEEN 1 AND 16` | the client's list |
| Check | `king_title_title_name_check` | `btrim(title_name) <> ''` | |
| Check | `king_title_required_class_check` | `required_class BETWEEN 1 AND 4` | not checked when NULL |
| Check | `king_title_required_gender_check` | `required_gender IN (1, 2)` | not checked when NULL |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | A table for the title and one for its bonuses; the plan had one, with the conditions on its first line | a title without a bonus needs a row too, and a condition belongs to the title | server: new |
| 2 | ~~No condition is seeded~~ The conditions of the official king guide are seeded (content/1005, WP-2.1) | F 18550 (2023-09-26) names them | F 18550; K411 |
| 3 | A character that no longer meets a condition (a change of job, nation or gender) loses the title | the king could not give it either | server: new (guessed) |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Which titles need a class or a gender on the official server | nothing | the operator's local values; an official source |

## 6. Verification

`ro-import::sign_in_tables` (columns, comments, keys, checks), `ro-content` (`king_title.rs`), `ro-content::phase3_items_real` (the 16 rows).

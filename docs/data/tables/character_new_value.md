# `content.character_new_value` — start values of a new character per nation and class (start template, K98 O-2)

One row per nation and class the creation screen offers. Character creation reads the row of the request's nation and class and writes its values on the new character (and its account) inside the K68 creation transaction. Its companions are `content.character_new_item` (start items) and `content.character_new_skillbar` (start skill bar). Mapping: `docs/data/mapping/character_new_value.toml`; migration `migrations/content/0013_character_new.sql`.

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 1 Task 20 (K98 O-2, K101) |
| Table status | guessed (server-owned; every column is `server: new` or HDKO-inspired) |
| Approval | 2026-12-08, K101 (`docs/data/tables/_approvals.md`) |
| Extractor | none (not imported) |
| Rows | 8, seeded by the migration: (nation 1, 2) × (`character_class` 0–3), every value 0 / none (K98 O-2: the normal start is empty); migration `0179_character_new_gift.sql` sets `gold` 10,000 on every row whose gold is still 0 (K284, guessed). Edited by the operator afterwards |

## 1. Sources

### 1a. Base sources (Rise)

No Rise source holds start values: the client never sees how the server initialises a character, and no level-1 self record (0x31) was captured (`docs/phase-1/character-values.md` §3c). Rise defines only the **targets** the values are written to:

| Source | Location | What it gives | Status |
|---|---|---|---|
| Approved table | `game.character` (`docs/data/tables/character.md`): `gold`, `loyalty`, `loyalty_monthly`, `action_points` | target columns, their types (N-16 `bigint` for money and loyalty) | verified |
| Approved table | `game.account.bank_money` (`account.md`) | target of bank money; account-wide (0x31 category "user") | observed |
| TCP 0x31 | Node prototype `docs/tcp-field-matrix.md` lines 2016–2024: `premiumType` (u8, `PlayerControllerNative.bPremiumType`), `premiumTime` (i32), `premiumInfos[]` (`PREMIUM_MAININFO`: `Type`, `ActiveServer`, `ExpirationDate` as FDateTime ticks) | premium is account-wide, a list of (type, expiry) | verified (layout) |
| Enum | `catalog/enums/rise/trade_economy.toml`: `EPremiumType` (0 None … 6 CraftPremium) | premium kinds | verified |
| Enum | `catalog/enums/rise/character.toml`: `Nation`, `CharacterClass` (request class 0–3) | key columns | verified |
| Approved table | `content.class_start` | which (nation, `character_class`) pairs are creatable (16 races → 8 pairs) | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `create_new_char_value` (`docs/sql/catalog.md` "create_character_new_values"; applied in `core/db/odbc/OdbcRepository_Char.cpp:2114-2150`, inside the creation transaction) | a per-class start profile read at creation; `gold` | HDKO keys by class family only (`class_type` 1–4, 13); here by nation and class (user, K98 O-2). HDKO also holds `level`, `experience`, the five stats, `freepoints` and skill points: in Rise these are level-1 values of `content.class_start` (K98 O-1), not taken (decision 3). HDKO's `index_no`, `jobtype` have no Rise meaning: not taken. HDKO takes "the first matching row" and falls back to schema defaults with a warning; here exactly one row per pair is required (decision 4) | guessed |
| HDKO `CREATE_NEW_CHAR` / `user_knight_data` (`loyalty`, `clan_id` 0 at creation) | loyalty and clan as start values | written as fixed zeros in HDKO; a column here (K98 O-2) | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `nation` | — | integer | part of the primary key: nation of the new character | — | Nation | no | guessed | server: new; same type as `content.class_start.nation` |
| `character_class` | — | integer | part of the primary key: class as the client sends it in `create-character` (0 warrior, 1 rogue, 2 mage, 3 priest) | — | CharacterClass | no | guessed | server: new; same type as `content.class_start.character_class` |
| `gold` | — | bigint | carried money written on the new character (`game.character.gold`) | — | — | no | guessed | HDKO: `gold`; N-16; default 0 |
| `bank_money` | — | bigint | money added to the account's bank (`game.account.bank_money`, account-wide) on the account's first character ever (K101) | — | — | no | guessed | server: new; N-16; default 0 |
| `loyalty` | — | bigint | battle points written on the new character (`game.character.loyalty`) | — | — | no | guessed | HDKO: `user_knight_data.loyalty`; N-16; default 0 |
| `loyalty_monthly` | — | bigint | battle points of the season written on the new character (`game.character.loyalty_monthly`) | — | — | no | guessed | server: new; N-16; default 0 |
| `action_points` | — | integer | action points written on the new character (`game.character.action_points`) | — | — | no | guessed | server: new; same type as the target; default 0 |
| `premium_type` | — | smallint | premium kind granted to the account on its first character ever (K101); 0 = none | — | EPremiumType | no | guessed | server: new; width of `bPremiumType` (u8 → smallint, N-18); default 0 |
| `premium_hours` | — | integer | how long the granted premium lasts from the moment of creation; 0 with `premium_type` 0 | hours | — | no | guessed | server: new; the expiry written is creation time + hours (0x31 sends expiry as FDateTime ticks); default 0 |
| `clan_id` | — | integer | clan the new character joins; NULL = no clan (sent as −1 in 0x31) | — | — | yes | guessed | HDKO: `user_knight_data.clan_id`; clans are Phase 6 (decision 6); default NULL |

### 2a. Guessed columns

All ten: the table is server-owned and has no Rise counterpart. The **values** are not guesses: they are the operator's choice; the seeded default (all zero / none) is the user's decision (K98 O-2).

### 2b. Source columns not imported

Not an imported table. HDKO columns not taken: see 1b and decision 3.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_new_value_pkey` | `(nation, character_class)` | one start profile per pair (K98 O-2) |
| Check | `character_new_value_gold_check` | `gold >= 0` | money is never negative (R-RUST-3) |
| Check | `character_new_value_bank_money_check` | `bank_money >= 0` | same |
| Check | `character_new_value_loyalty_check` | `loyalty >= 0` | same |
| Check | `character_new_value_loyalty_monthly_check` | `loyalty_monthly >= 0` | same |
| Check | `character_new_value_action_points_check` | `action_points >= 0` | same |
| Check | `character_new_value_premium_hours_check` | `premium_hours >= 0` | a duration |

No foreign key: `(nation, character_class)` is not a key of `content.class_start` (its key is `race`), and a server-owned table does not tie the import (K52, K69). No CHECK on the enum columns `nation`, `character_class`, `premium_type` (N-19). The content loader checks instead, at server start, and refuses to start on a failure (fail loud, never a silent default):

- a row for every creatable (nation, `character_class`) pair of `content.class_start` (the primary key makes it exactly one). A row of a pair that is not creatable is never read and is accepted: the seed holds all 8 pairs while `content.class_start` may still be empty before the first import;
- `premium_type` is a value of `EPremiumType` other than `EPremiumType_MAX`; `premium_type = 0` exactly when `premium_hours = 0`;
- a non-zero premium or a non-NULL `clan_id` while its target does not exist yet (decisions 5, 6).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Table name `character_new_value` (with `character_new_item`, `character_new_skillbar`): singular, by meaning (N-2), named like the existing character tables (user, K101; the first proposal was `new_character_*`, close to HDKO's `create_new_char_value` / `create_new_char_set`). Not `class_start_*`: `class_start` is an imported table keyed by race, and a `<parent>_server_setting` companion must have the parent's key (K52), which K98 O-2 does not want (nation + class) | N-2, K52, K98 O-2, K101 | user |
| 2 | Keyed by `nation` and `character_class` (the two choices the request carries), not by the stored class id (106 … 212, which also encodes the nation) | the user's words "keyed by class and nation" (K98 O-2); the request values are what creation has first | K98 |
| 3 | Not in this table: level, experience, the five stats, unspent stat points, skill points, HP and MP (level-1 values of `content.class_start`, K98 O-1, K52 overrides there), awake level and verify rank (progression and an assigned rank mark, 0 at creation, `character-values.md` §3c), zone and position (`content.class_start` + K98 O-3 placement), appearance (from the request) | one owner per value; a template level above 1 would need the stat and vital formulas for higher levels, which Task 20 does not build | K98 O-1, O-3 |
| 4 | Every creatable pair must have a row; the migration seeds the 8 rows with zero / none | an operator who deletes a row gets a startup error, not a character with silently different values (HDKO only warns) | R-PROTO-10 spirit; K98 O-2 |
| 5 | Premium is granted to the **account** (0x31 sends it in the "user" category): one entry of `EPremiumType` with expiry = creation time + `premium_hours`. The game table for account premium does not exist yet (gap list, owner 14e, `account.md` §2b); until it does, the loader refuses a non-zero premium (`game.account_premium` exists since Phase 4 Task 14; creation does not write it yet, G-P4-53) | write targets must exist; never a silent skip | `account.md`, 0x31 layout |
| 6 | `clan_id` has no foreign key: clans are Phase 6, and a foreign key from `content` to `game` is forbidden (N-1). Until clans exist the loader refuses a non-NULL value; Phase 6 adds the existence check | N-1 | naming standard |
| 7 | Gold, loyalty, loyalty of the season and action points are **written** on every new character. Bank money (and premium, once it exists) goes to the **account**, only when the account creates its **first character ever**; deleted characters count, so creating and deleting characters cannot farm it (K101). Bank money is added with checked arithmetic (an overflow refuses the creation) | account values are shared by all characters | K101, R-RUST-3 |

## 5. Open questions

none. Resolved by the approval (K101): account values only on the first character ever (decision 7); the skill bar table stays (`character_new_skillbar.md`); premium and clan stay and are refused at boot until their systems exist (decisions 5, 6).

## 6. Verification

- **Seed:** after the migrations the table has exactly 8 rows, `gold` 10,000 (K284) and every other value 0 / none, keys = the creatable pairs of `content.class_start` (db test).
- **Loader:** one test per loader check (missing pair, premium type without hours and the reverse, premium or clan while the target does not exist) with a vacuum guard (R-TEST-3).
- **Creation:** a character created with a non-zero row has exactly those values; one created with the seeded row has all zero; bank money reaches the account on its first character only, also after that character was deleted (in-memory repository; db test of the K68 transaction).
- **Constraints:** a positive and a negative test per CHECK.

## 7. K284 values (the gift of a new character)

K284 (user, 2026-12-23): every new character gets once, at its creation, **10,000 gold** (`gold`, written on the new character, not on the account). Migration `migrations/content/0179_character_new_gift.sql` sets it on all 8 rows whose `gold` is still the seed's 0 (an operator's own value stays). Status **guessed** until a recording of a new character shows the official amount. Its items are `character_new_item.md` section 7. "Once" holds by construction: the template is read only by character creation (K68 transaction), never at a login.

# `game.character_export` — characters on their way to another account

| Field | Value |
|---|---|
| Kind | dynamic (server-written) |
| Task group | Phase 8 (K245 (1)) |
| Table status | guessed (the official game does this with a blockchain; the table is ours) |
| Approval | 2026-12-22, K245 (1); migration game/0453 |
| Extractor | none |
| Rows | one for each code; never deleted: the record of who gave what to whom |

## 1. Sources

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official notes | patch note 2.0.7; forum 20775, 20787 | at most one soulbound item goes along; punished characters are refused; the receiving account needs a character of its nation | read |
| Client | `CharacterNFTMintOpcodes`, 17 result codes | the same rules once more, and a cooldown whose length is not known | verified |

Inspiration (HDKO, K40): none.

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_export_id` | — | bigint | identifier | — | — | no | guessed | identity |
| `character_id` | — | bigint | the character | — | — | no | guessed | |
| `from_account_id` | — | bigint | the account that gives it | — | — | no | guessed | |
| `to_account_id` | — | bigint | the account that took it | — | — | yes | guessed | NULL: not taken |
| `code_hash` | — | bytea | SHA-256 of the single-use code, 32 bytes | — | — | no | guessed | the code has 100 random bits and is stored nowhere |
| `created_at`, `expires_at` | — | timestamptz | from when to when the code works | — | — | no | guessed | 24 hours (guessed) |
| `imported_at` | — | timestamptz | when the character changed the account | — | — | yes | guessed | |
| `cancelled_at` | — | timestamptz | when its owner took it back | — | — | yes | guessed | |

## 3. Keys, constraints, indexes

| Object | Definition | Reason |
|---|---|---|
| Primary key | `(character_export_id)` | |
| Unique | `(code_hash)` | |
| Unique, partial | `(character_id)` where neither taken nor taken back | one transfer at a time |
| Foreign keys | the character and both accounts, `ON DELETE RESTRICT`, each with an index | never deleted |
| Checks | 32 bytes; the end after the start; taken with an account and without one not; another account than the giver's; not both taken and taken back | |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | While a row is open the character is in no list and cannot be entered, also after the code has expired | the owner takes it back; no clock of the database decides who may play | – |
| 2 | The rules are looked at when the code is made and again when it is used | the last save may come after the first look | – |
| 3 | The scroll goes in the transaction that moves the character | a code that is never used costs nothing | – |
| 4 | Seven days between two transfers, a setting; the last `imported_at` counts | the official length is not known | K251 |

## 5. Open questions

| # | Question | Blocks | Who |
|---|---|---|---|
| 1 | **Done.** Phase 6's checks are ordinary statements since the join of `phase-6-ahead` (K348, G-P8-67): a member of a clan (`game.clan_member`) or the leader of a clan that is not disbanded (`game.clan`), and a hired merchant, goods for sale, a buy order or an entry of the My Orders box (`game.market_stall`, `game.market_listing`, `game.market_claim`), from `game/0230_clan.sql` and `game/0233_market.sql`; the test `a_clan_and_the_market_hold_a_character_back` writes real rows. Phase 7's checks are ordinary statements since the join of the 17.0.1 package (G-P8-67): `game.pending_reward` (`delivered_at IS NULL`, the waiting rewards), `game.king_candidate` with `game.king_election` (`closed_at IS NULL`), `game.king_election` (`elected_character_id`, reign not over), `game.king_title_holder` (title 1, the king) from `game/0353`, `0360`, `0380`; the test `a_waiting_reward_and_the_kings_election_hold_a_character_back` writes the real rows (P9-291, phase-8/g4-web) | nothing (done) | the controller |

## 6. Verification

`crates/ro-db/tests/repo_character/export.rs`, `crates/ro-login/tests/panel/transfer.rs`.

# `game.character_punishment` — restrictions on a character or a whole account

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14a |
| Table status | guessed (owner columns, `parameters`; the rest is verified) |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | written by the server (`ro-server` `moderation::Moderation::change`, the one way: admin commands `punish` and `pardon`, later the GM windows) |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PunishmentDetails`, element of `PlayerInfoDb.PlayerPunishmentArray` and `MMO_Native_Player.PlayerPunishmentArray` | all columns except the owner | verified |
| Enum | `EPunishmentTypes` (0–30), `EPunishmentGroups` (None 0, Account 1, Character 2) | values | verified |

No capture contains a punishment; 0x31 does not carry the list.

### 1b. Inspiration (HDKO, K40)

none. `users.punishment_date` and `punishment_period` know only one punishment without a type.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_punishment_id` | — | bigint | identifier | — | — | no | guessed | server: new; identity |
| `account_id` | — | bigint | punished account, for group Account | — | — | yes | guessed | exactly one of the two owners is set |
| `character_id` | — | bigint | punished character, for group Character | — | — | yes | guessed | same |
| `punishment_type` | `PunishmentType` | smallint | what is forbidden: login, chat, trade, … | — | EPunishmentTypes | no | verified | 1-byte enum |
| `starts_at` | `PunishmentStartAt` | timestamptz | start | — | — | no | verified | int32 Unix seconds; stored in real UTC, sent in the server's zone (`ro_game::server_zone`, UTC+3 written as UTC; the form is guessed, P9-275) |
| `ends_at` | `PunishmentEndAt` | timestamptz | end | — | — | yes | verified | int32 Unix seconds, sent like `starts_at`; NULL = no end, sent as 0, which the client shows without an end (RE P9-140) |
| `is_ip_address_affected` | `AffectIP` | boolean | also applies to the IP address | — | — | no | verified | default false |
| `is_hardware_affected` | `AffectHardware` | boolean | also applies to the computer | — | — | no | verified | default false |
| `parameters` | `PunishmentParameters` | text | unresolved | — | — | no | guessed | default `''` |

### 2a. Guessed columns

`character_punishment_id`, `account_id`, `character_id`, `parameters`.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| `PunishmentGroup` | derived: Account when `account_id` is set, Character when `character_id` is set. Storing it too would allow contradictions |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_punishment_pkey` | `(character_punishment_id)` | the same punishment can be given twice |
| Foreign key | `character_punishment_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | |
| Foreign key | `character_punishment_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Check | `character_punishment_owner_check` | `num_nonnulls(account_id, character_id) = 1` | exactly one owner |
| Check | `character_punishment_ends_at_check` | `ends_at >= starts_at` | equal is allowed: lifting a punishment that has not started yet sets `ends_at = starts_at` |
| Index | `character_punishment_account_id_idx` | `(account_id)` | read at login |
| Index | `character_punishment_character_id_idx` | `(character_id)` | read at character selection |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One table for both groups, under the planned name. The name says "character", but the table also holds account punishments (`account_id` set) | Rise keeps them in one list | SDK |
| 2 | A ban is a row with `LoginPunishment` (1): on an account it refuses `/login`, on a character `/select-character` | one mechanism instead of an account status and an authority value | SDK |
| 3 | Lifting a punishment early sets `ends_at = greatest(now(), starts_at)`; rows are not deleted | the history stays | — |
| 4 | A sentence on Exile Island is a row of kind 9 on the character; `starts_at` and `ends_at` move by the time the player was out of the game; `parameters` is `exile_island` until the player was let out, then `exile_island_over`. The client is sent an empty text. It is written through the one entry point below (G-P8-70) | no table of its own ([jail.md](../../phase-8/jail.md)) | K245 (2) |
| 5 | **One entry point** for every row: `ro_db::moderation::change_in` (`change_with` adds `parameters` for the jail; `verify_in` holds the checks). It reads the GM's authority (0) and status (`active`) from its account's row, holds both account rows `FOR SHARE` in the order of their ids, and refuses a character that moved to another account meanwhile | K240 (5), P9-292 (a) | Phase 6 Task 19, G-P8-70 |
| 6 | The typed `/Mute`, `/DisableAttack` and `/Banned <name>` write kinds 2 and 5 on the character and 1 on its account, without an end; `/UnMute`, `/UnDisableAttack`, `/UnBanned` lift every open one of that owner and kind | K293 (1); the ban on the account and not its machine: K364 (3) | G-P8-56 |
| 6b | The game asks kind 5 at the basic attack and every cast but a mount's, a pet's and a harmless item's, and kind 9 at every teleport of the player's own wish (town return, gate, warp, scroll, a member's summon or recall), not at a channel change; a GM's move passes. Asked in the memory World keeps current, never per request in the database | Phase 8 Task 19, K171; the exemptions of kind 5 and the channel change: K364 (1, 2); which item is harmless (an item use whose target is no enemy) is guessed | G-P8-56, G-P8-70 |
| 7 | Lifting a ban of an account also sets an old `authority` 255 (`AuthorityBanned`) back to 1: a ban has one store | Phase 8 plan Task 21 | — |
| 8 | `is_hardware_affected` on an account's row makes it a machine ban ([account_hardware.md](account_hardware.md) decision 4); only the admin `punish … machine` sets it | Q6, K364 (3) | G-P8-61 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Content of `PunishmentParameters` | nothing, sent as empty text | no Blueprint reads it, only native code not yet read (RE P9-140, `docs/phase-9/re-p9-140-verifyrank-punishment.md`); or a capture of a punished character |
| 2 | Which value of `PunishmentEndAt` means "no end"? | — | answered: 0. `GetPunishmentMessage` shows an end only when `PunishmentEndAt > 0`, printed through `MMOGetUTCFromUnixTimeStamp` with no conversion to the PC's zone (RE P9-140, P9-275) |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** rows with no owner and with two owners must fail.

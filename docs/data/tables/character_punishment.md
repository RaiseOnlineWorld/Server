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
| `starts_at` | `PunishmentStartAt` | timestamptz | start | — | — | no | verified | int32 Unix seconds |
| `ends_at` | `PunishmentEndAt` | timestamptz | end | — | — | yes | verified | int32 Unix seconds; NULL = no end |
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

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Content of `PunishmentParameters` | nothing, sent as empty text | capture of a punished character |
| 2 | Which value of `PunishmentEndAt` means "no end"? | sending unlimited punishments to the client | same, or the client's display code |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** rows with no owner and with two owners must fail.

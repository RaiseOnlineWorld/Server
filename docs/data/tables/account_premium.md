# `game.account_premium` — premiums an account owns

> **Approved by the user on 2026-12-20 (K189)** as proposed. Phase 4 Task 14; migration `migrations/game/0045_account_premium.sql`.

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | Phase 4 (Task 14; closes the premium part of G-P4-23) |
| Table status | verified (shape); guessed (that the active premium is a mark on its row) |
| Approval | approved 2026-12-20 (K189; `_approvals.md`) |
| Extractor | none |
| Rows | none at install; one row per premium an account owns, written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK | `PlayerControllerNative.PremiumInfoAllDB` (+0xBB0): `TArray<PREMIUM_MAININFO>`; `PREMIUM_MAININFO {Type u8, ActiveServer u8, ExpirationDate DateTime}` | the columns | verified |
| SDK | `PlayerControllerNative.bPremiumType` (+0xBA8), `iPremiumTime` (+0xBAC) | one active premium and its end, Unix seconds | verified |
| Client code | `HasActivePremium` `0x14568C440` | `ActiveServer` 0 = every server, else the server's number; the end is compared with the PC's system time, very likely local, so the wire carries the server's local time (`docs/phase-4/wire-times.md`); the stored end is UTC | verified; the local clock `guessed` |
| TCP 0x31 | the "user" category (`docs/data/tables/account.md` §2b) | premiums belong to the account | verified |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `account_id` | — | bigint | owner | — | — | no | verified | 0x31 sends the premiums per account |
| `premium_type` | `Type` | smallint | premium kind, a `content.premium_type` row | — | EPremiumType, plus 200 and 201 (old premiums) | no | verified | u8 → smallint (N-18) |
| `active_server` | `ActiveServer` | smallint | the number of the only game server the premium works on; 0 = every server | — | — | no | verified | u8 → smallint; default 0 |
| `expires_at` | `ExpirationDate` | timestamptz | when the premium ends | — | — | no | verified | whole seconds: the wire also carries the end as an int32 of Unix seconds |
| `is_active` | `bPremiumType` | boolean | the premium the player uses | — | — | no | guessed | Rise keeps the active kind beside the list; here it marks its row. Default false |

### 2a. Guessed columns

`is_active` (how the active premium is stored; that there is exactly one is verified).

### 2b. Source columns not imported

| Source value | Reason |
|---|---|
| `iPremiumTime` | the end of the active premium's row |
| `PREMIUM_INFOEX` | the extra premium of the client ("PREMIUM CAFE"); `IPAddress` and the difference between `Type` and `PremiumType` are not resolved (G-P4-54) |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `account_premium_pkey` | `(account_id, premium_type, active_server)` | one end per kind and server: more of the same premium moves the end |
| Foreign key | `account_premium_account_id_fkey` | `→ game.account(account_id)` `ON DELETE RESTRICT` | |
| Foreign key | `account_premium_premium_type_fkey` | `→ content.premium_type(premium_type)` `ON DELETE RESTRICT` | a premium without its row changes nothing |
| Check | `account_premium_premium_type_check` | `premium_type BETWEEN 1 AND 255` | 0 is "no premium"; a byte on the wire |
| Check | `account_premium_active_server_check` | `active_server BETWEEN 0 AND 255` | a byte on the wire |
| Check | `account_premium_expires_at_check` | from 1970-01-01 to 2038-01-19 03:14:07 UTC | the int32 of `iPremiumTime` |
| Unique index | `account_premium_account_id_active_idx` | `(account_id) WHERE is_active` | at most one active premium |
| Index | `account_premium_premium_type_idx` | `(premium_type)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Read with the character's entry, written with its save and only once it changed in the game (K171) | no database access per event | K171 |
| 2 | A save writes the premiums the player holds and deletes the removed ones; a row it does not know (bought while the player was in the game) stays, but loses its mark. A removed premium is on the delete list of every save until one that carried it has committed, then no longer: a row of the same key inserted before that commit is deleted, one inserted after it stays | a dropped or replaced save loses no removal, and a later purchase is not deleted | Phase 4 Task 14 |
| 3 | Ended rows stay in the table; the entry leaves them out | they cost nothing and show what an account had | same |
| 4 | "Complete" is three rows (Farm, XP, Battle), not a kind | `EPremiumType` has no such value; guessed (`docs/phase-4/premium-research.md` §3) | registered |
| 5 | **An entry is every zone TCP login: the login, a zone change and a channel change.** Within a stay a premium that ended keeps the free skill and stat reset; the next entry of any of the three kinds takes it out of the list and ends that | the client rebuilds its premium list from 0x31 at each entry and shows the reset's cost by that list, so the cost shown and the cost taken always agree, which is the reason of K189 (4) | K189 (4); review ruling I-1 |
| 6 | At an entry the first unexpired premium that works here (by kind, then server) becomes active when no unexpired one is; a premium bought while its owner was away therefore activates itself exactly then | one rule, whatever the earlier stay left in the marks | guessed, registered |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | A purchase that moves the end of a premium while its owner is in the game is overwritten by the owner's next save once the premiums changed in the game. A row it inserts is deleted when the same premium was removed in the game and that removal has not committed yet (decision 2). The shop (G-P4-52) must go through the instance, as the GM commands do | the web shop | Task of the web shop |
| 2 | The start template's premium (`content.character_new_value.premium_type`, K101) is still refused at boot: creation does not write this table yet (G-P4-53) | a premium for new accounts | user: wanted or not |

## 6. Verification

- **Round trip:** `ro-db::account_premium` writes, moves, removes and reads rows through the character save, on Postgres and on the memory repository with the same steps.
- **Refusals:** an unknown kind, a server above 255 and an end the wire cannot carry refuse the whole save.

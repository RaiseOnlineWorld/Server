# `game.character_saved_skill` — buffs of a character that outlast the session

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14a |
| Table status | guessed (meaning of the stored instant) |
| Approval | 2026-12-07, K68 (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | written by the server; HDKO's equivalent holds at most 10 per character |

Added after the first review by decision K53.

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK | `PlayerControllerNative.m_savedMagicMapDb`: `TMap<int32, DateTime>` (offset 0x0C80); the same type as `DbLoadSavedMagic` (offset 0x0558) of another class that loads player data | one instant per skill number; the key is unique (map) | verified |
| SDK | `DateTime { int64 Ticks }`: 100 ns ticks since 0001-01-01 | unit of the value | verified |
| RPC | `Server_RecastSavedMagic(strPlayerName, BuffType)` | the client can ask for a saved buff to be cast again | verified (stub in Node) |
| Skill table | `content.magic` (14c; Rise table name kept, K53) | skill numbers, the obfuscated Rise ids | verified |

No capture contains a saved buff; 0x31 does not carry the map.

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `user_saved_magics` (152 rows): `character_id` text, `nskill1` … `nskill10` integer, `nduring1` … `nduring10` smallint | saved buffs are a list per character, each with a time; the list is short (92 rows use slot 1, 14 slot 6, none slot 10) | HDKO keeps fixed slots and a remaining duration in seconds (42 .. 2024 seen), which stops while the player is offline. Rise keeps a map of instants. The Rise shape is followed; the slot limit of 10 is not taken | no column taken |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | owner | — | — | no | verified | the map belongs to the character's controller |
| `magic_id` | map key | integer | skill number | — | — | no | verified | int32 key; named after the referenced table (N-9) |
| `expires_at` | map value | timestamptz | instant at which the buff ends, counted from the logout | — | — | no | guessed | `DateTime`. K158 (Phase 3 Task 28): the final save writes the logout instant plus the buff's remaining time, and the same save writes `game.character.logged_out_at`, so the entry reads the remaining time as their difference: the time does not run while the player is offline. The client stores whatever end the server sends (`docs/phase-3/task-28-buffs.md`) |

### 2a. Guessed columns

`expires_at` (meaning of the instant).

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_saved_skill_pkey` | `(character_id, magic_id)` | map key, one instant per skill |
| Foreign key | `character_saved_skill_character_id_fkey` | `→ game.character(character_id)` `ON DELETE RESTRICT` | |
| Foreign key | `character_saved_skill_magic_id_fkey` | `→ content.magic(magic_id)` `ON DELETE RESTRICT` | a buff needs its skill row; table of 14c (content 0003), created by game 0002 |
| Index | `character_saved_skill_magic_id_idx` | `(magic_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Name `character_saved_skill` as decided, column `magic_id` | K53 names the table; the column follows the referenced table | K53, N-9 |
| 2 | One row per map entry, not fixed slots | the Rise struct is a map | SDK |
| 3 | The final save replaces the rows of the character (K158, Phase 3 Task 28); at the entry a row with nothing left at the logout instant (`expires_at` not after `logged_out_at`) is dropped and never sent. A row whose `expires_at` lies in the past of the entry's own clock is still valid: the time left is counted from the logout | an ended buff has no effect; the offline clock pauses (K158) | K158 |
| 4 | Which skills are saved (the buff types of `magic_type_4`) is behaviour of Phase 3, not a column here | KO's handling of saved magic is the behavioural reference (K53); K158 (Phase 3 Task 28): only the item buffs and the transformations | K53, K158 |
| 5 | The remaining time is kept as an end counted from the logout instant, not as a new column (Phase 3 Task 28) | K158 pauses the offline clock; the approved columns hold it with `game.character.logged_out_at` | K158 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is the stored instant the end or the cast time, and does the time run while offline? | buff restore at login (Phase 3) | decided for this server by K158 (the offline clock pauses); the official behaviour stays unobserved (log out with a buff and compare its remaining time after a pause) |
| 2 | How does the client learn the saved buffs (which message)? | Phase 3 | the client's `SetSavedMagic` (entries `{magicId, endTime}`, `task-28-buffs.md`); whether and when the official server sends it is not captured (G-P3-110) |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Round trip:** a map with two entries, saved and loaded, gives the same two entries.

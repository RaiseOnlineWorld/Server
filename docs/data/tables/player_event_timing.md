# `game.player_event_timing` — timer of the dynamic quest wheel (and one more timed feature)

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14d |
| Table status | guessed (only the columns in 2a; all others verified) |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PLAYER_EVENT_TIMING` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | 6 int32 fields; `PlayerControllerNative.EventTimingInfoAllDB` is a `TArray` of it, loaded from the database | verified |
| RPC | `Server_CanSpinRandomDynamicQuest(QuestSystemType)` → `Client_CanSpinRandomDynamicQuestStatus(QuestSystemType, bIsSuccess)` | the check that uses the timer | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `player_event_timing_id` | `ID` | integer | identity of the record, assigned by the database (identity column) when the server inserts a record | — | — | no | verified | int32 in the struct; who assigns it in Rise is not visible |
| `data_type` | `data_type` | integer | kind of the record | — | — | no | guessed | int32 in the struct; values and meaning unknown (no server row seen); enum unresolved |
| `character_id` | `character_id` | bigint | owner character; NULL when the record belongs to the account only | — | — | yes | guessed | field verified (int32); whether every record has a character, an account or both is not known (data_type may decide); bigint by the shared identifier rule |
| `account_id` | `account_id` | bigint | owner account; NULL when the record belongs to the character only | — | — | yes | guessed | as character_id; bigint by the shared identifier rule |
| `dynamic_wheel_time` | `dynamicwheeltime` | integer | time value of the dynamic quest wheel (last spin or next allowed spin) | unresolved | — | no | guessed | int32 in the struct; meaning inferred from the name; unit unknown |
| `random_anti_defence_time` | `randomantideftime` | integer | time value of the random anti-defence feature (Rise spells AntiDefence out in BonusAntiDefenceColor; UseAutomaticAntiDefSkill is a player option) | unresolved | — | no | guessed | int32 in the struct; meaning inferred from the name only |

### 2a. Guessed columns

- `data_type`: int32 in the struct; values and meaning unknown (no server row seen).
- `character_id`: field verified (int32); whether every record has a character, an account or both is not known (data_type may decide).
- `account_id`: as character_id.
- `dynamic_wheel_time`: int32 in the struct; meaning inferred from the name; unit unknown.
- `random_anti_defence_time`: int32 in the struct; meaning inferred from the name only.

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `player_event_timing_pkey` | `(player_event_timing_id)` | the struct field ID |
| Foreign key | `player_event_timing_character_id_fkey` | `character_id → game.character(character_id)` `ON DELETE RESTRICT` | nullable; group 14a; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | `player_event_timing_account_id_fkey` | `account_id → game.account(account_id)` `ON DELETE RESTRICT` | nullable; group 14a; created by the cross-group migration game 0010 (ruling P64) |
| Check | `player_event_timing_owner_check` | `character_id IS NOT NULL OR account_id IS NOT NULL` | every record has an owner |
| Unique (partial) | `player_event_timing_character_id_data_type_key` | `(character_id, data_type) WHERE character_id IS NOT NULL` | our own rule: one record per character and kind, the earliest next spin of the wheel (K230 (3), game 0220). Records of an account have none |
| Index | `player_event_timing_character_id_idx` | `(character_id)` | load per character |
| Index | `player_event_timing_account_id_idx` | `(account_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Mirrors the Rise struct field by field | K26; it is the only wheel state in Rise. No "spins left" counter exists in any struct | SDK |
| 2 | `random_anti_defence_time` is kept although it is not a quest field; "defence" spelled out | one struct, one table. N-10: Rise spells the word out (`BonusAntiDefenceColor`); K53 | SDK |
| 3 | ID assigned by the database; both owner columns nullable with a check | neither who assigns the ID nor which owner a record has is visible in Rise; this keeps both possibilities without inventing a rule | SDK |

### How the server uses it (Phase 5 Task 14, `guessed`)

One row per character with `data_type` 1: `dynamic_wheel_time` is the **earliest next spin** of the quest wheel, in Unix seconds (an int32, so until 2038). `random_anti_defence_time` stays 0, `account_id` NULL.

| Writer | Value | With |
|---|---|---|
| spin | end of the quest + 48 hours, as if it failed | the quest row, one transaction |
| turn-in of a wheel quest | now + 24 hours | the turn-in's transaction |
| abandon or expiry of a wheel quest | the earlier of now and the end of the quest, + 48 hours | the abandon's job |

A spin is refused when the stored value is another than memory's, so two spins cannot follow each other by a lost answer.

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit and meaning of `dynamic_wheel_time` (time of the last spin, or of the next allowed one?) and of `data_type` | wheel (Phase 5) | observation: spin the wheel on the official server |
| 2 | Meaning of `random_anti_defence_time` | nothing in this group | group 14h / observation |
| 3 | Is a record per character or per account (both ids are in the struct)? | key choice | observation |

## 6. Verification

- **Round trip:** write one record and read it back for the character.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.

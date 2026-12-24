# `game.character_skill_quest` — skills a character has unlocked with a skill quest

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61); recorded in `docs/data/tables/_approvals.md` |
| Extractor | — |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `MMO_Native_Player.SkillQuest, PlayerControllerNative.SkillQuestDb` in `RiseOnline-Win64-Shipping_SDK-Ingame.h` | `TArray<int32>` loaded from the database | verified |
| RPC matrix | `docs/rpc-value-matrix.md`: `ClinetRecvSkillOpen(NewSkillQuest)` | sent in the reply to `GetServerQuest`; empty in the capture | verified |
| RPC | `OpenClinetPlayerSkillQuest(SkillId)` | reply to `NativeServerPlayerSkillQuest(OpenGuest, ItemGroup)` | verified |
| Client code | Ghidra project of the shipping client, function addresses in section 2 | meaning of the fields | verified |

### 1b. Inspiration (HDKO, K40)

none: the table is fully defined by Rise.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | owner | — | — | no | verified | server: new |
| `magic_id` | `SkillQuest` | integer | unlocked skill (one array element) | — | — | no | verified | OpenClinetPlayerSkillQuest(SkillId); client code 0x1455E17E0 (SkillQuest.IsOpenSkill) looks up SkillId |

### 2a. Guessed columns

none

### 2b. Source columns not imported

none

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_skill_quest_pkey` | `(character_id, magic_id)` | a skill is unlocked once |
| Foreign key | `character_skill_quest_character_id_fkey` | `character_id → game.character(character_id)` `ON DELETE RESTRICT` | owner, group 14a; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | `character_skill_quest_magic_id_fkey` | `magic_id → content.skill_quest(magic_id)` `ON DELETE RESTRICT` | only skill quests unlock skills |
| Index | `character_skill_quest_magic_id_idx` | `(magic_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One row per unlocked skill | the source is a plain list of numbers; order has no meaning | SDK |
| 2 | No date and no price paid | not in the source | SDK |
| 3 | Read with the character's entry (`CharacterRepo::load_entry`) and kept in memory (`Player::unlocked_skills`); a cast never reads the table | a quest skill (`TargetAction` 1) the character unlocked works from its entry; no database access per event (K171) | K295 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What happens to unlocked skills on a nation or class change? The client has `GetOppositeQuestedSkillBySkillNum`, so a nation change seems to translate them | nation change (later phase) | observation |

## 6. Verification

- **Round trip:** unlock one skill; the list for `ClinetRecvSkillOpen` contains it.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.

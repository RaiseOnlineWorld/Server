# `game.character_skill_quest` — skills a character has unlocked with a skill quest

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14d |
| Table status | verified |
| Approval | approved 2026-12-07 (K61), `unlocked_at` and `unlock_source` 2026-12-22 (K230 (3)); recorded in `docs/data/tables/_approvals.md` |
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
| `unlocked_at` | — | timestamptz | when the skill was unlocked | — | — | no | verified | server: new (game 0221) |
| `unlock_source` | — | smallint | 1 = paid with item group 1 of the skill quest, 2 = paid with item group 2, 3 = given free at a change of class (K232 (2)) | — | — | no | verified | server: new (game 0221) |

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
| Check | `character_skill_quest_unlock_source_check` | `unlock_source BETWEEN 1 AND 3` | only the three ways |
| Index | `character_skill_quest_magic_id_idx` | `(magic_id)` | N-28 |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One row per unlocked skill | the source is a plain list of numbers; order has no meaning | SDK |
| 2 | The date and the way of the unlock are stored, the price is not | to tell a paid skill from a free one (K228 (2), K230 (3)); the price follows from the skill quest | server |
| 3 | The rows of every class and nation stay side by side; no column says which are open | a skill quest names one class and one nation, so "open now" follows from the present class and nation (K232). A set that is closed by a change is back with the change back | K232 |
| 4 | Written only by item transactions, never by a save | the unlock stands and falls with its price; a late save cannot change it | K228 (2) |
| 5 | A change of class adds free rows until the new class has as many as the old one had; what it has already counts | going back and forth gives nothing more: in one nation no class has more skills open than were paid for in all of them together | K232 (2) |
| 6 | The Skill Recovery Scroll moves **every** row of the old nation, the free ones and those of other classes too; a counterpart that is unlocked already stays, as paid when one of the two was | a row left behind would stand for a price that has moved already. The counterpart is the skill quest of the other nation with the same asset name, job and level: 70 pairs, whose names, prices and point pages agree too. A scroll that would open nothing is kept (ours, `guessed`) | K232 (1) |
| 7 | Read with the character's entry (`CharacterRepo::load_entry`) and kept in memory (`Player::skill_unlocks`, the open part in `Player::unlocked_skills`); a cast never reads the table | a quest skill (`TargetAction` 1) the character unlocked works from its entry; no database access per event (K171) | K295 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| — | none: K232 decided the change of nation and of class | — | — |

## 6. Verification

- **Round trip:** unlock one skill; the list for `ClinetRecvSkillOpen` contains it.
- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.

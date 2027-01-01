# `game.character_skillbar_profile` — the saved skill bar profiles 1# to 4#

| Field | Value |
|---|---|
| Kind | dynamic (server-written when the window asks, K171) |
| Task group | Phase 11 forum WP-3.3 (K411 (15), RE-3.1) |
| Table status | verified columns (the client's keys); one row per shortcut is our layout |
| Approval | approved by the user on 2026-12-30 (K414 (5)); migration game/1010 |
| Extractor | none |
| Rows | none at install; at most 4 profiles x 80 shortcuts per character |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client Blueprints | `SaveSkillProfil_C`, `SaveSkillLoadInfo_C`, `SaveSkillSaveSystem_C` (build 2026-12-23; `docs/phase-11/re-p11-re31-skillbar-emit-chains.md`, `re-p11-re31-part2-payloads.md` on phase-4-item) | the clan socket's `character-shortcuts`: save `{action: skillbar, type: save, index: 1..4, self: saveskillbar, data: [{Colum, slot, SkillID}]}`, load answered with every profile, delete `{slot}`; the server keeps the profiles | verified |
| Official guide | F 20690 / F 20691 (2024-09-18) | four entries 1# to 4#; Save, Load (once in 10 minutes), Delete Entry | official |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | the socket's character | bigint | the owner | — | — | no | verified | FK `game.character`; the clan socket's verified character, never a key of the client |
| `profile` | `index` (save), `slot` (delete), `slot` of a load entry | smallint | the profile 1# to 4# | — | — | no | verified | check 1..4 |
| `bar` | `Colum` | smallint | the skill bar | — | — | no | verified | check 0..7, as `game.character_skillbar` |
| `slot` | `slot` of a shortcut | smallint | the place in the bar | — | — | no | verified | check 0..9 |
| `magic_id` | `SkillID` | integer | the skill | — | — | no | verified | FK `content.magic`, covered by the index `character_skillbar_profile_magic_id_idx` (N-28); 0 (an empty place) is not stored |
| `saved_at` | — | timestamptz | when the profile was saved | — | — | no | guessed | ours, server clock |

Primary key (`character_id`, `profile`, `bar`, `slot`). A save replaces the whole profile; a profile without a row is not
saved (an empty save leaves none: guessed). The once-in-10-minutes load limit is no column: its last load lives in the
server's memory per character (K171).

The profiles follow the live bar (`game.character_skillbar`, K424 (6)) in an identity change's transaction
(`ro-db` `repo/identity.rs`): a class change empties every profile of the character; a nation change turns the old
class's skills into their counterparts where the counterpart class has the same tree, and empties every profile
where it has none.

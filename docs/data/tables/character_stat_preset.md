# `game.character_stat_preset` — the saved stat presets 1# to 4#

| Field | Value |
|---|---|
| Kind | dynamic (server-written when the window asks, K171) |
| Task group | Phase 11 BATCH17-B (P11-019) |
| Table status | verified keys (the client's); one row per preset is our layout |
| Approval | approved by the user on 2026-12-30 (K415 (3)); migration game/1011 |
| Extractor | none |
| Rows | none at install; at most 4 per character |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client Blueprints | `SaveLoadProfil_C`, `SaveLoadInfo_C`, `SaveLoadText_C` (build 2026-12-23; RE A3 `docs/phase-11/re-p11-a3-stats-preset-form.md`, 629f3ae50, and `docs/phase-11/re-p11-batch17b-shortcuts-reply-shape.md`, af8fe7df3, on phase-4-item) | the clan socket's `character-shortcuts` with `action` `stats`: save `{type: save, index: 1..4, self: save, data: [{str, sta, dex, cha, int}]}` (texts), load `{type: loads, self}`, delete `{type: delete, self, slot}`; the load answer lists `results[]` of `{slot, data: {str, sta, dex, cha, int}}`; the server keeps the presets | verified |
| Official guides | F 19181, F 31153 | the stat presets of the character window | official |

### 1b. Inspiration (HDKO, K40)

none

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | the socket's character | bigint | the owner | — | — | no | verified | FK `game.character`; the clan socket's verified character, never a key of the client |
| `profile` | `index` (save), `slot` (delete), `slot` of a load entry | smallint | the preset 1# to 4# | — | — | no | verified | check 1..4 |
| `strength` | `str` | smallint | the preset's strength | points | — | no | verified | check >= 0 |
| `stamina` | `sta` | smallint | the preset's stamina | points | — | no | verified | check >= 0 |
| `dexterity` | `dex` | smallint | the preset's dexterity | points | — | no | verified | check >= 0 |
| `charisma` | `cha` | smallint | the preset's charisma | points | — | no | verified | check >= 0 |
| `intelligence` | `int` | smallint | the preset's intelligence | points | — | no | verified | check >= 0 |
| `saved_at` | — | timestamptz | when the preset was saved | — | — | no | guessed | ours, server clock |

Primary key (`character_id`, `profile`). A save replaces the preset. The values are kept as the client sent them: the
server does not judge a preset when it is stored, only the ordinary stat commit does when the player applies one
(`getStatRedistributionCost`, the sweep of 2026-12-30). No load limit is known for the presets (the 10 minutes of
F 20690 are the skill bar's), so none is kept.

## 3. Decisions

| # | Decision | Reason |
|---|---|---|
| 1 | One row per preset with five columns | the client's allocation is five numbers |
| 2 | `smallint`, at least 0 | the client sends whole texts; a stat never exceeds 32767 |
| 3 | `ON DELETE RESTRICT` to `game.character` | as `game.character_skillbar_profile`; characters are not deleted |

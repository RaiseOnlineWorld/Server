# `game.character_profession` — a character's experience in each profession

Mapping: [`../mapping/character_profession.toml`](../mapping/character_profession.toml). Group sources and extractors: [`../profession-sources.md`](../profession-sources.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14i (professions, K60, K70) |
| Rise name | PlayerCraftInfo (PlayerControllerNative.PlayerCraftArrayDb) |
| Table status | verified |
| Approval | approved 2026-12-07 (K70; `_approvals.md`); `cooldown_ends_at` approved 2026-12-22 (K207 (5)) |
| Extractor | none |
| Rows | dynamic |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PlayerCraftInfo` {cType, cXP int64, TimeDuration int64}; `PlayerControllerNative.PlayerCraftArrayDb` | persisted fields | verified |
| RPC | `Client_CraftSytemXp`, `Client_CraftTimeDurationChange` | the server sends experience and a duration per profession | verified |

Authority: the client asset or level is the base (authoritative-source-map: client data first); riserehberi (fan guide, P55) is used only as a cross-check and is never a value source.

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Data |
|---|---|---|---|---|---|---|---|---|
| `character_id` | `—` | bigint | owner character (FK game.character, 14a) | — | — | no | verified | — |
| `crafting_type` | `cType` | smallint | profession | — | CraftSytemType | no | verified | — |
| `experience` | `cXP` | bigint | profession experience; the level follows from profession_level | — | — | no | verified | — |
| `cooldown_ends_at` | `TimeDuration` | timestamptz | the instant the profession's crafting cooldown ends: a craft of a recipe with `TimeMinutes` > 0 sets it, and the next craft of the profession is refused (code 14) until then (`docs/phase-4/re-professions-server.md`); added by migration `game/0070` (K207 (5)) | instant | — | yes (no cooldown) | verified | — |

### 2a. Guessed columns

None.

### 2b. Source columns not imported

| Source column | Reason |
|---|---|
| — | none since Phase 4 Task 32: `TimeDuration` is `cooldown_ends_at` |

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_profession_pkey` | (character_id, crafting_type) | one experience value per profession (PlayerCraftArrayDb holds one entry per cType) |
| Foreign key | `character_profession_character_id_fkey` | character_id → game.character(character_id) (14a) `ON DELETE RESTRICT` | no rows yet |
| Index | `character_profession_character_id_idx` | (character_id) | foreign key column |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Level not stored | derived from profession_level (one source of truth) | design |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Meaning of `TimeDuration` (int64) | column not added (R-PROTO-1); needs storage once known | capture of Client_CraftTimeDurationChange on the official server; Node peer |

## 6. Verification

- **Mapping vs migration:** the mapping columns, `ty` and `nullable` equal `information_schema.columns`.
- Operator / server rows are never touched by the import (K52).

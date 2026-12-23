# `content.event_stage` — ordered stages inside a running event (waves, phases, boss phase) and how the event moves on

Mapping: [`../mapping/event_stage.toml`](../mapping/event_stage.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (Rise implements stages in blueprints; the table is a server-side generalisation) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | 0; example: Kaleb dungeon, 3 stages (case 5) |
| Depends on | event_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Blueprint bytecode | EventRoom_Dungeon: TotalMonsters summed over dungeonSpawner counts; when the room score reaches it, bossReference.ForceSpawn(); EgyptionEventSpawner: SetDefenceTimer(DoorOpenAfter) | advance by kills and by time | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| forgotten_temple_stages (stage, duration), dungeon_defence_stages (difficulty, stage), zindan_war_stages, draki_tower_stages | stage number with duration | one table family per event | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | — | integer | Event | — | — | no | guessed | server: new |
| `stage_number` | — | smallint | Stage number, 1-based, in order | — | — | no | guessed | server: new |
| `name` | — | text | Label for logs and the admin API | — | — | no | guessed | server: new |
| `advance_rule` | — | text | 'time' (after duration_seconds), 'kill_all' (all monsters of the stage's added groups dead), 'score' (room score reaches advance_value), 'script' (the module decides), 'manual' (admin) | — | — | no | guessed | server: new |
| `advance_value` | — | integer | Score for 'score' | — | — | yes | guessed | server: new |
| `duration_seconds` | — | integer | Seconds for 'time'; upper limit for the other rules | sec | — | yes | guessed | server: new |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_id` | server: new |
| `stage_number` | server: new |
| `name` | server: new |
| `advance_rule` | server: new |
| `advance_value` | server: new |
| `duration_seconds` | server: new |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_stage_pkey | (event_id, stage_number) |  |
| Foreign key | event_stage_event_id_fkey | → content.event_definition ON DELETE RESTRICT |  |
| Check | event_stage_rule_check | advance_rule IN ('time','kill_all','score','script','manual') AND (advance_rule <> 'time' OR duration_seconds > 0) AND (advance_rule <> 'score' OR advance_value > 0) | the value of the rule must be present ('time' without duration_seconds and 'score' without advance_value are refused, not passed as SQL would for NULL) |
| Check | event_stage_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Stages are generic rows, behaviour stays in the module | the dungeon, the arena and the HDKO temples differ only in rule and value | cases 5, 8 |

## 5. Open questions

None.

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- A 'time' stage without duration is refused.

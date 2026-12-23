# `game.character_event_room` — the event-room record of a character while it is inside an event room or dungeon: where it came from, room, event, team, PvP gold

Mapping: [`../mapping/character_event_room.toml`](../mapping/character_event_room.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (fields are the six PlayerInfoDb members that 14a keeps out of game.character (user decision: a separate record designed by 14h)) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | written by the server: created when the character enters a room, deleted when the room ends or the character leaves it |
| Depends on | game.character (14a), game.event_run, content.event_definition, 14f content.zone_definition |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | PlayerInfoDb: int32 OldZone, int32 RoomID, int32 EventId, RoomType PRoomType, uint8 TeamNumber, FString PvPGold (+0xF4..+0x108) in RiseOnline-Win64-Shipping_SDK-Ingame.h; the same five plus room type form the zone hand-over TCPServerLoginTeleportSession (14a character.md) | fields | verified |
| RPC | clinetPortalTeleportEventJoining(UserId, RoomID, ZoneID, TeamNumber, PvPGold) | values set when entering a room | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

None.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | — | bigint | Character (foreign key, 14a); one room at a time | — | — | no | verified | owner of PlayerInfoDb |
| `event_run_id` | — | bigint | Run of the room (foreign key) | — | — | no | guessed | server: new; links the record to the room so a closed run can release it |
| `old_zone_id` | `OldZone` | integer | Zone the character came from and returns to | — | — | no | verified | int32 |
| `room_id` | `RoomID` | integer | Room number | — | — | no | verified | int32 |
| `event_id` | `EventId` | integer | Event of the room | — | — | no | verified | int32 |
| `room_type` | `PRoomType` | smallint | Type of the room | — | RoomType | no | verified | enum RoomType (uint8) |
| `team_number` | `TeamNumber` | smallint | Team inside the room (0 outside team events, per the 0x03 teamId field) | — | — | no | verified | uint8 → smallint (N-18) |
| `pvp_gold` | `PvPGold` | bigint | PvP gold carried in the room (number in an FString) | — | — | no | verified | N-16: FString number → bigint; meaning of the amount in the room not traced money: checked arithmetic |
| `entered_at` | — | timestamptz | Entry time | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `event_run_id` | server: new; links the record to the room so a closed run can release it |
| `entered_at` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | character_event_room_pkey | (character_id) | one room per character |
| Foreign key | character_event_room_character_id_fkey | → game.character ON DELETE RESTRICT | 14a |
| Foreign key | character_event_room_event_run_id_event_id_fkey | (event_run_id, event_id) → game.event_run(event_run_id, event_id) ON DELETE RESTRICT | the event of the record is the event of its run |
| Foreign key | character_event_room_old_zone_id_fkey | old_zone_id → content.zone_definition ON DELETE RESTRICT | 14f; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | character_event_room_event_id_fkey | event_id → content.event_definition ON DELETE RESTRICT |  |
| Check | character_event_room_pvp_gold_check | pvp_gold >= 0 |  |
| Index | character_event_room_event_run_id_idx | (event_run_id) | release all records of a run |
| Index | character_event_room_old_zone_id_idx | (old_zone_id) | N-28; game 0010 (P64) |
| Index | character_event_room_event_id_event_run_id_fk_idx | (event_id, event_run_id) | covering index of the foreign keys on (event_id) and (event_run_id, event_id) (K109; game 0011) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Character login when its room is gone | if the record points to a run with ended_at set (also after the boot rule of event_run), the record is deleted and the character is placed in old_zone_id at the position kept in game.character (14a decision 4: character.zone_id and position never point into a room) | design, 14a |
| 2 | Deleted, not kept as history | the record is state, not a log; history is in event_run and the logs | user decision via the coordinator |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What PvPGold holds inside a room (stake, reward?) | Phase 7 | observe a PvP event entry |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- A second record for one character is refused; deleting a run with records is refused.

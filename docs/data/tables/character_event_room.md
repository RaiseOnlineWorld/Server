# `game.character_event_room` — the event-room record of a character while it is inside an event room or dungeon: where it came from, room, event, team, PvP gold

Mapping: [`../mapping/character_event_room.toml`](../mapping/character_event_room.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14h |
| Table status | guessed (fields are the six PlayerInfoDb members that 14a keeps out of game.character (user decision: a separate record designed by 14h)) |
| Approval | approved 2026-12-07 (K64), `event_room_run_id` and `arrived_at` 2026-12-22 (K226 (4), migration game 0300); recorded in `_approvals.md`. `entry_charge` and the three `charge_` columns approved 2026-12-22 (K244 (4), migration game 0320) |
| Extractor | none |
| Rows | written by the server: created when the character enters a room, deleted when the room ends or the character leaves it |
| Depends on | game.character (14a), game.event_room_run, content.event_definition, 14f content.zone_definition |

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
| `old_zone_id` | `OldZone` | integer | Zone the character came from and returns to | — | — | no | verified | int32 |
| `room_id` | `RoomID` | integer | Room number | — | — | no | verified | int32 |
| `event_id` | `EventId` | integer | Event of the room | — | — | no | verified | int32 |
| `room_type` | `PRoomType` | smallint | Type of the room | — | RoomType | no | verified | enum RoomType (uint8) |
| `team_number` | `TeamNumber` | smallint | Team inside the room (0 outside team events, per the 0x03 teamId field) | — | — | no | verified | uint8 → smallint (N-18) |
| `pvp_gold` | `PvPGold` | bigint | PvP gold carried in the room (number in an FString) | — | — | no | verified | N-16: FString number → bigint; meaning of the amount in the room not traced money: checked arithmetic |
| `entered_at` | — | timestamptz | Entry time | — | — | no | guessed | server: new |
| `event_room_run_id` | — | bigint | The room (foreign key) | — | — | no | guessed | server: new; links the record to its room so that a closed room can release it |
| `arrived_at` | — | timestamptz | When the character first joined the instance of the room; NULL = still on the way. Written once | — | — | yes | guessed | server: new |
| `entry_charge` | — | text | What the entry cost: 'free', 'count' (one entry of the day) or 'item' (a key) | — | — | no | guessed | server: new |
| `charge_day` | — | integer | Number of the dungeon day whose entry was counted; only with 'count' | days | — | yes | guessed | server: new |
| `charge_item_id` | — | integer | The key that was taken (foreign key); only with 'item' | — | — | yes | guessed | server: new |
| `charge_item_count` | — | integer | How many of it; only with 'item' | pieces | — | yes | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `entered_at` | server: new |
| `event_room_run_id` | server: new; links the record to its room so that a closed room can release it |
| `arrived_at` | server: new |
| `entry_charge` | server: new |
| `charge_day` | server: new |
| `charge_item_id` | server: new |
| `charge_item_count` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

None.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | character_event_room_pkey | (character_id) | one room per character |
| Foreign key | character_event_room_character_id_fkey | → game.character ON DELETE RESTRICT | 14a |
| Foreign key | character_event_room_event_room_run_id_event_id_fkey | (event_room_run_id, event_id) → game.event_room_run(event_room_run_id, event_id) ON DELETE RESTRICT | the event of the record is the event of its room |
| Foreign key | character_event_room_old_zone_id_fkey | old_zone_id → content.zone_definition ON DELETE RESTRICT | 14f; created by the cross-group migration game 0010 (ruling P64) |
| Foreign key | character_event_room_event_id_fkey | event_id → content.event_definition ON DELETE RESTRICT |  |
| Check | character_event_room_pvp_gold_check | pvp_gold >= 0 |  |
| Check | character_event_room_arrived_at_check | arrived_at IS NULL OR arrived_at >= entered_at |  |
| Check | character_event_room_entry_charge_check | entry_charge IN ('free', 'count', 'item') |  |
| Check | character_event_room_charge_shape_check | charge_day exactly with 'count'; charge_item_id and charge_item_count exactly with 'item' | what comes back is never a guess |
| Check | character_event_room_charge_item_count_check | charge_item_count IS NULL OR charge_item_count > 0 |  |
| Foreign key | character_event_room_charge_item_id_fkey | charge_item_id → content.item ON DELETE RESTRICT |  |
| Index | character_event_room_charge_item_id_idx | (charge_item_id) | covers the foreign key (K109) |
| Index | character_event_room_event_room_run_id_idx | (event_room_run_id) | release all records of a room |
| Index | character_event_room_old_zone_id_idx | (old_zone_id) | N-28; game 0010 (P64) |
| Index | character_event_room_event_id_event_room_run_id_fk_idx | (event_id, event_room_run_id) | covering index of the foreign keys on (event_id) and (event_room_run_id, event_id) (K109) |

Every column is NOT NULL unless the table in section 2 says otherwise.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | Character login when its room is gone | if the record points to a room with ended_at set (also after the boot closed it), the record is deleted and the character is placed in old_zone_id at the position kept in game.character (14a decision 4: character.zone_id and position never point into a room) | design, 14a |
| 2 | Deleted, not kept as history | the record is state, not a log; history is in event_room_run and the logs | user decision via the coordinator |
| 3 | What an entry costs comes back only before the arrival | entry count and key are returned when the teleport was never completed (`arrived_at` NULL); after that they are spent, also when the server stops | K226 (4); official: an entry is spent when the dungeon map is reached (PN 2.0.8) |
| 4 | What was paid stands in the record (migration game 0320) | after a restart nothing else says whether this entry was counted, cost a key or was free (a GM's); a rule read again from the settings would give a key to somebody who paid none, or none to somebody who did | Phase 7 Task 4a |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | What PvPGold holds inside a room (stake, reward?) | Phase 7 | observe a PvP event entry |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- A second record for one character is refused; deleting a room with records is refused; an arrival before the entry is refused.

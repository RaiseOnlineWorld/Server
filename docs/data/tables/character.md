# `game.character` — a player character

| Field | Value |
|---|---|
| Kind | dynamic |
| Task group | 14a |
| Table status | guessed (only `slot`, `created_at`, `deleted_at`; the rest is verified or observed) |
| Approval | 2026-12-07, K68; columns `world_route`, `world_route_zone_id` 2026-12-10, K123; column `channel` 2026-12-10, K127; column `resurrection_gate_name` 2026-12-22, K242 (4); column `hides_equipment_info` 2026-12-23, K258 (3) (`docs/data/tables/_approvals.md`) |
| Extractor | none |
| Rows | written by the server |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| SDK struct | `PlayerInfoDb : TableRowBase` | the character row; every member is judged in 1c | verified |
| SDK struct | `DataBasePlayerSkinSavedStruct` | the saved appearance | verified |
| SDK struct | `TCPServerLoginTeleportSession`, `PlayerControllerNative.*Db` | which values are handed over per session, which lists belong to a character | verified |
| TCP captures | 0x31 (3 logins, 2 characters), 0x03/01 (own character), 0x03/05 and 0x03/06 (others) | which members are sent, value ranges, names | observed |
| HTTP capture | `/characters` response | fields of the character list | observed |
| Client widgets | `UmgMorfAll2`, `UmgSkin2`, `LobyPlayerState` (Blueprint bytecode) | slots, name length, nation, deletion | verified |

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| `deleted_characters` | a deleted character can be restored | we mark the row instead of copying it | guessed |
| `account_characters` (`character_id_1` … `_4`) | confirms four slots | we use one row per character with `slot` | guessed |

### 1c. Every member of `PlayerInfoDb`

| Member | Verdict | Reason |
|---|---|---|
| `ID` | persisted: `character_id` | 0x31, 0x03 `playerCharacterId`, HTTP `id` |
| `user_id` | persisted: `account_id` | 0x31 |
| `SessionKey` | session | issued at each login; a secret that must not be stored |
| `PlayerWalletAdress` | not taken | crypto wallet; not part of 0x31, 0x03 or the HTTP API |
| `PlayerName` | persisted: `name` | 0x31, 0x03, HTTP |
| `PlayerClass` | persisted: `class` | 0x31, 0x03, HTTP |
| `gender` | not persisted, sent as 0 | 0 in all three 0x31, for a female (race 12) and a male (race 13) character; the sex is part of `race`. The older note "female 0, male 1" in the creation rules is disproved by this |
| `health`, `mana` | persisted | 0x31; current values. One login shows health 6231 with an unbuffed maximum of 4154, so no upper check |
| `Level`, `experience` | persisted | 0x31, HTTP `level` |
| `clan` | other table | clan membership, Phase 6; until then −1 is sent |
| `PosX`, `PosY`, `PosZ`, `rotation_yaw` | persisted: `position_x`, `position_y`, `position_z`, `rotation_yaw` | 0x31 |
| `Race`, `Nation` | persisted | 0x31, 0x03, HTTP |
| `Skill_Po0` … `Skill_Po10` | persisted: `skill_point0` … `skill_point10` | 0x31 |
| `LoyaltyMonthly`, `Loyalty` | persisted | 0x31, HTTP `Loyalty` |
| `Cha`, `Intel`, `dex`, `Sta`, `Strong`, `Points` | persisted | 0x31 |
| `Authority` | other table: `game.account.authority` | 0x31 and 0x03 take it from there. One place for GM rights; see `account.md` decision 2 |
| `Gold` | persisted | 0x31 |
| `Zone` | persisted: `zone_id` | 0x31, HTTP `Zone` |
| `RoomID`, `EventId`, `PRoomType` | other table: event-room record of group 14h (decision 4) | sent in 0x31 (`roomId`, `eventId`, `roomType`; the handler sets `RoomLoadingSucces` from the sign of `RoomID`), so official Rise can put a returning player straight back into a room. −1, −1, 5 (`RoomType::None`) in all three captured logins |
| `OldZone`, `TeamNumber` | other table: same record | not sent in 0x31; together with room and event they form `TCPServerLoginTeleportSession`, the hand-over record between zones |
| `PvPGold` | other table: same record, `bigint` (N-16, spec §11.3); meaning unresolved | FString; also in `BeaconRegisterEventUser` and `ITEMTABLEBASE` next to `TeamNumber`, so it belongs to event registration; never seen with a value |
| `AccountName` | other table: `game.account.login_name` | TCP 0x01 |
| `GameTotalSeconds` | persisted: `game_total_seconds` | total play time; nothing else can restore it |
| `LogOutUnixTime` | persisted: `logged_out_at` | needed for values that depend on the time offline |
| `StartTime` | session | by its name and neighbours the start of the current play session, added to `GameTotalSeconds` at logout (guessed); not sent in 0x31 |
| `OfflineZone` | other table | zone of the offline merchant stall (`MMO_Native_Player.OflineZoneId` stands next to `OflinePlayerID`, `OflineShopPlayerName`); belongs to the stall, Phase 6 |
| `PlayerPunishmentArray` | other table: `game.character_punishment` | |
| `PrimaryRank`, `SecondaryRank` | derived | positions in the battle point rankings (`EPlayerRankingGroups` 1 and 2), computed from `loyalty` values of characters that are not deleted |
| `VerifyRank` | persisted: `verify_rank` | same enum, but assigned, not computable; 0x03 `verifyRank` |
| `ActionPoints`, `AwakeLevel` | persisted | 0x31, 0x03 |
| `GearScore` | derived | from equipment (14b) |
| `ClanAlliance` | other table | clan, Phase 6 |

The lists of `PlayerControllerNative` that belong to this group: `SkillShortCutDb` → `game.character_skillbar`, `m_savedMagicMapDb` → `game.character_saved_skill`. The others are on the gap list of the report.

`DataBasePlayerSkinSavedStruct`: every member is persisted; its `Race` is the same as `PlayerInfoDb.Race` (equal in 376 of 376 actor records) and is not stored twice.

Not persisted although 0x03 sends it: maximum HP, MP and weight (computed); hide helmet, armour and wings (the client sends its own saved setting after joining: `ServerHideHelmet`, `HelmetHidingEquip_Server`); posture, stall, team, mount (state of the moment). `AnimFxId` (`MMO_Native_Player`, u8; 0 or 1, non-zero in 79 of 376 actor records): meaning unresolved, not in `PlayerInfoDb` and no client RPC sets it, so it is not persisted; the encoder sends 0 until it is resolved (gap list).

The HTTP `/characters` entry needs `id`, `user_id`, `name`, `class`, `nation`, `Race`, `level`, `Zone`, `Loyalty`, all appearance fields, `Clan`, `ZoneName`, `items` and a token: all available from this table, 14b (equipment), 14f (zone name) and the session.

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `character_id` | `ID` | bigint | identifier | — | — | no | verified | identity; int32 on the wire |
| `account_id` | `user_id` | bigint | owner | — | — | no | verified | |
| `slot` | — | smallint | position in the character list, 0–3 | — | — | no | guessed | server: new |
| `name` | `PlayerName` | text | character name | — | — | no | verified | rules in section 3 |
| `nation` | `Nation` | integer | nation, equal for all characters of an account | — | Nation | no | verified | together with `race` and `class` one row of `content.class_start` |
| `race` | `Race` | integer | race | — | ClassRace | no | verified | |
| `class` | `PlayerClass` | integer | class | — | EPlayerClass | no | verified | |
| `level` | `Level` | integer | level | — | — | no | verified | default 1 |
| `experience` | `experience` | bigint | experience within the level | — | — | no | verified | FString; 4133225673 seen; default 0 |
| `health` | `health` | integer | current HP | — | — | no | verified | |
| `mana` | `mana` | integer | current MP or SP | — | — | no | verified | |
| `strength` | `Strong` | integer | base stat | — | — | no | verified | 0x13 sends item bonuses separately |
| `stamina` | `Sta` | integer | base stat | — | — | no | verified | |
| `dexterity` | `dex` | integer | base stat | — | — | no | verified | |
| `intelligence` | `Intel` | integer | base stat | — | — | no | verified | full word by K53 (supersedes N-10) |
| `charisma` | `Cha` | integer | base stat | — | — | no | verified | |
| `stat_points` | `Points` | integer | unspent stat points | — | — | no | verified | |
| `skill_point0` | `Skill_Po0` | integer | unspent skill points | — | — | no | observed | level 82: 6 here, sum of all eleven 146 = 2·(82 − 9) |
| `skill_point1` … `skill_point10` | `Skill_Po1` … `Skill_Po10` | integer | points in skill tree 1 … 10 | — | — | no | verified | only 5–8 are non-zero in captures and Deathmatch templates; default 0. Column k is the client's `GetSkillPoint(k)` (`pawn[0x30DC + k]`, 0-based; 5–8 = `SkillPointCategory`, 8 the master tree; G-P3-73) |
| `awake_level` | `AwakeLevel` | integer | awakening level | — | — | no | verified | 0–10 seen; default 0 |
| `action_points` | `ActionPoints` | integer | action points | — | — | no | verified | default 0 |
| `action_points_reset_day` | — | date | the game day the stored action points belong to; NULL = never written with a day (migration game/0235, Phase 6 Task 3; approved, K231 (2)) | — | — | yes | guessed | ours: the monthly reset (PN 11.0.3). A write of a later month replaces the points, one of the same month adds, one of an earlier month is dropped (`ro-db::repo::points`); NULL takes nothing away |
| `gold` | `Gold` | bigint | carried money | — | — | no | verified | FString; default 0 |
| `loyalty` | `Loyalty` | bigint | battle points | — | — | no | verified | FString; default 0 |
| `loyalty_monthly` | `LoyaltyMonthly` | bigint | battle points of the season | — | — | no | verified | int32, `bigint` by N-16; default 0 |
| `loyalty_period_id` | — | bigint | the season (`game.ranking_period`) `loyalty_monthly` belongs to; NULL = saved in none yet | — | — | yes | guessed | server: new; approved K244 (4) (P19 of the Phase 7 plan, migration game 0541) |
| `verify_rank` | `VerifyRank` | smallint | assigned rank mark | — | — | no | verified | 0 in every capture; default 0 |
| `zone_id` | `Zone` | integer | zone to return to | — | — | no | verified | 7000, 2000, 6000 seen |
| `resurrection_gate_name` | — | text | the resurrection point the character chose, by `content.map_start_point.gate_name`; `Escape` goes there, and to the town without one | — | — | yes | guessed | server: new (K242 (4)); NULL = none chosen; nothing writes it until the request is known |
| `position_x`, `position_y`, `position_z` | `PosX`, `PosY`, `PosZ` | integer | position in that zone, cm | — | — | no | verified | whole numbers in Rise |
| `rotation_yaw` | `rotation_yaw` | real | facing, degrees | — | — | no | verified | −106 .. 167.34 seen |
| `skin_color_index` | `SkinColorIndex` | smallint | position in the race's list of skin colours | — | — | no | verified | 0–17 seen |
| `eye_index` | `EyeIndex` | smallint | same, eyes | — | — | no | verified | 0–9 seen |
| `hair_index` | `HairIndex` | smallint | same, hair | — | — | no | verified | 0–8 seen |
| `hair_color` | `HairRgb` | integer | packed colour | — | — | no | verified | signed, as in HTTP |
| `eye_color` | `EyeRgb` | integer | packed colour | — | — | no | verified | |
| `lip_edge_color` | `LipKenar` | integer | packed colour of the lip outline | — | — | no | verified | |
| `lip_center_color` | `LipOrta` | integer | packed colour of the lip centre | — | — | no | verified | |
| `eye_shadow_color` | `eyeshadow` | integer | packed colour | — | — | no | verified | |
| `eyelash_color` | `EyeLash` | integer | packed colour | — | — | no | verified | HTTP `EyeLashRgb` |
| `head_tattoo_image_index` | `TattoImageIdxHead` | smallint | head tattoo, 255 = none | — | — | no | verified | |
| `tattoo_color` | `TattoRgb` | integer | packed colour | — | — | no | verified | HTTP `TattoColor` |
| `mask_scalar` | `MaskScalar` | smallint | eyelash size, slider × 10 | — | — | no | verified | 10–16 seen, creator allows 10–100 |
| `fade_distance` | `FadeDistance` | smallint | eyelash distance, slider × 10 | — | — | no | verified | 0–100 |
| `morph_array` | `MorfArray` | bytea | face and body sliders, int8 per position | — | — | no | verified | decision 6 |
| `game_total_seconds` | `GameTotalSeconds` | integer | total play time | sec | — | no | verified | default 0 |
| `logged_out_at` | `LogOutUnixTime` | timestamptz | last logout | — | — | yes | verified | NULL = never |
| `created_at` | — | timestamptz | creation | — | — | no | guessed | server: new; default `now()` |
| `deleted_at` | — | timestamptz | deletion | — | — | yes | guessed | server: new; NULL = exists |
| `world_route` | `world_route` (character ticket claim) | text | the `world_route` claim of the character's ticket: 64 lower-case hexadecimal characters (32 random bytes); meaning not decoded, the client does not read it | — | — | yes | guessed | K123 (game 0017); drawn by the login API for the character's instance and kept while the character's stored zone at list time stays the same (a character that leaves and returns before the next list keeps it) |
| `channel` | — | smallint | the channel of `zone_id` the character was last saved on; at login it is taken again when open with a free seat, otherwise fill-first; 0x31 `PlayerInfoDb.Zone` carries the channel's wire zone number (`zone_id + channel - 1`) | — | — | yes | guessed | server: new (K127, K121 U-4); NULL = never saved on a channel (channel 1) |
| `world_route_zone_id` | — | integer | the instance (zone) the stored `world_route` was drawn for; a character in another zone gets a new route | — | — | yes | guessed | server: new (K123); set together with `world_route` |
| `hides_equipment_info` | — | boolean | nobody may look at the equipment with `/playerinfo`; the client tells its setting once in each login and it is then saved with the character | — | — | no | guessed | server: new (K258 (3), Phase 8 Task 35, game 0454); default false. `Server_StatusChangePlayerEquipmentEnabled(bVal)` carries the opposite |

### 2a. Guessed columns

`slot`, `created_at`, `deleted_at` (new, no Rise counterpart); `world_route` and `world_route_zone_id` (K123).

### 2b. Source columns not imported

See 1c.

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `character_pkey` | `(character_id)`, `bigint GENERATED ALWAYS AS IDENTITY` | an identity never gives a number twice, not even after a delete or rollback. Ids are drawn only by inserts that will succeed (life cycle below), so the 2147483647 numbers the int32 field allows are not burnt by failures |
| Foreign key | `character_account_id_nation_fkey` | `(account_id, nation) → game.account(account_id, nation)` `ON DELETE RESTRICT`, deferrable, initially immediate | every character has its account's nation. A nation transfer defers the check and changes account and characters in one transaction |
| Foreign key | `character_race_nation_class_fkey` | `(race, nation, class) → content.class_start(race, nation, class)` `ON DELETE RESTRICT`, deferrable, initially immediate | only combinations the client can create; through `class_start` also a COEFFICIENT row. 0 violations among the 13 race/class pairs of the 111 captured player states. A nation transfer (`LogPlayerFactionChange` changes nation, class and race together) defers the check and also remaps the appearance: indices and colours are lists of the race (open question 3) |
| Foreign key | `character_level_fkey` | `level → content.level_exp(level)` `ON DELETE RESTRICT` | the level stays inside the table (1–100) |
| Checked reference | — | `awake_level` = 0 or a row of `content.awake_level(awake_level)` (14g, rows 1–30); `[[reference]]` with `none_value = 0`, `expected_violations = 0` (added by 14g) | not a foreign key, because 0 (not awakened, the start value) has no row; checked by the server when the level changes and by the content loader at start. Captured values 0–10: 0 violations |
| Foreign key | `character_zone_id_fkey` | `zone_id → content.zone_definition(zone_id)` `ON DELETE RESTRICT` | table of 14f; created by the cross-group migration game 0010 (ruling P64) |
| Unique index | `character_name_key` | `(lower(name COLLATE "C")) WHERE deleted_at IS NULL` | names of living characters are unique without regard to case; the name of a deleted character is free at once (user approval 2026-12-07, decision 9) |
| Index | `character_name_idx` | `(lower(name COLLATE "C"))` | lookup of deleted characters by name for an admin restore |
| Unique index | `character_account_id_slot_key` | `(account_id, slot) WHERE deleted_at IS NULL` | at most four living characters, also when two creation requests arrive together |
| Index | `character_account_id_nation_idx` | `(account_id, nation)` | N-28 |
| Index | `character_race_nation_class_idx`, `character_level_idx`, `character_zone_id_idx` | `(race, nation, class)`, `(level)`, `(zone_id)` | N-28 |
| Foreign key | `character_loyalty_period_id_fkey` | `loyalty_period_id` → `game.ranking_period` ON DELETE RESTRICT | K244 (4), game 0541 |
| Index | `character_loyalty_period_id_idx` | `(loyalty_period_id)` | N-28; K244 (4), game 0541 |
| Check | `character_name_check` | `name ~ '^[A-Za-z0-9_]{3,20}$'` | below |
| Check | `character_slot_check` | `slot BETWEEN 0 AND 3` | client limit |
| Check | `character_character_id_check` | `character_id <= 2147483647` | must fit the int32 field of the wire; see "Identifier limit" below |
| Check | `character_experience_check` | `experience >= 0` | a negative amount is always a server bug |
| Check | `character_gold_check` | `gold >= 0` | a negative amount is always a server bug |
| Check | `character_loyalty_check` | `loyalty >= 0` | a negative amount is always a server bug |
| Check | `character_loyalty_monthly_check` | `loyalty_monthly >= 0` | a negative amount is always a server bug |
| Check | `character_health_check` | `health >= 0` | a negative amount is always a server bug |
| Check | `character_mana_check` | `mana >= 0` | a negative amount is always a server bug |
| Check | `character_stat_points_check` | `stat_points >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point0_check` | `skill_point0 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point1_check` | `skill_point1 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point2_check` | `skill_point2 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point3_check` | `skill_point3 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point4_check` | `skill_point4 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point5_check` | `skill_point5 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point6_check` | `skill_point6 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point7_check` | `skill_point7 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point8_check` | `skill_point8 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point9_check` | `skill_point9 >= 0` | a negative amount is always a server bug |
| Check | `character_skill_point10_check` | `skill_point10 >= 0` | a negative amount is always a server bug |
| Check | `character_awake_level_check` | `awake_level >= 0` | a negative amount is always a server bug |
| Check | `character_action_points_check` | `action_points >= 0` | a negative amount is always a server bug |
| Check | `character_game_total_seconds_check` | `game_total_seconds >= 0` | a negative amount is always a server bug |
| Check | `character_channel_check` | `channel IS NULL OR channel >= 1` | channels count from 1 |
| Check | `character_resurrection_gate_name_check` | `resurrection_gate_name IS NULL OR resurrection_gate_name <> ''` | no choice is NULL |
| Check | `character_world_route_check` | `world_route ~ '^[0-9a-f]{64}$'` | the shape of the official claim (K123) |
| Check | `character_world_route_zone_id_check` | `(world_route IS NULL) = (world_route_zone_id IS NULL)` | a route always names the instance it was drawn for |
| Check | `character_strength_check` | `strength BETWEEN 0 AND 255` | 0x13/02 sends base stats as u8; captures and Deathmatch templates reach 255 |
| Check | `character_stamina_check` | `stamina BETWEEN 0 AND 255` | 0x13/02 sends base stats as u8; captures and Deathmatch templates reach 255 |
| Check | `character_dexterity_check` | `dexterity BETWEEN 0 AND 255` | 0x13/02 sends base stats as u8; captures and Deathmatch templates reach 255 |
| Check | `character_intelligence_check` | `intelligence BETWEEN 0 AND 255` | 0x13/02 sends base stats as u8; captures and Deathmatch templates reach 255 |
| Check | `character_charisma_check` | `charisma BETWEEN 0 AND 255` | 0x13/02 sends base stats as u8; captures and Deathmatch templates reach 255 |
| Check | `character_skin_color_index_check` | `skin_color_index BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_eye_index_check` | `eye_index BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_hair_index_check` | `hair_index BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_head_tattoo_image_index_check` | `head_tattoo_image_index BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_mask_scalar_check` | `mask_scalar BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_fade_distance_check` | `fade_distance BETWEEN 0 AND 255` | u8 in the SDK struct |
| Check | `character_morph_array_check` | `octet_length(morph_array) = 123` | decision 6 |

**Names.**

| Rule | Value | Evidence |
|---|---|---|
| Length | 3 to 20 characters | verified: `UmgSkin2` refuses others with "Player Name Min 3 Max 20" |
| Characters | `A–Z a–z 0–9 _` | observed: 108 distinct names in the captures use only these; length 3 to 20. The client itself checks no characters |
| Turkish letters | not allowed, so İ, I, ı and i cannot be confused | follows from the row above |
| Comparison | ignores case, with the locale-independent `"C"` rules: `I` equals `i` | guessed; no two captured names differ only in case. With a Turkish locale `lower('I')` would be `ı`, therefore the explicit collation (tested on PostgreSQL 19) |
| Forbidden words | none yet | the client has a word list (`BlockedWordsDT`, 31 rows) but does not use it on the creation screen; policy for Phase 1 |

**Life cycle.**

- Creation: the login service validates everything first (name rules, legal combination, free slot, appearance), then in one transaction at isolation level READ COMMITTED locks the account row (`FOR UPDATE`) and takes a transaction advisory lock on the folded name, then checks the name. Under READ COMMITTED each statement takes a new snapshot, so a lookup made after waiting for the lock sees a name that the previous holder committed; under REPEATABLE READ it would not, and the insert would hit the unique index. Then it sets the account's nation if it has none, takes the lowest free slot and inserts. A request that would fail never reaches the insert, so no id is drawn for it; only a crash or a database error can still lose one. Rate limits on creation: Phase 1 login service.
- Deletion: `deleted_at = now()`. The row and its items stay; the slot and the name are free at once. The row keeps its nation and stays bound by the nation key, so the account cannot change nation while a deleted character of the old nation exists, unless the transfer converts it too. The client has a delete button with the question "Are you sure?", but confirming only closes the dialog: no request is sent. Deletion is therefore an admin command. Leaving the clan, ending friendships, closing an offline stall and handling mail and auctions belong to the tables of Phase 6 and are not covered here; ranking queries leave deleted characters out.
- Identifier limit: when the identity reaches 2147483648, the check `character_character_id_check` fails and no character can be created any more; nothing else breaks. The admin API exports the last id as a metric with an alert at 2000000000 (guessed threshold, config); at today's rates that is far away, and burnt ids come only from crashes.
- Restoring: `deleted_at = NULL`, only when a slot is free and no living character has the same name (folded); if the name was taken in the meantime, the admin must give the restored character a new name in the same transaction (the unique index refuses it otherwise); otherwise the admin must delete or move another character first.
- A closed account keeps its characters unchanged; they cannot be reached because the login is refused.

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | `character_id` and `account_id` are `bigint` although Rise declares int32 | shared identifier of all groups; the identity limit prevents values the wire cannot carry | task contract |
| 2 | Appearance is part of this table | exactly one per character, loaded together with it for the list and the spawn | SDK |
| 3 | Eleven `skill_point` columns, not a child table | Rise has a fixed set; always read and written together. Spelled as in `DMCharacterData.Skill_Point0` | SDK, client schema |
| 4 | **`zone_id` and the position always mean a place that exists after a restart.** While a character is in an event room or dungeon they keep the place it came from (the role of `OldZone`). Room, event, room type, team, `OldZone` and `PvPGold` go to an event-room record owned by the World (instance) layer and designed in group 14h; it is written when a character enters a room and removed when the room ends. At login the 0x31 values come from that record if its room still runs, else −1, −1, 5. Approved by the user on 2026-12-07 | rooms live in memory (single process, K4) and do not survive a restart, so a value in this table could point to a room that is gone. How official Rise behaves after a disconnect or crash inside an event or dungeon was **not observed** | SDK, 0x31 |
| 5 | Columns ending in `_index` keep that word instead of `_id` (N-9) | they are positions in a list of the race's DataTable row, not identifiers | creation rules |
| 6 | `morph_array` has 123 bytes, the length of `create-character` and `/characters`. TCP 0x03 sends 121 | for the captured character the 121 bytes are the beginning of the 123; the last two are 0 | captures |
| 7 | Colours are stored as the signed integer the client sends | the packing is native client code; the server never interprets it | creation rules |
| 8 | `Strong` → `strength`, `Points` → `stat_points`, `LipKenar`/`LipOrta` → `lip_edge_color`/`lip_center_color`, `Tatto` → `tattoo`, `Morf` → `morph`, `Rgb` → `color`, `Intel` → `intelligence`, `Pos` → `position`, `Idx` → `index`, `GameTotalSeconds` → `game_total_seconds` | N-23 and K53: column names are full English words, so the abbreviation `Rgb` of `HairRgb`, `EyeRgb`, `TattoRgb` is written as `color` | SDK, K53 |
| 9 | The name of a deleted character is free at once; restoring may need a rename | user approval 2026-12-07 | user |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Is `StartTime` the start of the session? | nothing, it is not stored | observation not possible (never sent) |
| 2 | What sets `VerifyRank`, and which values exist? | nothing, 0 until known | captures of a player with the mark |
| 3 | Limits of the appearance values per race; mapping of appearance on a nation transfer | validation of `create-character` (Phase 1); nation transfer | 14g must import `DT_CharacterSkinMaterial`, `DT_TattooImageInfoDB` and `DT_MorphSliderGroupDB_00/_01` |
| 4 | When are `loyalty_monthly` and `action_points` reset? (`EPointResetType`) | ranking (Phase 6) | observation |
| 5 | Official gold cap (Knight Online used 2100000000; Rise sends gold as a string, so it may be higher) | a `gold` upper check | observation of a character near the cap |
| 6 | Can a job change give a class id that is not a start class? `EPlayerInfoChangeType::JobChange` exists, but every captured character from level 1 to 85 has one of the eight start ids | the composite key would block such a change | observation |
| 7 | Official behaviour after a disconnect or server crash inside an event room or dungeon | decision 4 | observation on the official server |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** tests insert a fifth character, a name differing only in case, a name with `ı`, a character of the other nation, an illegal race/class pair, level 101, a stat of 256, a negative amount, and a hard delete of an account with characters; each must fail.
- **Round trip:** the values of the three captured 0x31 messages, written and read, encode to the same fields.

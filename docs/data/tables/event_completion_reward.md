# `content.event_completion_reward` — every reward of an event or room except calendar-event rewards (14g): result gifts (win, lose, draw, by group, difficulty or gear score), placement rewards by rank range, and the random pool at the end of a match

Mapping: [`../mapping/event_completion_reward.toml`](../mapping/event_completion_reward.toml). Group overview, cases and integrity rules: [../event-spawn-model.md](../event-spawn-model.md).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | 14h |
| Table status | guessed (items and counts as placed in the event rooms (three dungeon rooms inherit class-default runes); drop_rate unit, draw rule, tie rule and team ranking are not in the client) |
| Approval | approved 2026-12-07 (K64); recorded in `_approvals.md` |
| Extractor | none |
| Rows | seeded by `level_spawner` (event ids provisional): the 121 approved rows (66 result rows: Blood Valley 6, Crystal Fortress 24, Inferno 18 by group and difficulty + 9 by gear score, Abandoners Cave, Lava and Swamp 3 each from the class default; 30 placement rows: DeathMatch, SnowBall, Mount Race; 25 pool rows: 5 rooms) of which the 9 class-default dungeon rows name 701100200, 701100300, 701100100, the runes' former item numbers (the level export names them beside: 200 Epic Rune, 300 Basic Rune, 100 Rare Rune). By K88/K89/K90 they are read through the icon: Rise keeps the convention icon = item number / 10, and the item that carries that icon (`content.item.icon_id`, Rise IconID) is the reward; when several items carry it, only those of the kind the other numbers of the trio resolve to uniquely remain, and exactly one must remain. Result, guessed with the full evidence in row_basis: icon 70110020 → 508150103 (win), 70110010 → 508150102 (draw), and icon 70110030, carried by 8 items of which only 508150101 (Common Rune) has kind 97, the kind of the other two → 508150101 (lose), in all three rooms: all 121 rows written. The rune trio 100/200/300 is the class default of 7 EventRoom classes (EventRoom_Bp, _Bp_CFW, _Bp_COM, _DM, _Dungeon, _MageTournement, _Mount); every placed room except the three dungeons (Abandoners Cave, Lava, Swamp) overrides it with its own lists (or with empty lists). The K83 rooms (8v8, Clan Boss, Kaleb, Svaland) have no row: the 25 that stood here rested on the player guide alone (K220 (4)) and paid a whole drop list to every winner; content/0140 takes them out of a seeded database where the operator left them unchanged. Their rewards are open (G-P7-10). An unknown item is a difference (exit 1). Total 121. `reward_number` counts 1, 2, … within the event in the order result rows (`WinGift`, `LostGift`, `BeraberGift`, then `*_Group1..3`, then the gear-score brackets), placement rows, pool rows; a skipped row keeps its number. Rows of lists the level sets are verified, rows of class-default lists guessed |
| Depends on | event_definition; 14b content.item |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Client DB schema / SDK | EVENTGIFT_MANAGER {ID, ServerID, EventName, EventID, GiftType, ItemNum, ItemName, Count, Duration, ExpirationTime, Flag, Status}, EVENTGIFTS_STATUS (Win/Lose/Draw, groups 1..5), enum EGiftGroupTypes; MMOUtility.DumpEventGiftArrayToSQL; EventRoom EventGiftManagerID in RiseOnline-Win64-Shipping_SDK-Ingame.h | shape of the Rise reward table; 0 rows in the client | verified |
| Blueprint defaults | result gifts: EventRoom_Bp in L_BloodValley (Win 385054000×2, 900004000×100; Lost and Draw 385055000×1, 900004000×25); EventRoom_Bp_CFW (Win/Lost/Beraber × Group1..3, 24 items); EventRoom_Bp_COM Inferno (Win/Lost/Beraber × Group1..3 = GiftsData.LevelBasedGift normal/hard/hell, identical values, 18 items; GearScoreBasedGift 5000-6000, 6001-7000, 7001+, 9 items); EventRoom_Dungeon class default (Win 701100200, Lost 701100300, Draw 701100100) in Abandoners Cave, Lava and Swamp, which set no own list | result rewards | verified |
| Blueprint defaults and bytecode | WinGift of EventRoom_DM in L_DeathMatch (508150104×2, ×1, ×1, 508150103×1 ×4, 385054000, 385053000, 385055000) and L_SnowBall (385068000×2, ×1, ×1, 385163000×2, ×2, ×1 ×5); WinGift of EventRoom_Mount (385054000 ×3, 385065000 ×7); EventRoom_DM.GetLeaderBoardArray (LeaderBoard: Kills, Deaths, BattlePoints); EventRoom_Mount.PlayerRaceFinished(PlayerId, GiftIndex) | placement rewards: one array element per place | verified |
| Blueprint defaults | MatchCompleteGiftsArray of EventRoom_Bp_CFW, _DM (DeathMatch, SnowBall), _Mount, _COM: 385058000×1, 389020000×250, 385162000×1, 385053000×1, 385054000×1, Droprate 2000 each; MatchCompleteGiftRewardCount 3 | random pool | verified |

Which source wins: the level export and the blueprint bytecode decide structure and meaning; HDKO never decides (K40).

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| event_rewards (local_id, iswinner, item_id_1..3), event_chaos_rewards (rank_id), cindwar_rewards (irankd) | reward per result or rank | fixed item columns | guessed |

## 2. Columns

| New name | Original | Type | Meaning (Rise definition) | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `event_id` | `EventID` | integer | Event (EVENTGIFT_MANAGER.EventID = EventRoom EventGiftManagerID) | — | — | no | verified | int32 |
| `reward_number` | `ID` | smallint | Position of the row within the event (result rows, then placement rows, then pool rows; Rise array order kept) | — | — | no | verified | list position (EVENTGIFT_MANAGER numbers its rows by ID) |
| `result` | `GiftType` | text | 'win', 'lose', 'draw' (EGiftGroupTypes WinRewards 1-6, LoseRewards 101-106, DrawRewards 201-206) or 'any' (placement and pool rows, which Rise does not key by result) | — | — | no | verified | GiftType split into result and group; together they give back the EGiftGroupTypes value |
| `gift_group` | `GiftType` | smallint | Group of a result gift: 1..5 = EGiftGroupTypes WinRewardsG1 … (Rise rooms use Group1..3); NULL = the base value (WinRewards, LoseRewards, DrawRewards) | — | — | yes | verified | EGiftGroupTypes; which bracket a group means is set per event (difficulty for Inferno; level for Crystal Fortress, section 2c) |
| `difficulty` | `Level` | smallint | Dungeon difficulty the row applies to (GiftsData.LevelBasedGift.Level); NULL = all | — | EDungeonDifficulty | yes | verified | EDungeonDifficulty |
| `minimum_gear_score` | `GearScore.LowerBound` | integer | Lowest gear score the row applies to (GiftsData.GearScoreBasedGift); NULL = no lower bound | — | — | yes | verified | Int32Range, inclusive |
| `maximum_gear_score` | `GearScore.UpperBound` | integer | Highest gear score; NULL = open (the third Inferno bracket 7001+ has an open upper bound, value 0) | — | — | yes | verified | Int32Range, inclusive |
| `minimum_rank` | — | smallint | Best placement (1 = first) that receives this row; NULL = not a placement row | — | — | yes | guessed | server: new (user request K64); Rise places by array position: WinGift[i] is place i + 1 (Mount Race GiftIndex) |
| `maximum_rank` | — | smallint | Worst placement that receives this row (equal to minimum_rank for a single place); NULL together with minimum_rank | — | — | yes | guessed | server: new (K64) |
| `item_id` | `ItemNum` | integer | Full item number (foreign key, 14b content.item) | — | — | no | verified |  |
| `amount` | `Count` | integer | Pieces (EventGift.Count, ExchangeRewardItemInfo.Amount) | — | — | no | verified |  |
| `duration` | `Duration` | integer | Written to the created item (durability or charges, as 14e had found for EVENTGIFT_MANAGER) | unresolved | — | no | verified |  |
| `remaining_rental_time` | `RemainingRentalTime` | integer | Rental time of the created item; 0 in all pool rows; 0 for rows from EventGift (no such field) | unresolved | — | no | verified |  |
| `expiration_time` | `ExpirationTime` | integer | 0 = never; below 10,000,000 = minutes after receipt; from 10,000,000 on = Unix seconds (client tooltip, found by 14e) | — | — | no | verified |  |
| `flag` | `Flag` | smallint | Trade restriction of the created item (bFlag; 10 on the two 800051000 rows of Crystal Fortress) | — | ItemFlag | no | guessed | ItemFlag by analogy with other item structs |
| `drop_rate` | `Droprate` | integer | Weight or chance of the item in the random pool; NULL = given without a draw (result and placement rows); 2000 in all pool rows | unresolved | — | yes | verified | unit not proven |
| `rune_details` | `RuneDetails` | jsonb | ItemRuinSlot struct of the created item, verbatim; NULL = none | — | — | yes | verified | kept verbatim (K33); 14b owns the rune slot meaning |
| `is_enabled` | `Status` | boolean | false = not granted (EVENTGIFT_MANAGER loads only Status = 1) | — | — | no | verified | int32 1/0 in Rise |
| `row_status` | — | text | Provenance status of this row's values: verified, observed or guessed (R-PROTO-10) | — | — | no | guessed | server: new; same column as in the 14f tables |
| `row_basis` | — | text | Evidence for the row status (source file and actor, or the reason of the guess); never empty | — | — | no | guessed | server: new |

### 2a. Guessed columns

| Column | Basis |
|---|---|
| `minimum_rank` | server: new (user request K64); Rise places by array position: WinGift[i] is place i + 1 (Mount Race GiftIndex) |
| `maximum_rank` | server: new (K64) |
| `flag` | ItemFlag by analogy with other item structs |
| `row_status` | server: new; same column as in the 14f tables |
| `row_basis` | server: new |

Columns marked "server: new" have no Rise counterpart; their status is `guessed` because they are design choices, not observed values.

### 2b. Source columns not imported

| Source column | Where | Reason |
|---|---|---|
| ItemName, EventName | EVENTGIFT_MANAGER, EventGift | display copies of the item and event names; names come from content.item and event_definition |
| ServerID | EVENTGIFT_MANAGER | server selector of the Rise reward table; one game server here, 0 presumably "every server" (meaning not proven) |
| GiftText, WinnerDescription, LooserDescription, BeraberDescription, EndWidgetDescription | EventRoom_* | texts of the end widget (client display) |

### 2c. How a reward is chosen (stored rule, behaviour in the event module)

| Row kind | Selected when | Status |
|---|---|---|
| Result (`result` win/lose/draw) | The participant's side won, lost or drew (EEventRoomWinnerType) and its bracket matches: `gift_group` as the event configuration defines it (Inferno: group n = difficulty n − 1, the same values as LevelBasedGift), `difficulty`, gear score inside the range. Rows without a bracket go to everyone of that result | result verified; Crystal Fortress groups 1, 2, 3 = levels 60-69, 70-79, 80-85: the experience of the nine lists (win 7, 25, 50 million; draw 6, 15, 30; defeat 5, 12, 25) equals the official list by level (PN 5.0.1), and so do the chests. Inferno: the row of the difficulty **and** the row of the gear score are both given (official guide F 18698 calls the second one "extra") |
| Placement (`minimum_rank`) | The participant's place lies in the range. Individual events rank by the module's score: DeathMatch and SnowBall by kills (then fewer deaths, then more battle points), Mount Race by finishing order (PlayerRaceFinished, no ties). Ties share the better place (1, 1, 3). Team events: the team's place (winner 1, loser 2, draw both 1) | finishing order verified; kill order, tie rule and team rule guessed |
| Pool (`drop_rate`) | Every participant draws `completion_reward_count` items (event_definition.configuration; Rise 3) weighted by drop_rate | count verified; draw rule guessed |

For DeathMatch the placement rows from the placed room are what the server grants until observation; the calendar's DeathMatch list (14g `event_calendar_reward`, 385080000 first) stays Rise data there (K69). Calendar-event rewards are 14g's (`event_calendar_reward` and its server setting); this table holds every other event and room reward (K69).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | event_completion_reward_pkey | (event_id, reward_number) |  |
| Foreign key | event_completion_reward_event_id_fkey | → content.event_definition ON DELETE RESTRICT |  |
| Foreign key | event_completion_reward_item_id_fkey | item_id → content.item(item_id) ON DELETE RESTRICT | 14b; created by content migration 0008 |
| Index | event_completion_reward_item_id_idx | (item_id) | N-28: foreign key column that is not the first column of the primary key; created by content migration 0012 |
| Check | event_completion_reward_result_check | result IN ('any','win','lose','draw') |  |
| Check | event_completion_reward_kind_check | exactly one kind: result <> 'any' (result row), minimum_rank IS NOT NULL (placement row) or drop_rate IS NOT NULL (pool row) | a row is one kind |
| Check | event_completion_reward_rank_check | (minimum_rank IS NULL) = (maximum_rank IS NULL) AND (minimum_rank IS NULL OR (minimum_rank >= 1 AND maximum_rank >= minimum_rank)) | both or neither; in order |
| Check | event_completion_reward_bracket_check | gift_group BETWEEN 1 AND 5 when set; gift_group, difficulty and gear scores only on result rows; maximum_gear_score >= minimum_gear_score when both are set |  |
| Check | event_completion_reward_amount_check | amount >= 1 AND (drop_rate IS NULL OR drop_rate >= 0) |  |
| Check | event_completion_reward_row_status_check | row_status IN ('verified','observed','guessed') AND row_basis <> '' | R-PROTO-10 |

Every column is NOT NULL unless the table in section 2 says otherwise. Booleans default to `false`, except `is_enabled` (`true`).

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One home for every non-calendar event reward (K69) | Rise EVENTGIFT_MANAGER (planned as 14e event_gift, not created) is folded in: result + gift_group are its GiftType; placement and pool rows are added; calendar-event rewards stay in 14g event_calendar_reward | K69 |
| 2 | Rank range instead of one rank (K64) | a reward often covers several places (DeathMatch places 4-7 get 508150103 × 1); seeded placement rows use one place each, as the Rise arrays | BP WinGift |
| 3 | Inferno group rows carry both gift_group and difficulty | WinGift_Group1..3 and GiftsData.LevelBasedGift normal/hard/hell hold identical items: one row each, not two | level export |
| 4 | Class-default rewards of three dungeon rooms are seeded, marked guessed | Abandoners Cave, Lava and Swamp set no list, so the blueprint default (Epic, Basic, Rare Rune 7011x0000) applies; may be a placeholder | class default object |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | Unit of Droprate and the draw rule (with or without repetition) | Phase 7 | observe 3 match ends |
| 2 | Tie-break and team ranking (2c) | Phase 7 | observe a DeathMatch with equal kills |
| 3 | closed 2026-12-22: both (2c) | — | official guide F 18698 |
| 4 | The 25 researched rows (K83) are drop lists of dungeons, stored as `win` rows with amount 1: a winner would receive **all** of them at once, 13 items for Kaleb. They come from the player guide (K220 (4)) | before dungeons open | user: switch them off or remove them (`docs/data/event-configuration.md`, section 6) |

## 6. Verification

- **Mapping vs migration:** columns, types and nullability equal `information_schema.columns`.
- **Constraints:** one refused insert per check, unique rule and foreign key.
- **Enum values:** every value of each enum column exists in the catalog enum.
- Samples: Blood Valley win = 385054000 × 2 and 900004000 × 100; Crystal Fortress pool row 389020000 × 250, drop rate 2000; DeathMatch place 1 = 508150104 × 2, ranks 1..1.
- A row of two kinds, a row with one rank bound, or a group outside 1..5 is refused.

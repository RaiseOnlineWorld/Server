# New Year event 2027

**Source:** official patch 17.0.0 with its pictures and forum topics ([evidence](../research/web/2026-12-17-patch-17.0.0.md), tables `12-*`) and the official recording of 2026-12-22 ([evidence](../phase-7/new-year-official-20261222.md)); the recording wins. Numbers of items, monsters and quests: client build 2026-12-04; where build 2026-12-17 (17.0.0) differs, the text says so. **State:** seeded and switched off (migration content/0542). Nothing starts by itself.

## 1. Start and stop

| Part | Event | How | Ready |
|---|---|---|---|
| Snowmen and Chestmunch in Dorion, hurt by the basic attack alone; Ayaz Ata (62019) is the level's own NPC (`AgathaQuest_0` of client 17.0.0, content 0330): the event places no second one (K308 (3)) | -24 `christmas` | `event_start christmas`, at the end `event_stop christmas`; goes on after a restart | his quests, the Snowmen and the Chestmunch of Dorion with the import of build 2026-12-17 (section 2) |
| Bonus for the whole server: 300 % experience, 15 % battle points, 20 % gathering, 10 % crafting | -27 `new_year_experience`, -28 `new_year_battle_points`, -29 `new_year_gathering`, -30 `new_year_crafting` | `event_start <code>`; ends after 25 days or with `event_stop` | yes |
| Death Match in snowball mode, daily 19:00 | -12 `snowball_war` | set its row in `content.event_schedule` to `is_enabled`, restart | yes, without the clothes |
| Ayaz Ata as a boss, Death Valley, every hour | -25 `santa_death_valley` | switched off twice (event and schedule) | no: spawn group missing |
| Ayaz Ata as a boss, Narungard, daily 23:00 | -26 `santa_narungard` | the same | yes since K331 (content 0552): Ayaz Ata 62018 in the group `L_Narungard/santa` at the level's Santa Claus point (the seed's `SEASONS`), level 70 and 1,000,000 health of Ayaz Ata 62019, the rest by the fill rule (guessed); the schedule stays off; the experience of the patch note is not built |

The official time is 17 December 2026 to 11 January 2027; the event runs by patch, these dates this season (the user's rule K302 (4); the schedules of content 0542 hold them in `valid_from` and `valid_until`). The dates of the bonus events are not published.

## 2. What the client data brings

| Point | Numbers |
|---|---|
| Ayaz Ata 62019 | recorded at -107,859 / -3,496 / -251, level 70, 1,000,000 health, no shop; his place is the level's (K308 (3)), content 0542 sets his recorded values on Phase 5's row |
| Ten quests of 62019 | registrations 657 to 666, disabled in build 2026-12-04; the amounts equal this year's. 17.0.0 renames them "(2027)", so each has a new `QuestHash`; the mount of the first one is 810450450 (Santa's Sleigh) instead of 810450430 (Dino). Quests are written on `phase-5/quests-17` |
| Snowman 62002 and Chestmunch 62006 in Dorion | 15 slots each in `L_Dorion` of 17.0.0, none in the build before: one body, radius 2 m, again 60 s after the corpse went (recorded: 67.2 s after the death), both along the same strip (x -133,000 to -158,000, y -12,700 to 2,600). The seed `level_spawner` puts them into the group of the event, so they come and go with `christmas`. Recorded: level 70, 200 health, every basic hit takes 20 (`basic_attack_damage`), no skill hurts them, no gold; 6 experience before all bonuses (inferred from one kill). The Snowman strikes back and throws (Snowball Explosion, Charcoal Throw), the Chestmunch never does |
| Xmas Tree (`Lv_1_XmasTree_C`) | recorded: 19 in the region of the Snowmen; 20 trees in `L_Dorion` of 17.0.0, new: woodcutting level 1, a Branch 650008270 in 6 s, 1 experience; also with an axe of level 2 or 3. They stand only while `christmas` runs (`gathering_nodes`) |
| Craft: Snowman (650005200) | 10 Snowball 650005220, 2 Branch 650008270, 2 Charcoal 650012040, 1 Carrot 650005040: equal to the patch |
| Craft: Christmas Present Box (385163000) | 1 Baubles 650005230, 5 Snowflake 650005240, 5 Mistletoe 650005250; or 100 Christmas Stocking 650005260 |
| All six XMAS recipes | `is_active` = false in build 2026-12-04, true in 17.0.0: the only recipes whose switch changed. They are no part of the event: whoever has the materials can craft. The Cloak recipe now gives 810650000 instead of 820631000 |
| Cosmetic boxes (cloak, body, helmet) | the recipes hold 30 days 5 %, 15 days 10 %, 7 days 20 % and so on, as published |
| Prizes of the snowball mode | the client's room holds exactly the official ones (385068000, 385163000) |
| Chestmunch 62007 | placed six times in Death Valley (`L_IsleOfConquest_Revize`), before 17.0.0 too, so always there. 62006 and 62007 have one slot, pool 68001: the three materials; chances not published |

**Chances** (`monster_drop_slot`, migration content/0541 and `ro-import copy-drops`). The Farm premium doubles each by its own drop percent, as published.

| Monster | Slots |
|---|---|
| Snowman 62002 | Snowball 50 %, Snowball 20 %, Candy Cane 0 (in the client's list, not in the official one; guessed), Charcoal 1 %, Carrot 0.5 %, Branch 1 %, Bingo Chips 10 % |
| Ayaz Ata 62018, 62020; Santa Claus 62001 (guessed) | Present 385155000 50 %, the slot of one of three scrolls 0 % (not in the published list, forum topic 31190; content 9017, WP-6.1), costume body, cloak and helmet box 15 % each, wing box 20 %, Candy Cane 12.5 % |

## 3. Open

| Part | What is known | What is missing |
|---|---|---|
| Snowmen | places and values known (section 2) | whether there are nine areas (the level file and the recording have one strip); whether they attack first; damage and defence are guessed |
| Boss groups | Death Valley middle; Narungard. 62005 is placed in Narungard with 28800 s | K331: Narungard has 62018 at that point (guessed); the spot in Death Valley |
| Experience of the Narungard boss | percent of the level's need: 1-60 100, 61-65 70, 66-70 40, 71-75 30, 76-80 20, 81-83 15, 84-85 10, awake 1-10 5 | a new kind of reward; who gets it (everybody there, or whoever hit) is not published |
| Present 385155000, opened at the Fortune Teller | epic weapon 20 %, unique weapon 2.5 %, rare or epic jewelry 2.5 %, three scrolls 5 % each (10, 10, 5 pieces), Candy Cane 10 %; Farm premium doubles | the client's list gives 3 scrolls each and every weapon by itself: the groups by quality have to be made, and the chest draw has to know the Farm premium (one draw or several is not said) |
| Pool of broken items | Common, Rare, Epic and Unique items (K411 (23): the 2027 text F 31188 adds Common; the 2025 and 2026 texts named Rare, Epic and Unique) that break in an upgrade to +7 or higher during the event go into a server-wide pool, as +1; the Christmas present box (385163000, not the Present 385155000: the patch page names the crafted box) gives one with 10 %, else a Christmas stocking (650005260). **Built** (K412 (3)): table `game.event_broken_item` (game/1004, [document](tables/event_broken_item.md)), the anvil's failure writes the row while `christmas` runs, the box draws the oldest undrawn item off the tick and marks it in its own transaction (`ro_game::broken_pool`) | what is not published is guessed (`docs/phase-8/guessed-values.md`): a drawn item leaves the pool, no runes, an empty pool gives the Stocking, the oldest first. Open: whether the client's wheel shows the box at all (it has no `RATE_INFO_EXCHANGE` row; the right-click opens it too), an official recording of several boxes |
| The bonus for the whole server | four events (section 1) | no record that carries it was found; the experience of one kill fits 300 % on top. `ClientExternalBonusInfo` came once, all 0; the client's list of running events was empty |
| Clothes of the snowball mode | Christmas clothes, a Candy Cane 810470000 in each hand | which room characters, level and skills |
| Bingo | plan Task 29; card and column rule are official, and the window's answer is recorded: three rows of nine cells, three rewards (800021000, 800022000, 800023000, one of each, 10 uses, flag 10). The number is in the item: `Duration` of 800655000 (recorded: 86), flag 10, ends after 60 days (inferred) | the answer to a registered number, what a full row gives, the drop of 800655000 (our lists hold 800653000) |
| PvP ranking of New Year | plan Task 25; first ten of each nation and class | points earned since a start, payment in Rise Cash, numbers of the wing and the Regalia |
| Santa's Sleigh 810450450 | reward for 20 Snowmen | its item and mount rows: memory dump of the new build |
| Entry to Narungard needs a clan | patch 17.0.0 | clans (Phase 6) |
| Experience Boost Scroll 50 / 40 / 30 % | patch 17.0.0, row 41 | the values of Phase 4 Task 37 |

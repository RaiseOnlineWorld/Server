# Which gear and level decide the bracket of an event reward, and when they are read

Research of 2026-12-23 for K252 (4). Sources in the order of the rules: recordings, client data and Blueprints (build 2026-12-04), RE notes, Node prototype, official public pages. **Proven** = a source says it; **inferred** = it follows from sources; **open** = nobody says it.

## Answer

**The official server uses the gear score the player had when it entered the event. Changing gear inside does not change the reward.** The publisher says so in patch 11.0.4 of 13 November 2025, item 7:

- Turkish (the original): "Inferno etkinliğinde, içeride eşya değişimlerinden artık ödül alımınız etkilenmeyecektir. Etkinliğe giriş yaptığınız Gear Score baz alınacaktır."
- English page: "In the Inferno event, you will no longer receive rewards from item exchanges inside. Your Gear Score when you enter the event will be used as a basis."

The English first sentence is a poor translation. The Turkish one means: changing items inside no longer affects the reward you get. So before 11.0.4 it did, two weeks after the gear score reward came (11.0.3, 29 October 2025): the same exploit our review found.

Only **Inferno Temple** has a gear score bracket. The other events pay by level, by place or the same to everybody.

## Each event

| Event | What decides the list | Proof |
|---|---|---|
| Inferno Temple, extra crystals | gear score **at the entry**: 5000-6000, 6001-7000, 7001 and more; below 5000 no extra | PN 11.0.3 (2), PN 11.0.4 (7), F 18698; the same bounds in `GiftsData.GearScoreBasedGift` of the placed room |
| Inferno Temple, normal crystals | level: 79-81 Yellow, 82-83 Red, 84-85 Onyx for a win | F 31140; the three lists `normal`, `hard`, `hell` of `GiftsData.LevelBasedGift` hold exactly these crystals. So "difficulty" is the level band here, and nobody chooses it (inferred). Entry needs level 84 now, so only the third list is in use |
| Crystal Fortress War | level: 60-69, 70-79, 80-85. No gear score | PN 5.0.1, F 31140, the nine lists of the room |
| Blood Valley | the result only, one list each | Blueprint `EventRoom_Bp`: one `WinGift`, `LostGift`, `BeraberGift` |
| Mount Race | the place | lists by index, `PlayerRaceFinished(PlayerID, GiftIndex)` |
| Death Match, Snowball War | the place. Players use prepared characters, so their own gear cannot count (inferred) | room lists |
| Random pool (Crystal Fortress, Inferno, Mount Race, Death Match) | no bracket: 0 to 3 of the players in the room at the end | PN 11.0.0 |
| Sevenfold, dungeons | no gear bracket in any client data; a dungeon has the difficulty the party chose | calendar lists, `dungeon_difficulty` |
| Hunting race | our own event (K247), top 3 | - |

## Which gear score

- **Worn gear only** (proven): PN 10.0.0 gives points "for the items you equip" and says the total is on the Inventory Info screen. That window reads `m_TotalGearScore`; the client adds it up from the worn items and their runes (`docs/phase-4/re-sets-runes.md`, Q12-3, checked against two recordings).
- **Upgrades and runes count through the item** (proven): each upgrade step is an item row with its own gear score per class. Character level is not part of the sum.
- **Not the best gear in the bag** (inferred): the client has `GetBestGearScoreInInventory` beside `GetBestGearScoreInEquipments`, but in the exported Blueprint names I found no use of either.

## What supports it in the client

- The struct `SavedPlayer` has two fields: `TeamNumber` and **`SavedGearScore`**. It stands in the SDK next to `GiftSystem`, `LevelBasedGift` and `GearScoreBasedGift`. A room that saves each player's team and gear score is what 11.0.4 describes. That it is used for the reward is inferred from the name and place; no reflected property has this type.
- PN 11.0.4 (5) also repairs the missing extra reward after a lost connection. A saved value explains how the server can still pay it.
- `BeaconRegisterEventUser` and `MatchMakingPlayerData` carry a `GearScore` too: the one at the registration, for the minimum (3000 since PN 12.0.1) and the teams.

## What is open

| # | Question | Effect |
|---|---|---|
| 1 | Is "entry" the registration (Join) or the arrival in the room? "Etkinliğe giriş" fits the arrival better, and `SavedPlayer` holds the team, which is known only after the matching (inferred) | small: a player could change gear while it waits |
| 2 | Is the value kept when a player loses the connection and comes back? A saved value suggests yes | must be yes for us, or a reconnect opens the exploit again |
| 3 | Crystal Fortress: the level of the player or of the room? PN 4.3.0 speaks of "matches between levels 60-69", PN 3.1.2 (20 October 2022) fills rooms by level, and the room's Blueprint has names `DIFFICULTY`, `GetGift` and one `EventGiftArr`. All three point to **one group for the whole room** (inferred; the function's code was not read) | matters only in a room that mixes 79 and 80 |
| 4 | Build 17.0.0: the lists of the rooms were not exported. Its patch notes name no change | check at the switch |

**Contradictions:** the English and the Turkish sentence of 11.0.4 (7), solved above. F 18698 gives the minimum gear score 3000, PN 10.0.0 2500: the later one counts. Nothing contradicts the entry rule.

**Not used or not reachable:** no known recording holds an event room. The connections of the recordings I could list go to no port of a known event zone; `_udp_probe`, `full-proxy-20261206-185626`, `official-drop-udpmine` and the merged file were not listed. The Node prototype has no rule for it. HDKO has no gear bracket in the parts searched. The native code of `GiftVerCpp` was not read.

## Our server today (`phase-7-ahead` at 23284a53f)

1. **Gear and level are read at the end** (`Instance::read_reward_brackets`, `instance/event.rs:1099`). This is the rule the publisher gave up.
2. **Taking that call out is not enough:** `EventRun::entered` (`event/run.rs:435`) replaces the stored values when a player comes back after a lost connection. It must keep those of the first arrival.
3. **Inferno pays no normal crystals and no action points to anybody.** Its 18 rows carry `gift_group` and `difficulty`, the event has no `gift_groups` setting (`migrations/content/0321_event_settings.sql`), and a matched room has `difficulty: None` (`world/event/service/registration.rs`). `ResultRule::matches` then refuses all 18; only the gear score rows and the pool are paid. Found by reading, not run.
4. **One queue for all levels:** `world/event/service/registration.rs` keeps one `Queue` for an occurrence, although `matching.rs` describes one per level bracket. A level 60 can meet a level 85 in Crystal Fortress War, against PN 3.1.2.

## Recommendation

1. Read gear score **and** level once, at the player's **first arrival in the room**, and keep them until the payment, also over a reconnect. One rule for every event; the gear part is official, the level part is `guessed`.
2. Keep the minimum gear score check at the registration, and check it again at the arrival (`guessed`), so nobody registers with borrowed gear.
3. Inferno: add `gift_groups` 1 = 79-81, 2 = 82-83, 3 = 84-85 (F 31140) and let those rows match without a difficulty.
4. Crystal Fortress: one queue per level group; then the level of the room and of the player give the same list.
5. Tests: gear changed inside pays the entry's bracket; gear changed, connection lost and back pays the entry's bracket; an Inferno win at level 84 with gear score 5500 pays 2 Onyx, 70 action points and 1 Red.

No decision is needed on "entry or end": the source is official. Question 1 is the only choice left, and the arrival is the safe one.

## The recording that would settle questions 1 and 2

It needs an official character of **level 84 or 85 with gear score 5000 or more**, a Farm, Battle, Craft or XP premium, and spare gear that moves the score over a border (5000, 6001 or 7001). The Priest of our recordings (level 82, gear score 1989) cannot enter. Inferno runs at 08:00 and 20:30 Turkish time.

1. Start the recorders before the login (the usual workflow), then log in.
2. Put on the **higher** set. Note the gear score of the Inventory Info screen. Press Join.
3. While waiting, change to the **lower** set, in another bracket. Note the score again.
4. After the arrival in the room change back to the **higher** set and stay to the end. Do not leave with Exit: two exits bar from three events.
5. Note the result (win, loss, draw) and every crystal of the reward window and the bag.

Result: extra crystals of the lower bracket = the arrival counts; of the higher one = the registration (or the end, which 11.0.4 rules out). Choose sets whose brackets differ for a loss too: only 7001 and more gives 2 Green instead of 1; below 5000 gives none.

With the level 82 Priest a **Crystal Fortress War** (02:00, 14:00, 20:00) is possible instead. It does not show the gear rule, but it would be the first recorded event room: `ClientEventStartNotify` with its difficulty byte, and `ClientGiftsWidget` with the list (question 3).

## Questions for the RE peer

Client build 2026-12-04, image base 0x140000000:

1. `/Game/MMO/Blueprints/EventActor/EventRoom_Bp_CFW`, function **`GetGift`** (1855 bytes) and its calls in `FinishEventBp`: what does it compare (`DIFFICULTY` of the room, or a player's level), with which strings, and is it asked once per team or per player? The same for `EventRoom_Bp_COM`: is `GetGift` used there at all?
2. `MMOEventRoom.GiftVerCpp`, thunk 0x14553D6F0: is the body in the client or an empty stub? If it is there: does it read `GiftsData` (room +0x2A8), and from where does it take the gear score: a map of `SavedPlayer` in the room, or `m_TotalGearScore` (+0x134C) of the pawn?
3. If such a map exists: which function writes `SavedGearScore`, and when (registration, arrival, start)? Does `PvpPlayerRelogin` touch it?
4. Do `EventRoom_Bp_COM` and its placed room in 17.0.0 still have the same `GiftsData`?

## The answers of part A (2026-12-23, `docs/phase-7/re-partA-events.md` A8)

From the bytecode of the base room `EventRoom_Bp` (old build):

- **The base room pays by team and outcome, with no gear or level bracket** (verified). The end calls `GiftVerCpp(team, list, …)` once per team: the winning team gets `WinGift`, the losing team `LostGift`, at a draw both teams get `BeraberGift`. A team wins when its score reaches `WinningScore` (`GreaterEqual`). `GiveMatchCompleteReward(MatchCompleteGiftsArray, MatchCompleteGiftRewardCount)` is a separate call: the random pool. This is what our team war does (`event/module.rs`, `TeamWar::participants`): Blood Valley needs no change.
- **Question 1 of the RE peer stays open for Crystal Fortress War and Inferno:** `EventRoom_Bp_CFW` and `EventRoom_Bp_COM` (the rooms with `GetGift`, `DIFFICULTY` and `EventGiftArr`) are not in the old build's tree; they are new in 17.0.0. So whether their bracket is asked once per team or per player is still inferred.
- **Question 2:** the body of `GiftVerCpp` is native, not in the bytecode.
- **`SavedPlayer.SavedGearScore`** has no reflected property anywhere (confirmed): its use for the reward stays an inference from its name and place. The entry rule rests on PN 11.0.4 (7), as above.

## Sources

- [PN 11.0.4](https://www.riseonlineworld.com/en/patch-notes/11-0-4-patch-notes) and [its Turkish page](https://www.riseonlineworld.com/patch-notes/11-0-4-patch-notes); [PN 11.0.3](https://www.riseonlineworld.com/en/patch-notes/11-0-3-patch-notes); [PN 10.0.0](https://www.riseonlineworld.com/en/patch-notes/10-0-0-patch-note); [PN 5.0.1](https://www.riseonlineworld.com/en/patch-notes/5-01-patch-notes); [PN 4.3.0](https://www.riseonlineworld.com/en/patch-notes/4-3-0-patch-notes); the others by number in `docs/research/web/tables/sources.csv`. PN 3.1.2 is not listed there yet.
- [F 18698](https://forum.riseonlineworld.com/konular/inferno-temple.18698/) (Inferno guide, does not say when the score is read), [F 31140](https://forum.riseonlineworld.com/konular/chest-crystal-drop-list.31140/).
- Client: SDK dump of 2026-12-04 (`SavedPlayer`, `GiftSystem`, `MMOEventRoom`), the level export (`L_InfernoTemple`, `L_CrystalFortress`), the bytecode of `EventRoom_Bp`, the name table of `EventRoom_Bp_CFW`.

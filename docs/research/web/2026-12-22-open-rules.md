# Open game rules of Rise Online World: web research

Date of research: 2026-12-22. Live version that day: **17.0.0** (17 Dec 2026), servers Aarvad and Galantis (Galia and Mantis merged on 16 Jul 2026). All times are GMT+3.

This is evidence, not a decision. It answers or corrects open questions of the Phase 5 to 8 plans and rows of `docs/phase-3/guessed-values.md`.

## How to read it

| Mark | Meaning |
|---|---|
| **OFFICIAL** | Patch note, event page or shop text of the publisher, or a guide thread by the official team in its forum |
| **GUIDE** | The fan guide riserehberi.com. Its values are not in the repository (K220 (4)); they are in the local folder `docs/research/local/guide-tables/` |
| **PLAYER** | A single player's report in the forum |
| **CONTRADICTED** | Two sources disagree; both are given |
| **NOT FOUND** | Searched, no source |

Source keys:

- `PN x.y.z` = official patch note, `https://www.riseonlineworld.com/en/patch-notes/…`. Dates: 2.0.0 18 May 2022; 2.0.6 5 Jul 2022; 3.1.1 5 Oct 2022; 3.1.2 20 Oct 2022; 3.3.0 1 Dec 2022; 3.3.1 9 Dec 2022; 4.0.0 23 Dec 2022; 4.1.0 5 Jan 2023; 4.2.0 31 Jan 2023; 4.3.0 22 Feb 2023; 5.0.0 23 Mar 2023; 5.0.4 10 May 2023; 6.0.0 1 Jun 2023; 6.0.2 21 Jun 2023; 6.1.0 20 Jul 2023; 7.0.0 26 Sep 2023; 7.0.1 29 Sep 2023; 8.0.0 16 Nov 2023; 9.1.0 19 Mar 2024; 9.2.0 19 Apr 2024; 9.3.0 24 May 2024; 9.3.1 30 May 2024; 9.5.0 21 Aug 2024; 10.0.0 25 Dec 2024; 10.0.2 30 Dec 2024; 10.0.4 1 Mar 2025; 10.0.6 17 May 2025; 11.0.0 14 Aug 2025; 11.0.3 29 Oct 2025; 11.0.4 13 Nov 2025; 12.0.0 25 Dec 2025; 12.0.1 2 Jan 2026; 13.0.0 18 Jun 2026; 14.0.0 16 Jul 2026; 15.0.0 8 Aug 2026; 16.0.0 3 Nov 2026; 17.0.0 17 Dec 2026.
- `F <id>` = thread in the official forum, `https://forum.riseonlineworld.com/konular/<slug>.<id>/`.
- "local file" = a CSV of `docs/research/local/guide-tables/`, ignored by git, with the guide's rows (copy of 2026-12-07).
- `Shop` = official shop texts, `docs/research/shop`.

Limits: the forum's robots file closes `/attachments/`, so pictures inside PC guides were not opened. Some guides give their numbers only as pictures. Videos were not watched.

## 1. Battle Point purchase

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| **100 BP = 100,000 gold; 250 BP = 400,000 gold; 500 BP = 1,000,000 gold** | Official mobile forum, "How To Buy Battle Points", `/mobile/konular/rise-online-world-mobile-how-to-buy-battle-points.158/`, 23 Mar 2026 (screenshot of the purchase window) | OFFICIAL, but the picture is of the **mobile edition**; the PC price is not confirmed | BP purchase price |
| Only a character with exactly **0 BP** can buy | Same thread; PC guide F 7026, 20 Apr 2022 | OFFICIAL for both editions | same |
| Seller is the NPC "[Master] Rise" in Dorion, behind the blacksmith Vintair | Same two threads | OFFICIAL | same |

To close the PC gap: the PC price stands in the pictures of F 7026; a person can look at that page in a browser.

## 2. Party

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| Largest party: **8** | PN 2.0.0, 4.0.0, 10.0.0 | OFFICIAL | Phase 5 U9: confirmed |
| Clan dungeon: raid parties of up to 50 | F 17977, 1 Jun 2023 | OFFICIAL (2023) | Phase 7 clan boss |
| A party can hold both nations inside Crystal Fortress War | PN 11.0.2 (17 Sep 2025) | OFFICIAL | Phase 5 U9: "same nation" needs an exception inside events |
| Party **drop bonus = average** of all members' drop bonuses, on every map | PN 12.0.0 | OFFICIAL | guessed row "drop-percent party average": confirmed |
| Battle points and action points reach only members "within close range"; distance not given | PN 12.0.0 | OFFICIAL, no number | the 50 m guess stays guessed |
| Action points of a player kill (8) and of a group boss are divided by the member count | PN 11.0.3; F 31048, 25 Oct 2026 | OFFICIAL | Phase 7 action points |
| A party or player needs at least 5 % of the damage to receive the box | PN 7.0.1 | OFFICIAL | damage share for loot |
| Kills of party members count for Death Valley kill quests | PN 10.0.1 | OFFICIAL | Phase 5 party-quest gating |
| Experience per kill **falls** when members join (examples 31k to 21k, and 2,200 to 1,100) | Forum 2021, F 3823 and others | PLAYER, alpha, old | Phase 6 U2: fits a split by level; gives **no sign** of a +30 % bonus per member |
| Party, monster level and other factors together can raise experience; a guide gives a limit | local file `_original/2026-12-22-open-rules.md` | GUIDE | suggests that some party bonus exists |

**NOT FOUND:** experience bonus per member, exact split formula, level range, any distance in metres, how long a disconnected member keeps the place.

## 3. Quests

### Quest wheel

F 21027 (5 Jan 2025), PN 10.0.0. OFFICIAL.

- Main Menu (H) > Quest Wheel. Needs level 84 and a Craft, XP, Battle or Farm premium; not Elite.
- The spin accepts the quest by itself. Time limit: 4 hours for every quest (PN 10.0.0 still listed 1, 2 and 4 hours; changed soon after).
- Next spin: **24 hours** after a completed quest, **48 hours** after a failed one. No cost is named anywhere.
- Two lists, solo and party, about ten quests each. Examples: solo 25 player kills gives 1 Dorion Sigil; party 50 player kills gives 2. The full tables with rewards are in F 21027.
- Cannot run together with another player-kill quest. The reward needs a free slot and free weight.

### Repeatable quests

| Quest | Rule | Source | Certainty |
|---|---|---|---|
| Defeating Elite Monsters I and II | a guide gives a waiting time | local file `04-repeatable-quests.csv` | GUIDE, old |
| Death Valley repeatables | a guide gives a waiting time | same | GUIDE, old |
| Kaleb's Trial | again 22 hours after turn-in; the pass itself can be used every 24 hours | PN 7.0.0 | OFFICIAL; CONTRADICTED in part by the later noon reset of Kaleb (PN 8.0.0) |
| Kill quest for a Chest of Glory, level 84 | once every 24 hours, only between 19:00 and 02:00; again 9 hours after giving it up ("surrendering") | PN 6.0.0 | OFFICIAL, may have changed |
| Haddar and Hagard, level 60 to 75, 20 kills each | "repeatable and continuous", no wait; XP, BP, Craft or Farm premium only; NPC Baelkar | PN 10.0.6 | OFFICIAL |
| Nyra quest | every 14 days, needs 200,000 season points | PN 12.0.0 | OFFICIAL |

There is therefore **no single daily reset for quests**: each quest has its own waiting time. Touches Phase 5 daily and repeat rules, and U2 (Haddar and Hagard are live content on the official server).

All quests must be abandoned before a faction change (F 31136, 18 Nov 2026, OFFICIAL).

**NOT FOUND:** the limit of accepted quests; the chance of quest items from monsters or gathering nodes (Phase 5 U7 stays guessed); the price of a skill transfer (U6). F 31136 says only that skills do not carry over to the other faction, and that a skill once unlocked for a faction stays unlocked there.

## 4. Runes

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| **Success depends on the rune's quality: Common 60 %, Rare 70 %, Epic 80 %, Unique 90 %** | F 18117, 22 Jun 2023; repeated in the cost guides F 20119 (2 May 2024) and F 31118 (**4 Nov 2026**) | OFFICIAL, current | Phase 5 U8: use these; the data's 100 is not the official rule. No source names a 100 % rune |
| A failure never destroys the item | F 18117 | OFFICIAL | U8 |
| Gold cost to open a slot, by quality: 10M / 25M / 50M / 85M | F 31118 | OFFICIAL | Phase 5 rune costs |
| Gold cost to apply: 2M / 2M / 5M / 7M; to remove: the same | F 31118 | OFFICIAL | same |
| Battle premium: 15 % off rune costs | F 31118 | OFFICIAL | premium table |
| Tome of Genesis opens a slot (Scroll Merchant Shael); **Tome of Destruction** removes a rune (shop, 138 Rise Cash); Tome of Desire unlocks a locked slot | F 18117, F 31118 | OFFICIAL | Phase 5 R6 |
| A rune cannot be of higher quality than the item | F 18117 | OFFICIAL | rune check |
| At most 7 runes a character: one per armour piece, one per one-handed weapon or shield, two on a two-handed weapon | F 18117 | OFFICIAL (2023); the shoulder came later | rune slots |
| Bonus is random from a pool set by rune quality, item quality and item kind | F 18117; the random pick from a guide | Pool: OFFICIAL. Random pick: GUIDE. Weights: NOT FOUND | rune bonus choice |
| **No runes on jewelry** ("for now", 2023); nothing later allows it | F 18117 | OFFICIAL | runes on jewelry: refuse |
| Removed from the pool: Max Weight, Int Bonus, Curse Resistance, MP Bonus | PN 10.0.4 | OFFICIAL | bonus pool |
| Runes drop only from boxes and dungeon creatures | PN 8.0.0 | OFFICIAL | drops |
| Runebound Shoulder: 4 locked slots, own scrolls; the renewal scroll replaces all bonuses with random ones | PN 15.0.0 | OFFICIAL | later content |

## 5. Clan

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| Creation costs **1,000,000 gold** | text of the client's create button (`ClanSystem/ClanCreate`) | client text; a guide agrees | Phase 6 U3 |
| Creation level | not named in any source | **NOT FOUND** | Phase 6 U3: 30 stays guessed |
| Create window: name, application mode (Request, Join, Decline), description, required level, required BP | F 16732, 31 Jan 2023 | OFFICIAL | Phase 6 clan |
| Members: **30** at the start (PN 5.0.4), Main Hall adds up to 24, so **54** at hall level 12 (our sum) | F 31129, 12 Nov 2026 | OFFICIAL | Phase 6 U3: 30 confirmed, growth missing in the plan |
| Clan grade by hall level: 1-2 = 1, 3-4 = 2, 5-7 = 3, 8-9 = 4, 10-11 = 5, 12 = 6 | F 31129 | OFFICIAL | same |
| One allied clan; both leaders agree; same nation; not during castle war; after leaving, one week without a new ally | PN 12.0.0, 12.0.1 | OFFICIAL | Phase 6 U9 |
| Cape since PN 8.0.0, paid from donated BP and coins, look follows the clan grade | PN 8.0.0; F 31079, 31 Oct 2026 | OFFICIAL; price not found | cape |
| Clan symbol: 100,000,000 coins from the treasury, clan level 5 | PN 17.0.0 | OFFICIAL | cape and symbol |
| Clan Premium: 30 days, 10,000 clan Rise Cash; +20 % XP, +5 % gold, +5 BP; Clan Bank from level 3; all deposit, only leader and assistant withdraw | PN 17.0.0; F 31205, 16 Dec 2026 | OFFICIAL | clan bank |
| Leaving by choice returns no donations. Removing a member costs the clan: the member gets 50 % of their donations back | F 17977, 1 Jun 2023 | OFFICIAL (2023) | clan kick |

### Buildings: costs and times are public

F 31129 lists, for **each building and level**, the gold, BP, blueprints, materials, repair materials and minutes, separately for Aarvad and Galantis. This **contradicts the premise of Phase 6 U1** that costs and times cannot be had. It is a large table and is not copied here.

| Building | Effect, level 1 to 12 |
|---|---|
| Main Hall | members +1,+1,+1,+1,+2,+2,+2,+2,+3,+3,+3,+3 and clan grade |
| Treasury / Gold Mine | gold 1,2,3,4,5,6,7,8,10,12,15,18 % |
| Library / Sanctuary | XP, same steps |
| Armory | physical defence 4,8,12,16,20,25,30,35,42,50,60,72 |
| Tavern | HP 20,30,40,60,80,100,140,180,240,300,360,440 |
| Monastery / Totem | MP, twice the Tavern values |
| Altars of Magic, Courage, Agility | magic, strength, dexterity 1,2,3,4,6,8,10,12,15,18,21,24 |
| Hunter's Camp / Scout Camp | attack / defence against monsters, same steps in % |
| Mercenary Camp | BP per kill 1 to 5 (five levels) |
| Magic Tower / Shaman Hut | three resistances, 2 per level up to 24 |
| Warehouse | item slots 4,6,8 … 26 |
| Marketplace | discount 1 % a level (read up to level 9) |

Main Hall examples: level 1 costs 20,000 BP and 40,000 gold on Aarvad (6 s), 40,000 BP and 800,000 gold on Galantis (12 s); level 12 costs 16.2M BP and 80M gold (19,200 min), or 32.4M BP and 1.6B gold (38,400 min). From level 3 the hall needs Library and Treasury one level below it.

Leader and assistants build, upgrade, repair and activate bonuses. An activated bonus runs for a limited time and can be activated again after 24 hours (F 17974, 1 Jun 2023, OFFICIAL; duration not named).

### Clan dungeon

- 30 minutes inside, at least 8 people; the leader opens it, then members join (F 17977, 2023, OFFICIAL).
- F 17977 announces three entries a day (BP, gold, Rise Cash) but says one free entry a day until an update. PN 10.0.4: one clan dungeon per account. Later notes do not show the three-entry version. Best reading: **one a day**, as Phase 7 U2 has for the clan boss.
- Boss level = clan level (PN 9.1.0). The highest levels need clan action points: 10,000 for the top level (PN 11.0.3; moved from level 5 to 6 in PN 14.0.0).

### Taxes

Winner of the castle war: a share of the tax collected in Dorion. PN 10.0.6 names both "5%" and a weekly "3% tax share"; PN 10.0.0 says daily income. CONTRADICTED inside the official text. The king's share: see 9.

## 6. Auction house and stall

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| **Tax is 3 %** for sell and buy markets | PN 9.5.0 | OFFICIAL, latest text on it | Phase 6 U4 says 2 %: **contradicted** |
| Seller pays, out of the income | F 21245, 28 Feb 2025: 38,850,000 sold, 37,684,500 received, which is exactly 97 % | PLAYER, exact arithmetic, fits PN 9.5.0 | Phase 6 U4 option a: confirmed |
| Older rates: 3 % sale and 2 % withdrawal (PN 3.1.1); stall 2 %, withdrawal 3 % in the first 24 hours (PN 3.1.2); stall 2 %, auction 5 % (F 17024, Feb 2023) | as named | OFFICIAL / PLAYER, outdated | explains where "2 %" comes from |
| Sell orders: Elite 8, EXP, Battle and Farm 16, Craft 20; for no premium a guide gives a value | F 31075, **30 Oct 2026**; no premium: local file `09-market-rules.csv` | OFFICIAL / GUIDE | Phase 6 U5 |
| Complete: 15; a guide gives another value | Shop | OFFICIAL | Phase 6 U5: 15 stands |
| Buy orders: 16 with Craft, Battle, EXP or Farm; none with Elite | F 31075 | OFFICIAL | missing in the plan |
| A buy order takes the price as a deposit; a cancelled one returns it to the Inbox. Selling to a buy order needs no premium | F 20464, 16 Jul 2024 | OFFICIAL | buy orders |
| Bought goods, sold money and unsold goods go to the auction **Inbox**; the player presses Take | F 31075; PN 9.5.0 | OFFICIAL | where sold money goes: answered |
| Duration: 48 hours with Craft and Complete (Shop); 24 hours in general (PN 4.3.0) | as named | OFFICIAL | Phase 6 U6 option b: confirmed |
| Purchase only in Dorion, not on channel 10 | F 31075 | OFFICIAL | market rule |
| Search needs at least 4 letters | F 20464 | OFFICIAL | market search |
| Minimum level to sell 40 | PN 3.1.1 | OFFICIAL, old | market rule |
| **Stall spacing 3 metres** | PN 4.3.0 | OFFICIAL | guessed row "stall spacing 2 m": contradicted |
| Offline stall since PN 14.0.0: 24 hours with Craft, Battle, Farm or XP; 8 hours with Elite or no premium | PN 14.0.0 (a guide differs) | OFFICIAL | later content |
| One of the king's titles changes the auction tax | local file `03-king-titles.csv` | GUIDE | titles |

## 7. Dungeons and events

### Dungeon entries

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| Entries reset at **12:00** | PN 3.3.1; Kaleb PN 8.0.0. A 24-hours-per-entry rule (PN 5.0.0) was taken back | OFFICIAL | Phase 7 U2: reset hour |
| **Land of Despair 2 a day** (PN 2.0.0); **Darkness Cavern 1** (PN 4.3.0); **Dragon's Lair 1** (PN 2.0.0); Kaleb once in 24 hours (PN 7.0.0) | as named; Svaland: local file `07-dungeons.csv` | OFFICIAL, Svaland GUIDE | Phase 7 U2 "2 per dungeon": contradicted |
| Arachne's Den and Abandoner's Cave: no limit, each entry needs a key (15M / 10M coins) | PN 11.0.0 | OFFICIAL | same |
| The entry is spent when the dungeon map is reached | PN 2.0.8 (22 Jul 2022) | OFFICIAL | entry accounting |
| Without a premium the entries do not renew | PN 7.0.0 | OFFICIAL | same |
| Counted per account, not per character, across the servers | official Q&A of Jan 2024 (a guide says per server) | OFFICIAL | same |
| Group dungeons start at 8 players | PN 4.0.0 | OFFICIAL | Phase 7 U4 |

Entry levels: Land of Despair 55/60/65/70, Dragon's Lair 63/65/68/70 (PN 2.0.0, OFFICIAL). For the levels of the other dungeons and the time inside a guide gives values (local file `07-dungeons.csv`).

### Calendar

Official events page (`https://www.riseonlineworld.com/en/events`, read 2026-12-22), OFFICIAL unless noted. Touches Phase 7 U1.

| Event | Time |
|---|---|
| Crystal Fortress War | daily 14:00, 20:00, 02:00 |
| Blood Valley | Wed, Fri, Sun 22:00 |
| Inferno Temple | daily 08:00, 20:30 |
| Deathmatch | daily 11:00, 17:00, 03:00 |
| Mount Race | daily 10:00, 15:00, 18:00, 03:00 |
| Lucky Draw | daily 14:00, 19:00, 21:00, 01:00 |
| **Castle Defence War** | **every two weeks, Saturday 21:30** |
| Titan's Arena | every two weeks, Saturday 21:30; suspended since PN 13.0.0 |
| Sevenfold | Tue 22:00 (PN 16.0.0); Sun 00:00, right after Global Death Valley (F 21636, 14 Aug 2025). A guide gives other hours (local file `06-event-calendar.csv`) |
| World bosses | Thalgor Wed 22:00, Sat 23:00 (a player's text at forum.turkmmo.com, Nov 2026), Wed to Sat 22:00 (PN 13.0.0); Thunderbreath in the windows 09-10, 17-18, 23-24 (PN 10.0.6, OFFICIAL, may have changed) |

### Rules by event

- **Crystal Fortress War** (OFFICIAL): 30 minutes (PN 2.0.4). First to 100 points (events page, PN 2.0.4) or 50 (PN 2.0.9): CONTRADICTED. Crystal of Balance 5, only for the team that is level or behind; Crystal of Chaos 15 (PN 2.0.4). The losing team gets a reward only with at least half the winner's score (PN 3.0.0). Rewards by level: PN 5.0.1. For the team size and the points of a kill a guide gives values (local file `06-event-rules.csv`).
- **Blood Valley** (OFFICIAL): level 70 (PN 3.1.1), 10,000 BP and target 1500 (PN 2.0.9), 20 minutes (PN 14.0.0). A reward needs presence at the end (PN 3.0.0) and at least 5 % of the best member's points (PN 5.0.0). AFK players are removed (PN 3.0.0). For the size of a side and the points of kills and monuments a guide gives values (local file `06-event-rules.csv`).
- **Inferno** (F 18698, OFFICIAL, edited after first post): 40 minutes; level 84; gear score 3000; premium, not Elite. Party of 2 Rogue, 2 Priest, 2 Mage, 2 Warrior, at least 1 Priest and 1 Mage. Doors open every 10 minutes. First to **50** kill points wins; a guide gives another target. The boss is worth 100, so its last hit wins.
- **Leaving:** Inferno, 2 exits bar the player from the next 3 Inferno events (F 18698). General rule of PN 4.2.0: 2 exits within a week, barred from 3 events. Deathmatch has no penalty. OFFICIAL. Phase 7 U4 (30 minutes) differs: the official ban **counts events, not minutes**.
- **Surrender** (PN 14.0.0, OFFICIAL): only Crystal Fortress War and Inferno; ends the event when **more than half** of the team agrees. Answers RE row 7-12.
- **Deathmatch** (PN 9.3.0, OFFICIAL): 50 players, 15 minutes, 1 minute of preparation; order by kills, then deaths; top 10 rewarded; level 84 since PN 9.5.0.
- **Mount Race:** the first three get a Royal Chest (F 31140, OFFICIAL). For the lower places and the race skills a guide gives values (local files `06-event-rewards.csv`, `06-event-rules.csv`).
- **Sevenfold** (OFFICIAL): 120 minutes (PN 11.0.0). The clan that breaks the Monument of Order enters first, for 5 minutes; then its nation for 5 minutes; from minute 10 everybody (PN 15.0.0). Older: the other nation after 30 minutes (PN 11.0.0); the first nation at minute 25 (F 21636).
- **Castle Defence War** (F 20959, PN 10.0.0, OFFICIAL): 60 minutes including 10 minutes of preparation; no entry without a clan; names and chat hidden; first 15 clans of the common ranking. First form: the clan that destroyed the crystal last wins. Since PN 12.0.1 the holder must keep it for 30 minutes and a capture restarts that clock. Prize: tax share. Touches Phase 7 U12 and 7-18: every two weeks, not weekly.
- **Duel:** three kinds exist: 1v1, party, clan (PN 3.3.0, OFFICIAL). Live since PN 2.0.6. Anywhere except nation-war maps such as Death Valley (alpha text). A stake of Roco Token or game money was announced before release. An **item stake was NOT FOUND**; Phase 7 U5 has only the client as evidence for it.

**NOT FOUND:** what happens to a reward when the bag is full (U3; only the quest wheel says that space is required); fewest players for a team event other than dungeons.

## 8. Daily systems

**Sign-in: 28 days.** The official list of 23 Mar 2023 (F 17260, OFFICIAL) has exactly 28 rewards, not tradable, deleted after 30 days if unused. Phase 7 U7's 28 days is confirmed; its rewards differ (no chests in this list):

1 Experience Increase Scroll x2 · 2 Mega HP Potion x500 · 3 Mega MP Potion x500 · 4 Movement Speed Scroll x5 · 5 250 DEF Scroll x5 · 6 1500 HP Scroll x5 · 7 Magic Puppet (7 h) · 8 dance, 30 days · 9 pet, 3 days · 10 mount, 3 days · 11 Matta, 3 days · 12 Mega HP x500 · 13 Mega MP x500 · 14 Magic Puppet (7 h) · 15 Repair Hammer x10 · 16 Movement Speed Scroll x5 · 17 cape, 3 days · 18 wings, 1 day · 19 pet, 3 days · 20 mount, 3 days · 21 Regalia, 3 days · 22 Reset Scroll · 23 Mega HP x1000 · 24 Mega MP x1000 · 25 Attack Scroll x5 · 26 300 DEF Scroll x5 · 27 2500 HP Scroll x5 · 28 Heroism Scroll x5

The list was renewed on 12 Jun 2024; the new one is only a picture. The cycle is restarted by hand in patches (9.3.1, 10.0.0, 12.0.1). Per account or character, and the hour of the day change: NOT FOUND.

**Bingo** (official event page of Dec 2022; F 31189; PN 12.0.0; live again in PN 17.0.0). New Year event only. **The coupon source is the Snowman**: numbers drop at 10 %, 20 % with Farm premium, not tradable (PN 12.0.0). One card per account with three rows; each row gives scrolls; the full card opens the purchase of a 30-day Regalia for 100M coins. Answers Phase 7 U9.

**Spin board.** Coin spin: 5,000,000 / 50,000,000 / 500,000,000 coins for 1 / 10 / 100 spins, level 80 (F 20152, 10 May 2024, OFFICIAL). Daily limit 20 (PN 9.3.1); later at most 5 purchases of 10 (PN 11.0.4). The shop still sells 1 and 10 keys at the same price. Twelve rewards are named in PN 11.0.4, the full list is a guide's (local file `08-spin-rewards.csv`); chances NOT FOUND. Touches Phase 7 U8.

**Lucky draw** (F 14797, 23 Sep 2022; F 17419, 6 Apr 2023; calendar). Four draws a day. **Price, prizes, duration and limits differ per draw**: seen 10,000 gold, and 100,000 gold plus an item; a guide has two more examples (local file `08-daily-rules.csv`). 10 seconds between two tickets; up to 2 tickets and 10,000 participants in the 2022 example, a guide gives another ticket limit; prizes are collected in the auction house history. Phase 7 U10: 100,000 gold is a real example, but it must be configurable per draw.

## 9. Ranking and titles

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| Season points and action points reset **monthly, by a maintenance in the first days of the month**, not at a fixed hour | PN 11.0.3 ("first week of every month"), 10.0.2 (30 Dec), 12.0.1 (2 Jan). Event threads run 1st to 1st, but also 3 Nov to 1 Dec 2025 | OFFICIAL | Phase 6 U8, Phase 7 U13: month confirmed, "1st at 01:00" is our choice |
| A second, overall ranking runs next to the monthly one | F 30888, 1 Jul 2026 | OFFICIAL | Phase 7 7-20 |
| Season ranks: 1 Legend, 2-3 Champion, 4-10 Epic, 11-20 Master, 21-50 Rookie | F 21724, 7 Oct 2025; F 20472, 6 Sep 2024 | OFFICIAL | same |
| Bonus table for the five ranks and the first five clans | F 31069, 28 Oct 2026 | OFFICIAL | values are there to import. Example Legend: HP +100, MP +200, defence +20, attack +2 %, gold +20 %, all stats +5 |
| **The king is elected**, one per nation | PN 7.0.0 | OFFICIAL | Phase 7 U14 "most battle points": **contradicted** |
| Conditions for a candidate; a guide gives values | local file `03-king-election-rules.csv` | GUIDE | same |
| Voter: level 80 (PN 9.3.1), a premium but Elite (Shop); for battle points and season points a guide gives values | as named; local file `03-king-election-rules.csv` | OFFICIAL / GUIDE | same |
| Cycle of 15 days: 1 day for candidates, 1 day "for counting votes", 13 days of reign | PN 7.0.0 | OFFICIAL (a guide adds a counting time, local file) | same |
| The king's treasury from taxes: 1,000,000,000 gold a reign | PN 7.0.0 | OFFICIAL (2023) | taxes |
| **The king gives the titles**, not a GM | a guide | GUIDE | Phase 7 U14, 7-21 |
| Kings can start bonus events for exp, gold, BP, gathering and crafting | PN 8.0.0 | OFFICIAL | king functions |

For the titles, their conditions and their bonuses a guide gives values (local file `03-king-titles.csv`); no official text was found.

## 10. ROW Assistant and monster values

| Finding | Source | Certainty |
|---|---|---|
| Free time is added every day at **22:00**; the drop limit resets at the same hour | PN 9.2.0 | OFFICIAL |
| After **10 hours** a day no gold or drops. If the top damager of a party is over the limit, the whole party gets nothing | PN 9.2.0; F 14051 (guide, updated later) | OFFICIAL |
| Magic Puppet up to 18 hours and Power Up up to 6 hours a day, 24 in all | F 14051. PN 5.0.0 had 15 + 6 + 1 or 2 hours | OFFICIAL, current |
| Premium only, not Elite; not on channel 1 | PN 14.0.0; F 14051 | OFFICIAL |
| Free hours per day by premium: exact figures | 1 or 2 hours in PN 5.0.0; today's value NOT FOUND | open |
| Range 45 m | PN 4.3.0 | OFFICIAL, old |

**Monster stats and drop rates of Death Valley, Haddar and Hagard: no trustworthy table found.** The guide has drop lists without chances and monster levels without stats. Single official values: Gor'Khan and Frosthorn 640,000 HP, Thunderbreath 937,772 HP (PN 4.3.0 and 4.3.1, 2023; changed again in 10.0.0). Death Valley boss respawn: random 1 to 4 hours (PN 6.1.0). Phase 5 U1 and U2 and Phase 7 U6 keep their guessed stats.

## 11. Pets and job change

| Finding | Source | Certainty | Touches |
|---|---|---|---|
| **A pet collects boxes "within 25m"** | Shop pet text | OFFICIAL | guessed row pet reach 4500 cm (K202): **contradicted** |
| Magical Looter: 20 m, 30 days, worn, works in PvP zones too | Shop | OFFICIAL | guessed row 20 m: confirmed |
| A pet is registered by a right click on its item; the item is consumed; it then stands in the P window and is called from there or from the skill bar | Shop; F 7700 and F 6313 (2022) | OFFICIAL / PLAYER | pet appearance |
| Loot filters for owners of a pet or Magical Looter | PN 15.0.0 | OFFICIAL | later content |
| **Job change is not available** as far as any source shows. The NPC lists the option, players asked for it in 2022 and 2023, no patch note ever opens it | F 13011, F 17482; all collected patch notes up to 17.0.0 | absence of evidence, consistent | job change: keep refused |
| Waiting time for a job change | - | NOT FOUND | same |
| Faction change exists: scroll 2,400 Rise Cash, used at [Master] Rise in Dorion; equipment off, no character in a clan, no active quests, all characters in Dorion | F 31136, 18 Nov 2026 | OFFICIAL | faction change |

**NOT FOUND:** how a pet spawns, follows or how fast it collects.

## What contradicts the plans

| Plan place | Plan says | Sources say |
|---|---|---|
| Phase 6 U4 | 2 % market tax | 3 %, the seller pays |
| Phase 7 U14 | king = most BP; GM gives the titles | king elected per nation, 15-day cycle; a guide says the king gives the titles |
| Phase 7 U2 | 2 entries per dungeon | Land of Despair 2, Darkness Cavern, Dragon's Lair and Kaleb 1, key dungeons unlimited; reset 12:00; per account |
| Phase 7 U4 | leave ban of 30 minutes | 2 exits, then barred from the next 3 events |
| Phase 7 U12 | weekly as an option | every two weeks, Saturday 21:30 |
| Phase 7 U9 | bingo coupons have no source | Snowmen drop them, 10 % or 20 % |
| Phase 7 U10 | fixed 100,000 gold | price differs per draw, four draws a day |
| Phase 7 U7 | chest every 7th day | 28 days is right; the official list is known and has no chests |
| Phase 6 U1 | building costs unknown | full official table in F 31129 |
| Phase 6 U3 | 30 members | 30 at the start, up to 54 |
| Phase 6 U5 | 8 / 8 / 15 | right, but EXP, Battle and Farm 16, Craft 20, and 16 buy orders are missing |
| Guessed: stall spacing | 2 m | 3 m |
| Guessed: pet reach (K202) | 45 m | 25 m |

Confirmed as planned: rune rates from the client (Phase 5 U8), party of 8 (U9), order time (Phase 6 U6), seller pays (U4 a), averaged party drop bonus.

## Still open after this search

Party experience bonus, level range and distance; limit of accepted quests; quest item chances; clan creation level; cape price; PC price of battle points; item stake in duels; hour of the monthly reset; free ROW Assistant hours by premium; pet movement; monster stats and drop chances of Death Valley, Haddar and Hagard.

## Corrections after the full tables (2026-12-22)

The complete values are in [tables/](tables/README.md). Where this page and the tables differ, the tables hold.

- **ROW Assistant:** a guide says what became of the free hours by premium in 14.0.0 (local file `10-row-assistant.csv`). The client's premium table, which says 0 for every premium, agrees.
- **Sevenfold:** Tuesday 22:00 by PN 16.0.0. The enemy nation enters after 10 minutes (PN 15.0.0), not 30.
- **King titles:** corrected in the local file `03-king-titles.csv`.
- **Crystal Fortress War:** the target of 50 points is official too (PN 2.0.9, 2022); the events page says 100.
- **Spin board:** the limit was 30 a day in PN 10.0.4.
- **Haddar and Hagard repeatables** also include the Undead King, 5,000,000 experience.
- **Experience table:** the official thread (F 31071) differs from `content.level_exp` in levels 62, 63 and 67, where it repeats the row before (probably a slip).

riserehberi.com closes its site to automated readers by name: it is never fetched again. Its rows come from the copy of 2026-12-07 and stay outside the repository (K220 (4)).

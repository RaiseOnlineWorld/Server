# Public value tables of Rise Online World

Complete copies of the value tables found on public pages, for a later import. Official and player pages were read on **2026-12-22**, live version 17.0.0. Rows of the fan guide riserehberi.com are not here: they stay outside the repository, in `docs/research/local/guide-tables/`, under the same file names (K220 (4)). The findings and the comparison with the plans are in [../2026-12-22-open-rules.md](../2026-12-22-open-rules.md).

CSV: UTF-8, comma, one header line, plain integers without separators (a few chances are the exception), the unit in the header or in a `unit` column. An empty cell means the page does not say. `source` is a key of [sources.csv](sources.csv), which holds title, address, page date, version, certainty and read date.

Certainty: OFFICIAL (publisher), PLAYER (one player), CONTRADICTED (disagrees with the row beside it).

## Tables

Tables that were not asked for but are complete come first.

| Topic | Files and rows |
|---|---|
| [Other complete tables](11-other-tables.md) | [exp-table](11-exp-table.csv) 85, [chest-contents](11-chest-contents.csv) 225, [chest-sources](11-chest-sources.csv) 13, [action-point-earnings](11-action-point-earnings.csv) 22, [action-point-shop](11-action-point-shop.csv) 52, [coin-shop](11-coin-shop.csv) 29 |
| [Clan buildings](01-clan-buildings.md) | [clan-buildings](01-clan-buildings.csv) 346, [clan-building-materials](01-clan-building-materials.csv) 2528 |
| [Clan: premium, bank, symbol, cape, dungeon](02-clan.md) | [clan-rules](02-clan-rules.csv) 36 |
| [Ranking bonuses and king](03-ranking-and-king.md) | [ranking-bonuses](03-ranking-bonuses.csv) 57, [king-election-rules](03-king-election-rules.csv) 6 |
| [Quest wheel and repeatable quests](04-quests.md) | [quest-wheel](04-quest-wheel.csv) 20, [repeatable-quests](04-repeatable-quests.csv) 24, [haddar-hagard-kill-counts](04-haddar-hagard-kill-counts.csv) 23, [death-valley-quests](04-death-valley-quests.csv) 30 |
| [Runes](05-runes.md) | [rune-costs](05-rune-costs.csv) 4, [rune-rules](05-rune-rules.csv) 12, [shoulder-rune-pool](05-shoulder-rune-pool.csv) 20 |
| [Events](06-events.md) | [event-calendar](06-event-calendar.csv) 28, [event-rules](06-event-rules.csv) 45, [event-rewards](06-event-rewards.csv) 39 |
| [Dungeons](07-dungeons.md) | [dungeons](07-dungeons.csv) 12, [dungeon-rules](07-dungeon-rules.csv) 4, [key-dungeon-drops](07-key-dungeon-drops.csv) 24 |
| [Daily systems and New Year](08-daily.md) | [sign-in-rewards](08-sign-in-rewards.csv) 28, [spin-rewards](08-spin-rewards.csv) 12, [daily-rules](08-daily-rules.csv) 16, [new-year-drops](08-new-year-drops.csv) 8, [narungard-boss-xp](08-narungard-boss-xp.csv) 7 |
| [Market and premium](09-market-and-premium.md) | [market-rules](09-market-rules.csv) 21, [premium-benefits](09-premium-benefits.csv) 118 |
| [ROW Assistant](10-row-assistant.md) | [row-assistant](10-row-assistant.csv) 12 |
| [Patch 17.0.0: New Year 2027, clan shop](12-patch-17.md) | [new-year-2027-drops](12-new-year-2027-drops.csv) 21, [snowman-exchange-2027](12-snowman-exchange-2027.csv) 10, [xmas-cosmetic-durations](12-xmas-cosmetic-durations.csv) 5, [xmas-pvp-prizes](12-xmas-pvp-prizes.csv) 10, [clan-shop](12-clan-shop.csv) 10 |
| [Chest reward chances](../2026-12-22-chest-chances.md) | [chest-chances](13-chest-chances.csv) 30; its `link` column holds the address itself |

## Picture only

These values exist only inside pictures. The forum closes its picture folder to robots, so they were not opened; a person can read them in a browser.

| Values | Page |
|---|---|
| Bonus pools of Common, Rare, Epic and Unique runes | <https://forum.riseonlineworld.com/konular/rune-unlock-and-removal-costs.31118/> |
| Same, older edition | <https://forum.riseonlineworld.com/konular/rise-online-world-early-access-runes.18117/> |
| Level 80 to 84 kill and XP quests (the numbers in `04-death-valley-quests.csv` come from a player guide) | <https://forum.riseonlineworld.com/konular/yeni-80-84-seviye-kill-xp-gorevleri.20454/> |
| Kill count of the Dorion Sigil weapon quest | <https://forum.riseonlineworld.com/konular/yeni-kill-gorevi-silah-gorevi-new-kill-mission-weapon-mission.20469/> |
| Clan cape designs by grade, English | <https://forum.riseonlineworld.com/konular/rise-online-world-clan-cloaks.31079/> |
| Clan cape designs by grade, Turkish | <https://forum.riseonlineworld.com/konular/rise-online-world-clan-pelerinleri.31076/> |
| Battle Point prices on PC | F 7026, <https://forum.riseonlineworld.com/konular/battle-points-nasil-alinir.7026/> |
| Sign-in rewards since 12 Jun 2024 | <https://www.riseonlineworld.com/announcements/gunluk-giris-odulleri-yenilendi> |

## The fan guide

The site shuts out automated readers by name and is never fetched again. Its rows come from a copy of 2026-12-07 and stay local. `tools/guide-rows/check.py` finds such rows in tracked files, and numbers in `.rs`, `.sql` and `.toml` code beside a citation of the guide (tests: `test_check.py` beside it).

## Seen, not copied

- Set bonuses (normal, Enhanced, Radiant, accessories), monster and boss drop lists without chances: only in the local copy of the fan guide.
- Shop goods for Rise Cash: in the local shop copy.
- Item values inside patch notes (new sets, belts, Nyra levels): spread over many notes, not a table.

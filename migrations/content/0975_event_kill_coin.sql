-- Phase 11 events, work package D (docs/research/guide/events-2026-12-29.md sections 4 and 9.2 WP-D): the
-- Kill Coin of the lucky draw (K409 (10)'s registration window is content 0965). The table is the approved
-- content.mechanic_setting (K133); no column changes. Keys, units and ranges: EventSettingKey
-- (crates/ro-content/src/mechanic/event.rs), whose seed values a test compares with the loaded rows.

-- The Kill Coin (PN 10.0.6, 17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes):
-- a material for the lucky draw, got by killing the other nation in Death Valley, one per kill, only while a lucky
-- draw is active; in a party only near the party members; not tradeable. The item is the client's "Kill coin"
-- (ITEMEXT_22 508210007, the item the recorded 21:00 draw asks 50 of).
INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('EventKillCoinItem', 508210007, 'count', 'verified', 'client item 508210007 "Kill coin" (ITEMEXT_22, build 17.0.1); the recorded 21:00 lucky draw asks 50 of it (clan socket record of December 2026)', 'The Kill Coin of the lucky draw: the item a kill of the enemy nation gives while a draw sells tickets; 0 = none'),
    ('EventKillCoinZone', 6000, 'count', 'verified', 'PN 10.0.6 (17 May 2025): kills on the Death Valley map; Death Valley is zone 6000', 'The zone whose kills give the Kill Coin'),
    ('EventKillCoinsPerKill', 1, 'count', 'verified', 'PN 10.0.6 (17 May 2025): each kill drops 1 Kill Coin', 'Kill Coins of one kill for each taker');

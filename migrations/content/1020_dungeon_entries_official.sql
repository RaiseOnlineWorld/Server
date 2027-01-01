-- Phase 11 forum work package WP-5.1 (K411 (19) and its last sentence): the dungeon entries and the end of a finished
-- dungeon as the official guides state them (forum research docs/research/guide/forum-2026-12-29.md).
--
-- 1. Land of Despair (solo_dungeon, zone 15000): two entries a day (official guides F 16724, 2023-01-31, and
--    F 16764, 2023-02-03; the user chose 2, K411 (19)); before, one was our own default.
-- 2. Svaland: one entry a day, now with its source (official guide F 18262, 2023-07-25); the value stays.
-- 3. Kaleb's Dungeon: an entry needs and uses the Kaleb Dungeon Pass (Group), item 509110002, the reward of the
--    repeatable Death Valley quest Kaleb's Trial (official guides F 18270, 2023-07-26, and F 3398; client quest
--    DungeonKaleb). No merchant sells it. The dungeon itself stays closed (DungeonRules::of).
-- 4. EventDungeonLingerMs 120000 -> 30000: after the boss the players are sent to town within 30 s (F 16764). The room
--    still waits for a player without a connection (LATE_GRACE, K226 (3)).

UPDATE content.event_definition SET
    configuration = configuration || '{"entry": {"daily": 2}}'::jsonb,
    row_basis = row_basis || '; settings (Phase 11, K411 (19)): two entries a day, official guides F 16724 (2023-01-31) and F 16764 (2023-02-03)'
WHERE code = 'solo_dungeon';

UPDATE content.event_definition SET
    row_basis = row_basis || '; settings (Phase 11): one entry a day is official, guide F 18262 (2023-07-25)'
WHERE code = 'svaland_dungeon';

UPDATE content.event_definition SET
    configuration = configuration || '{"entry": {"key": {"item_id": 509110002}}}'::jsonb,
    row_basis = row_basis || '; settings (Phase 11): an entry uses the Kaleb Dungeon Pass (Group) 509110002 from the quest Kaleb''s Trial, official guides F 18270 (2023-07-26) and F 3398; no merchant sells it'
WHERE code = 'kaleb_dungeon';

UPDATE content.mechanic_setting SET
    value = 30000,
    status = 'verified',
    source = 'official guide F 16764 (2023-02-03): the character is sent to town within 30 s of the boss; K411',
    note = 'How long the players stay in a finished dungeon before they go to town; the room waits longer for a player without a connection (LATE_GRACE, K226 (3))'
WHERE setting_key = 'EventDungeonLingerMs';

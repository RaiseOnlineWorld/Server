-- Phase 7: the official chances of the New Year monsters (patch 17.0.0, forum topics 31191 and 31190;
-- docs/data/new-year-event.md). Data only. Nothing places these monsters yet.
--
-- Slots and items are those of the client's lists. With the Farm premium each chance is twice as high, which our
-- premium does by its own drop percent.
-- * 62002 Snowman: the Candy Cane of slot 3 is not in the official list, which names every drop: 0 (guessed).
-- * 62018 and 62020 Ayaz Ata, and 62001 Santa Claus with the same list (guessed for 62001). Slot 2, one of three
--   scrolls, is not in the official list although the client's window shows it: it keeps its value.
--
-- Only the untouched placeholder of K172 is changed; a value an operator entered stays. A database that is
-- copied later gets the same from `ro-import copy-drops` (tools/ro-import/src/drops/seed.rs).
UPDATE content.monster_drop_slot AS s
SET drop_rate = v.drop_rate
FROM (VALUES
    (62002, 1, 650005220, NULL, 5000), -- Snowball
    (62002, 2, 650005220, NULL, 2000), -- a second Snowball
    (62002, 3, 810470000, NULL, 0),    -- Candy Cane
    (62002, 4, 650012040, NULL, 100),  -- Charcoal
    (62002, 5, 650005040, NULL, 50),   -- Carrot
    (62002, 6, 650008270, NULL, 100),  -- Branch
    (62002, 7, 800653000, NULL, 1000), -- Bingo Chips
    (62018, 1, 385155000, NULL, 5000), -- Present
    (62018, 3, NULL, 304, 1500),       -- Xmas Costume Body Box
    (62018, 4, NULL, 303, 1500),       -- Xmas Cloak Box
    (62018, 5, NULL, 301, 1500),       -- Xmas Costume Helmet Box
    (62018, 6, NULL, 302, 2000),       -- Xmas Wing Box
    (62018, 7, NULL, 305, 1250)        -- Candy Cane
) AS v (drop_table_id, slot_number, item_id, drop_group_id, drop_rate)
WHERE (s.drop_table_id = v.drop_table_id OR (v.drop_table_id = 62018 AND s.drop_table_id IN (62001, 62020)))
  AND s.slot_number = v.slot_number
  AND s.item_id IS NOT DISTINCT FROM v.item_id
  AND s.drop_group_id IS NOT DISTINCT FROM v.drop_group_id
  AND s.drop_rate = 5000;

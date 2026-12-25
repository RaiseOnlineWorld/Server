-- Phase 5 (K236 (1)): the four mini bosses of Death Valley drop the Skill Book at the official 15 % (patch
-- notes 9.0.4). Only the untouched placeholder of K172 is changed; a value an operator entered stays. A
-- database that is copied later gets 1,500 from `ro-import copy-drops` (tools/ro-import/src/drops/seed.rs).
UPDATE content.monster_drop_slot
SET drop_rate = 1500
WHERE drop_table_id IN (62010, 62011, 62012, 62013)
  AND slot_number = 1
  AND item_id = 389044000
  AND drop_rate = 5000;

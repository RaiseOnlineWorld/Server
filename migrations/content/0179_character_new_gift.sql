-- Phase 4 (K284, 2026-12-23): the gift of a new character. Every new character gets once, at its creation,
-- 10,000 gold and the lowest weapons of its class, no armour. Design: docs/data/tables/character_new_value.md,
-- docs/data/tables/character_new_item.md (section "K284 rows").
--
-- Status guessed: the official game gives a gift (the user, K284), but no recording of a new character shows
-- the official set; the item numbers are chosen from the item data of client 17.0.0 (data/builds/2026-12-17):
-- per weapon kind the "(+1)" row of the common (ItemClass 1) family with the lowest stat requirement that is
-- not a one-off quest, event or test item. Every chosen item has ReqLevel 0, Race 0 and the class's ClassType
-- or 0, and exists in build 2026-12-04 as well.
--
-- The items go to the inventory (container 2), not into the equipment: K284 says "given", not "worn".
-- duration NULL = the item's full durability; item_flag 0; never expires.
-- An operator's own value stays: gold only where the seed's 0 is still there, items only into free slots.

UPDATE content.character_new_value SET gold = 10000 WHERE gold = 0;

INSERT INTO content.character_new_item (nation, character_class, container, slot_number, item_id, amount)
SELECT n.nation, g.character_class, 2, g.slot_number, g.item_id, 1
FROM generate_series(1, 2) AS n(nation),
    (VALUES
        -- 0 warrior: Training Sword (+1), Small Shield (+1)
        (0, 0, 120110041),
        (0, 1, 170110501),
        -- 1 rogue: Training Bow (+1), two Basic Knife (+1)
        (1, 0, 160100041),
        (1, 1, 110010041),
        (1, 2, 110010041),
        -- 2 mage: Wooden Rod (+1) of lightning, of fire, of ice
        (2, 0, 180310041),
        (2, 1, 180310501),
        (2, 2, 180310511),
        -- 3 priest: Cyclops Mace (+1), Small Shield (+1)
        (3, 0, 140450041),
        (3, 1, 170110501)
    ) AS g(character_class, slot_number, item_id)
ON CONFLICT (nation, character_class, container, slot_number) DO NOTHING;

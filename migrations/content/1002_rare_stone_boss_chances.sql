-- Forum work package WP-1.7 (K411 (6), user 2026-12-29): the rare-stone boss chances of the official forum
-- (F 17981 / F 17980, 2023-06-01, the boss table and the tier image) go in now as research values with their
-- source. Hand-written. The register holds the same rows: data/official-values/research-stone-slots.csv and
-- research-stone-weights.csv; design and mapping: docs/phase-11/rare-stone-boss-chances.md.
--
-- The client's display lists (builds 2026-12-04, 2026-12-17 and 2026-12-23) name no stone group and no stone for
-- any boss, so the copy (ro-import copy-drops) gives no boss a stone slot, and decided-chances.csv cannot name one
-- (tools/capture-content takes only slots of the client lists). The groups exist: the copy writes every pool of
-- RATE_INFO_MONSTER_POOL, and the pools 15001 (S+A), 15002 (A), 15003 (B), 15004 (C) and 15005 (D) hold exactly
-- the stones of the forum's tier groups. So this migration adds one slot per boss of the forum table that has a
-- list, naming its tier group with the forum's chance, and gives the five tier groups their shares as weights.
--
-- - Slot 12, the last position (monster_drop_slot.md section 3): no list of the three builds is longer than 10
--   rows, so the copy never numbers a client row there, and a list a patch makes longer keeps its own positions.
--   The position is a server choice (guessed); the order of a boss's slots changes no chance.
-- - Status guessed, verified_on NULL (K239: research is no recording): the tables are from 2023, older than the
--   client's lists, which no longer name these groups for the bosses; a recording replaces them (K238).
-- - Only in a database the copy filled: the boss's own drop table row (K143) and the group must exist. On a new
--   database the migrations run before the copy, so this migration writes nothing there, and the copy cannot
--   start these slots yet (docs/phase-11/rare-stone-boss-chances.md, open point 1).
-- - A slot 12 that holds anything else (an operator's row) is left as it is, with a WARNING.
-- - Weights only for a group whose every member still holds the copy's placeholder or already the share, so a
--   group in which an operator changed a weight is left as it is, with a WARNING. Group 15001 (S+A): the forum
--   gives each stone's share inside S and inside A, not the split between the tiers; K412 (4) splits a draw
--   evenly (guessed): the three S stones weigh 5,000 together (1,667, 1,667, 1,666, the first ones one cell more
--   as the copy fills its placeholder), the five A stones 1,000 each.
-- - Extended in place on 2026-12-30 for K412 (4) (the weights of group 15001): content 1002 had not been applied
--   on any database yet (not on main, not in a batch).
-- - Not mapped: the rows of the table whose boss the client 17.0.1 neither places on that map nor gives a list
--   (Hagard's Lizard Dragon, Centaur Chieftain, Cobra King and Bloodspiller, B 3 %; Narungard's Spider Queen,
--   B 4 %; the kingdoms' Wyvern, C 3 %).

CREATE TEMPORARY TABLE research_stone_slot (
    drop_table_id integer, slot_number smallint, drop_group_id integer, tier text, chance integer,
    value_status text, value_basis text
) ON COMMIT DROP;
INSERT INTO research_stone_slot VALUES
    (20007, 12, 15003, 'B', 400, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Wyvern (Death Valley)
    (20008, 12, 15005, 'D', 400, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Razorclaw (Death Valley)
    (20012, 12, 15002, 'A', 500, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Frosthorn (Death Valley; Monument of Fate)
    (20013, 12, 15002, 'A', 500, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Gor'Khan (Death Valley; Monument of Fate)
    (20101, 12, 15002, 'A', 720, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Centaur Chieftain (Death Valley)
    (20102, 12, 15002, 'A', 640, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Lizard Dragon (Death Valley)
    (20103, 12, 15002, 'A', 560, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Cobra King (Death Valley)
    (20104, 12, 15001, 'S+A', 800, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Overlord (Death Valley)
    (20105, 12, 15002, 'A', 480, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Bloodspiller (Death Valley)
    (20106, 12, 15001, 'S+A', 800, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Phoenix (Death Valley)
    (20109, 12, 15003, 'B', 400, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Spider Queen (Death Valley)
    (20208, 12, 15004, 'C', 400, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Naiad (Death Valley)
    (20209, 12, 15004, 'C', 400, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Chupabat (Death Valley)
    (21001, 12, 15002, 'A', 500, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'), -- Thunderbreath (Death Valley)
    (21011, 12, 15004, 'C', 300, 'guessed', 'forum F 17981 and F 17980 (2023-06-01) boss table; K411 (6) research value with its source'); -- Revenant (kingdoms)

INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, drop_group_id, drop_rate, rune_type, verified_on)
SELECT v.drop_table_id, v.slot_number, v.drop_group_id, v.chance, 0, NULL
FROM research_stone_slot AS v
WHERE EXISTS (SELECT 1 FROM content.monster_drop_table AS t
              WHERE t.npc_id = v.drop_table_id AND t.drop_table_id = v.drop_table_id)
  AND EXISTS (SELECT 1 FROM content.monster_drop_group AS g WHERE g.drop_group_id = v.drop_group_id)
ON CONFLICT (drop_table_id, slot_number) DO NOTHING;

DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT v.drop_table_id, v.slot_number, v.drop_group_id, v.chance, s.drop_group_id AS held_group,
                    s.item_id AS held_item, s.drop_rate AS held_rate
             FROM research_stone_slot AS v
             JOIN content.monster_drop_slot AS s USING (drop_table_id, slot_number)
             WHERE s.item_id IS NOT NULL OR s.drop_group_id <> v.drop_group_id
                OR s.drop_rate IS DISTINCT FROM v.chance OR s.verified_on IS NOT NULL
             ORDER BY 1
    LOOP
        RAISE WARNING 'drop table % slot %: keeps item % group % chance % (research: group % at %); an operator''s row',
            r.drop_table_id, r.slot_number, coalesce(r.held_item::text, '-'), coalesce(r.held_group::text, '-'),
            coalesce(r.held_rate::text, 'NULL'), r.drop_group_id, r.chance;
    END LOOP;
END $$;

CREATE TEMPORARY TABLE research_stone_weight (
    drop_group_id integer, member_number smallint, item_id integer, old_weight integer, new_weight integer,
    value_status text, value_basis text
) ON COMMIT DROP;
INSERT INTO research_stone_weight VALUES
    (15001, 1, 650007320, 1250, 1667, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Bloodstone
    (15001, 2, 650007330, 1250, 1667, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Manastone
    (15001, 3, 650007340, 1250, 1666, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Soulstone
    (15001, 4, 650007400, 1250, 1000, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Stone of Glory
    (15001, 5, 650007160, 1250, 1000, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Agility Stone
    (15001, 6, 650007170, 1250, 1000, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Stone of Might
    (15001, 7, 650007180, 1250, 1000, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Stone of Magic
    (15001, 8, 650007200, 1250, 1000, 'guessed', 'K412 (4): an S+A draw is S or A evenly (guessed); forum F 17980 (2023-06-01) tier image: the stones of a tier share it evenly; K411 (6)'), -- Stone of Life
    (15002, 1, 650007160, 2000, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Agility Stone
    (15002, 2, 650007170, 2000, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Might
    (15002, 3, 650007180, 2000, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Magic
    (15002, 4, 650007200, 2000, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Life
    (15002, 5, 650007400, 2000, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Glory
    (15003, 1, 650007350, 1429, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Lunas Tear
    (15003, 2, 650007360, 1429, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Valor
    (15003, 3, 650007370, 1429, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Unbroken Fortitude
    (15003, 4, 650007190, 1429, 1000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Faith
    (15003, 5, 650007210, 1428, 1000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Focus
    (15003, 6, 650007300, 1428, 1000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Aegis Stone
    (15003, 7, 650007310, 1428, 1000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Piercing Stone
    (15004, 1, 650007280, 3334, 5000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Protection
    (15004, 2, 650007380, 3333, 2500, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of XP
    (15004, 3, 650007390, 3333, 2500, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Fortune
    (15005, 1, 650007260, 3334, 4000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Purifying Stone
    (15005, 2, 650007270, 3333, 4000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'), -- Stone of Grace
    (15005, 3, 650007290, 3333, 2000, 'guessed', 'forum F 17980 (2023-06-01) tier image: the stone''s share in its tier; K411 (6) research value with its source'); -- Fury of Goliath

-- A whole group or nothing: every member stands as the copy numbered it (same item) with the copy's weight or the
-- share, and the group has no other member.
CREATE TEMPORARY TABLE research_stone_group ON COMMIT DROP AS
SELECT v.drop_group_id
FROM research_stone_weight AS v
LEFT JOIN content.monster_drop_group_item AS g
  ON g.drop_group_id = v.drop_group_id AND g.member_number = v.member_number AND g.item_id = v.item_id
 AND g.weight IN (v.old_weight, v.new_weight) AND g.verified_on IS NULL
GROUP BY v.drop_group_id
HAVING bool_and(g.drop_group_id IS NOT NULL)
   AND count(*) = (SELECT count(*) FROM content.monster_drop_group_item AS m WHERE m.drop_group_id = v.drop_group_id);

UPDATE content.monster_drop_group_item AS g SET weight = v.new_weight, verified_on = NULL
FROM research_stone_weight AS v
JOIN research_stone_group AS ok USING (drop_group_id)
WHERE g.drop_group_id = v.drop_group_id AND g.member_number = v.member_number AND g.weight <> v.new_weight;

DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT DISTINCT v.drop_group_id
             FROM research_stone_weight AS v
             WHERE EXISTS (SELECT 1 FROM content.monster_drop_group_item AS g WHERE g.drop_group_id = v.drop_group_id)
               AND v.drop_group_id NOT IN (SELECT drop_group_id FROM research_stone_group)
             ORDER BY 1
    LOOP
        RAISE WARNING 'drop group %: keeps its weights (research: the forum''s tier shares); an operator changed it',
            r.drop_group_id;
    END LOOP;
END $$;

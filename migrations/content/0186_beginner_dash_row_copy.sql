-- K318, K241 (4), K244 (2): `Dash` of the beginner Rogue of both nations (30154405 of page 1020, 30311877 of
-- page 2020) names a type-4 row (`Type1` 4) and neither build (2026-12-04, 2026-12-17) holds one under its
-- number. They take the row of their later copies of the same text, "Increases the target's running speed
-- 50% for 10 minutes" (30159581 of page 1070, 30324861 of page 2070: BuffType 6, Duration 600, Speed 150),
-- as the other copies of content/0134 and content/0180 do. Status guessed.
-- Design: docs/data/tables/magic_effect_row_copy.md section 4.
INSERT INTO content.magic_effect_row_copy (magic_id, effect_type, copied_from_magic_id, row_status) VALUES
    -- Dash of page 1020, from page 1070.
    (30154405, 4, 30159581, 'guessed'),
    -- Dash of page 2020, from page 2070.
    (30311877, 4, 30324861, 'guessed')
ON CONFLICT (magic_id, effect_type) DO NOTHING;

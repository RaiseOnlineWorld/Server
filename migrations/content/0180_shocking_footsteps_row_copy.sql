-- Phase 4 (SK-1, placed skill actors; K244 (2)): two of the four `Actor Shocking Footsteps` skills, the effect
-- skills the actors of `Shocking Footsteps` cast (docs/phase-4/re-sk1-skill-actors.md), name a type-4 row
-- (`Type1` 4) and the build holds none under their number (both builds, 2026-12-04 and 2026-12-17): the
-- Protean copies of the pages 2097 and 2107. They take the row of the Lunaskar copy of the same page number
-- (BuffType 40, speed 1 %, 7 s: a pin), as the other copies of content/0134 do. Status guessed.
-- Design: docs/data/tables/magic_effect_row_copy.md section 4.
INSERT INTO content.magic_effect_row_copy (magic_id, effect_type, copied_from_magic_id, row_status) VALUES
    -- Actor Shocking Footsteps of page 2097 (plain 319761), from page 1097 (plain 329761).
    (29979086, 4, 29923582, 'guessed'),
    -- Actor Shocking Footsteps of page 2107 (plain 330761), from page 1107 (plain 340761).
    (29924566, 4, 29926342, 'guessed')
ON CONFLICT (magic_id, effect_type) DO NOTHING;

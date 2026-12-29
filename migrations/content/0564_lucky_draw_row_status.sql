-- P9-490 (Phase 7 close audit D-4, K238, K239, R-PROTO-10): the lucky draw's values carry their status and basis
-- per row, as the other server-owned tables of chances and prices do; until now they were marked only in the
-- comments of content/0543. Table documents: docs/data/tables/lucky_draw.md, lucky_draw_cost.md,
-- lucky_draw_reward.md; the guessed values are registered in docs/phase-8/guessed-values.md (lucky draw).
-- The columns are added empty, every row of 0543 is stamped, then they become mandatory: a row an operator
-- writes later names its own status and basis.

ALTER TABLE content.lucky_draw
    ADD COLUMN row_status text,
    ADD COLUMN row_basis text;
ALTER TABLE content.lucky_draw_cost
    ADD COLUMN row_status text,
    ADD COLUMN row_basis text;
ALTER TABLE content.lucky_draw_reward
    ADD COLUMN row_status text,
    ADD COLUMN row_basis text;

-- The kinds of draw. Only the 21:00 draw was recorded (clan socket, December 2026): its title and 1 to 10,000
-- players. Every row holds guessed values: 10 tickets a player (`max_unique_user` read as tickets), 60 minutes of
-- sale and 10 s between two tickets (K247 (1); the 10 s from the official forum F14797); the other hours copy the
-- recorded bounds.
UPDATE content.lucky_draw
SET row_status = 'guessed',
    row_basis = CASE lucky_draw_id
        WHEN 3 THEN 'clan socket record of December 2026: title, 1 to 10,000 players; guessed: 10 tickets a player, 60 minutes, 10 s between tickets (K247 (1), forum F14797)'
        ELSE 'K247 (1): the hour of the event -7; guessed: 1 to 10,000 players copied from the recorded 21:00 draw, 10 tickets a player, 60 minutes, 10 s between tickets (forum F14797)'
    END;

-- The prices. The 21:00 price was recorded (500,000 gold and 50 Kill Coins); the others are the user's prices for
-- hours no record shows (K247 (1)).
UPDATE content.lucky_draw_cost
SET row_status = CASE WHEN lucky_draw_id = 3 THEN 'observed' ELSE 'guessed' END,
    row_basis = CASE WHEN lucky_draw_id = 3
        THEN 'clan socket record of December 2026: 500,000 gold and 50 Kill Coins (K247 (1))'
        ELSE 'K247 (1): the user''s price for this hour; not recorded'
    END;

-- The prizes. The 21:00 draw was recorded with 70 prizes of one Nyra Container; the 10 and the 30 prizes of the
-- other hours are guessed (K247 (1)).
UPDATE content.lucky_draw_reward
SET row_status = CASE WHEN lucky_draw_id = 3 THEN 'observed' ELSE 'guessed' END,
    row_basis = CASE lucky_draw_id
        WHEN 3 THEN 'clan socket record of December 2026: 70 prizes of one Nyra Container (K247 (1))'
        WHEN 2 THEN 'K247 (1): 30 prizes of one Nyra Container; the 30 guessed'
        ELSE 'K247 (1): 10 prizes of one Nyra Container; the 10 guessed'
    END;

ALTER TABLE content.lucky_draw
    ALTER COLUMN row_status SET NOT NULL,
    ALTER COLUMN row_basis SET NOT NULL,
    ADD CONSTRAINT lucky_draw_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '');
ALTER TABLE content.lucky_draw_cost
    ALTER COLUMN row_status SET NOT NULL,
    ALTER COLUMN row_basis SET NOT NULL,
    ADD CONSTRAINT lucky_draw_cost_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '');
ALTER TABLE content.lucky_draw_reward
    ALTER COLUMN row_status SET NOT NULL,
    ALTER COLUMN row_basis SET NOT NULL,
    ADD CONSTRAINT lucky_draw_reward_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '');

COMMENT ON COLUMN content.lucky_draw.row_status IS 'server: new';
COMMENT ON COLUMN content.lucky_draw.row_basis IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_cost.row_status IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_cost.row_basis IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_reward.row_status IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_reward.row_basis IS 'server: new';

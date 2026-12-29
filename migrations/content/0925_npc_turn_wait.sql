-- P9-258, K407 (4) (user, 2026-12-29): a monster's scripted turn may wait its measured interval instead of the
-- wait columns of content.npc_agree_mode. MonsterTurnWaitPercent stays 100 for every monster (the shared rule);
-- only the rows named here change. Design: docs/data/tables/npc_turn_wait.md.
--
-- The Snowman 62002 (official recording of 2026-12-25, client build 2026-12-17; docs/phase-9/k357-data/
-- k357-monster-skills.csv): its two health rows hold 10 to 20 s in their columns, but below full health it cast
-- 29951060 every 3548 ms (median of 20 casts, 2544 to 9671) and 29951061 every 4216 ms (median of 15, 3408 to
-- 6585). Each row waits its median, guessed until a boss recording.
-- No foreign keys: content.npc_agree_mode and content.magic are filled by the import, after the migrations.

CREATE TABLE content.npc_turn_wait (
    row_name                  text NOT NULL,
    magic_id                  integer NOT NULL,
    minimum_wait_milliseconds integer NOT NULL,
    maximum_wait_milliseconds integer NOT NULL,
    row_status                text NOT NULL,
    row_basis                 text NOT NULL,
    CONSTRAINT npc_turn_wait_pkey PRIMARY KEY (row_name, magic_id),
    CONSTRAINT npc_turn_wait_minimum_check CHECK (minimum_wait_milliseconds > 0),
    CONSTRAINT npc_turn_wait_maximum_check CHECK (maximum_wait_milliseconds >= minimum_wait_milliseconds),
    CONSTRAINT npc_turn_wait_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed')),
    CONSTRAINT npc_turn_wait_row_basis_check CHECK (row_basis <> '')
);
COMMENT ON TABLE content.npc_turn_wait IS 'server: new; the measured wait of a monster''s scripted turn, in place of the wait columns of content.npc_agree_mode';
COMMENT ON COLUMN content.npc_turn_wait.row_name IS 'server: new; content.npc_agree_mode.row_name (the monster number, or a variant row such as 8325_0)';
COMMENT ON COLUMN content.npc_turn_wait.magic_id IS 'server: new; content.npc_agree_mode.magic_id: every turn of the row that casts this skill';
COMMENT ON COLUMN content.npc_turn_wait.minimum_wait_milliseconds IS 'server: new; the shortest wait before the turn fires and between two of its casts; unit: milliseconds';
COMMENT ON COLUMN content.npc_turn_wait.maximum_wait_milliseconds IS 'server: new; the longest; unit: milliseconds';
COMMENT ON COLUMN content.npc_turn_wait.row_status IS 'server: new; verified, observed or guessed (R-PROTO-10)';
COMMENT ON COLUMN content.npc_turn_wait.row_basis IS 'server: new; the evidence of the row';

INSERT INTO content.npc_turn_wait (row_name, magic_id, minimum_wait_milliseconds, maximum_wait_milliseconds, row_status, row_basis) VALUES
    ('62002', 29951060, 3548, 3548, 'guessed', 'K407 (4): official recording of 2026-12-25 (client build 2026-12-17), the Snowman below full health: MultiCastAgreeAlanSkill of 29951060 every 3548 ms, the median of 20 casts (2544 to 9671); its columns say 10 to 20 s; guessed until a boss recording'),
    ('62002', 29951061, 4216, 4216, 'guessed', 'K407 (4): official recording of 2026-12-25 (client build 2026-12-17), the Snowman below full health: AIFlyAtack of 29951061 every 4216 ms, the median of 15 casts (3408 to 6585); its columns say 10 to 20 s; guessed until a boss recording');

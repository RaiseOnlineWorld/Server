-- Phase 5 Task 3: the rune bonuses that never come. Design: docs/data/tables/rune_excluded_bonus.md.
-- The data of the build still lists them (content.rune_stone_type); the official patch 10.0.4 took them
-- out of the pools of the permanent runes. A row more or less changes the pools at the next start.

CREATE TABLE content.rune_excluded_bonus (
    rune_type smallint NOT NULL,
    reason    text NOT NULL,
    CONSTRAINT rune_excluded_bonus_pkey PRIMARY KEY (rune_type),
    CONSTRAINT rune_excluded_bonus_rune_type_check CHECK (rune_type >= 2),
    CONSTRAINT rune_excluded_bonus_reason_check CHECK (reason <> '')
);
COMMENT ON TABLE content.rune_excluded_bonus IS 'Server-owned: bonuses a permanent rune never gets; never written by the import';
COMMENT ON COLUMN content.rune_excluded_bonus.rune_type IS 'the bonus; enum: ERuinType';
COMMENT ON COLUMN content.rune_excluded_bonus.reason IS 'why it is left out, with the source';

INSERT INTO content.rune_excluded_bonus (rune_type, reason) VALUES
    (4, 'MPBONUS: removed by the official patch notes 10.0.4'),
    (8, 'INTSTAT: removed by the official patch notes 10.0.4'),
    (15, 'CURSERESISTANCE: removed by the official patch notes 10.0.4'),
    (27, 'MAXWEIGHTBONUS: removed by the official patch notes 10.0.4');

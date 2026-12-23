-- Phase 4 Task 38c, decisions K241 (4), K242 (3), K244 (1) and (2).
--
-- 1. The build names an effect row of type 2, 3 or 4 for some skills and holds none under their number: the
--    stuns of the dungeon dragon and Thunderbreath (12 skills), Hatred of the Lunaskar Magician, Thunder
--    Shock of the Protean Magician and Thunderbolt of the second job of both nations. They take the row of
--    the same skill of the open world, of the other nation or of the master job until the data of 17.0.0 or a recording gives their own. The import never writes this table, and
--    a row of the skill's own wins over the copy.
--    No foreign keys: content.magic and its type tables are filled by the import, after the migrations.
--    Design: docs/data/tables/magic_effect_row_copy.md.
-- 2. Thunder Shock stuns with 5 % as its two other copies, not with the 100 % its rows hold: the value lies
--    in the companion table (K52), the imported one stays as it is.

CREATE TABLE content.magic_effect_row_copy (
    magic_id             integer NOT NULL,
    effect_type          smallint NOT NULL,
    copied_from_magic_id integer NOT NULL,
    row_status           text NOT NULL,
    CONSTRAINT magic_effect_row_copy_pkey PRIMARY KEY (magic_id, effect_type),
    CONSTRAINT magic_effect_row_copy_effect_type_check CHECK (effect_type IN (2, 3, 4)),
    CONSTRAINT magic_effect_row_copy_source_check CHECK (copied_from_magic_id <> magic_id),
    CONSTRAINT magic_effect_row_copy_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed'))
);
COMMENT ON TABLE content.magic_effect_row_copy IS 'server: new; the skill whose effect row stands in for a skill that has none in the build';
COMMENT ON COLUMN content.magic_effect_row_copy.magic_id IS 'server: new; content.magic.magic_id of the skill without a row';
COMMENT ON COLUMN content.magic_effect_row_copy.effect_type IS 'server: new; 2 = content.magic_type_2, 3 = content.magic_type_3, 4 = content.magic_type_4';
COMMENT ON COLUMN content.magic_effect_row_copy.copied_from_magic_id IS 'server: new; the skill whose row of that type it takes';
COMMENT ON COLUMN content.magic_effect_row_copy.row_status IS 'server: new; verified, observed or guessed (R-PROTO-10)';

INSERT INTO content.magic_effect_row_copy (magic_id, effect_type, copied_from_magic_id, row_status) VALUES
    -- Slam: every player within 10 m, 3 s.
    (29951075, 4, 29951068, 'guessed'),
    (29951080, 4, 29951068, 'guessed'),
    (29951085, 4, 29951068, 'guessed'),
    (29951090, 4, 29951068, 'guessed'),
    -- Lightning Strike: the target, 3 s.
    (29951076, 4, 29951066, 'guessed'),
    (29951081, 4, 29951066, 'guessed'),
    (29951086, 4, 29951066, 'guessed'),
    (29951091, 4, 29951066, 'guessed'),
    -- Shocking: the target, 3 s.
    (29951077, 4, 29951067, 'guessed'),
    (29951082, 4, 29951067, 'guessed'),
    (29951087, 4, 29951067, 'guessed'),
    (29951092, 4, 29951067, 'guessed'),
    -- Hatred of the Lunaskar Magician, from the Protean one.
    (30249182, 3, 30319179, 'guessed'),
    -- Thunder Shock of the Protean Magician, from the Lunaskar one.
    (30319608, 3, 30162008, 'guessed'),
    (30319608, 4, 30162008, 'guessed'),
    -- Thunderbolt of the second job, from the master job of the same nation (the same text).
    (30160113, 2, 30161097, 'guessed'),
    (30325265, 2, 30326377, 'guessed');

-- An operator's own row for one of the two skills stays as it is; only the new column is filled in.
ALTER TABLE content.magic_server_setting ADD COLUMN success_rate_percent integer;
COMMENT ON COLUMN content.magic_server_setting.success_rate_percent IS 'server: new; stands in for content.magic.success_rate, the chance of a debuff (guessed); unit: percent';

INSERT INTO content.magic_server_setting (magic_id, success_rate_percent) VALUES
    (30162008, 5),
    (30319608, 5)
ON CONFLICT (magic_id) DO UPDATE SET success_rate_percent = EXCLUDED.success_rate_percent;

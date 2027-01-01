-- P11 forum WP-3.3 (K411 (15), RE-3.1 with its follow-ups c64ae57ca and f3c3dbe73 on phase-4-item; F 20690): the four
-- skill bar profiles 1# to 4# of the H menu's Save/Load window, which the server keeps (the clan socket's
-- character-shortcuts). One row per filled shortcut of a saved profile; a profile without a row is not saved.
-- PENDING THE USER'S APPROVAL (schema change): the batch drops this file and crates/ro-db/src/repo/skillbar_profile.rs
-- with its users if the user refuses (docs/data/tables/character_skillbar_profile.md).
CREATE TABLE game.character_skillbar_profile (
    character_id bigint NOT NULL,
    profile smallint NOT NULL,
    bar smallint NOT NULL,
    slot smallint NOT NULL,
    magic_id integer NOT NULL,
    saved_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT character_skillbar_profile_pkey PRIMARY KEY (character_id, profile, bar, slot),
    CONSTRAINT character_skillbar_profile_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_skillbar_profile_magic_id_fkey FOREIGN KEY (magic_id)
        REFERENCES content.magic (magic_id) ON DELETE RESTRICT,
    -- the window's four profiles, and the skill bar's 8 bars of 10 slots (as game.character_skillbar)
    CONSTRAINT character_skillbar_profile_profile_check CHECK (profile BETWEEN 1 AND 4),
    CONSTRAINT character_skillbar_profile_bar_check CHECK (bar BETWEEN 0 AND 7),
    CONSTRAINT character_skillbar_profile_slot_check CHECK (slot BETWEEN 0 AND 9)
);

-- Covers the foreign key to content.magic (every foreign key has a covering index: ro-db migrate test), as
-- character_skillbar_magic_id_idx does for game.character_skillbar.
CREATE INDEX character_skillbar_profile_magic_id_idx ON game.character_skillbar_profile (magic_id);

COMMENT ON TABLE game.character_skillbar_profile IS 'The skill bar profiles 1# to 4# of the H menu''s Save/Load window (character-shortcuts, F 20690)';

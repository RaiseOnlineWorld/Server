-- P11 BATCH17-B (K415 (3), RE A3 629f3ae50 and af8fe7df3 on phase-4-item): the four stat presets 1# to 4# of the H
-- menu's Save/Load window, which the server keeps (the clan socket's character-shortcuts, action stats). One row per
-- saved preset; a preset without a row is not saved. The five values are the client's allocation as it sent it; the
-- ordinary stat commit judges a preset when the player applies it.
CREATE TABLE game.character_stat_preset (
    character_id bigint NOT NULL,
    profile smallint NOT NULL,
    strength smallint NOT NULL,
    stamina smallint NOT NULL,
    dexterity smallint NOT NULL,
    charisma smallint NOT NULL,
    intelligence smallint NOT NULL,
    saved_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT character_stat_preset_pkey PRIMARY KEY (character_id, profile),
    CONSTRAINT character_stat_preset_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    -- the window's four presets
    CONSTRAINT character_stat_preset_profile_check CHECK (profile BETWEEN 1 AND 4),
    CONSTRAINT character_stat_preset_values_check
        CHECK (strength >= 0 AND stamina >= 0 AND dexterity >= 0 AND charisma >= 0 AND intelligence >= 0)
);

COMMENT ON TABLE game.character_stat_preset IS 'The stat presets 1# to 4# of the H menu''s Save/Load window (character-shortcuts, action stats; K415 (3))';

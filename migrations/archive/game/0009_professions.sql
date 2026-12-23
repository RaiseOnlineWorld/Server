-- Group 14i (professions), game table: docs/data/tables/character_profession.md, mapping in
-- docs/data/mapping. Approved 2026-12-07 (K70). Written by the running server (dynamic).

CREATE TABLE game.character_profession (
    character_id bigint NOT NULL,
    crafting_type smallint NOT NULL,
    experience bigint NOT NULL,
    CONSTRAINT character_profession_pkey PRIMARY KEY (character_id, crafting_type),
    CONSTRAINT character_profession_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT
);

CREATE INDEX character_profession_character_id_idx ON game.character_profession (character_id);

COMMENT ON TABLE game.character_profession IS 'Rise: SDK PlayerCraftInfo (PlayerControllerNative.PlayerCraftArrayDb)';
COMMENT ON COLUMN game.character_profession.character_id IS 'server: new';
COMMENT ON COLUMN game.character_profession.crafting_type IS 'Rise: cType; enum: CraftSytemType';
COMMENT ON COLUMN game.character_profession.experience IS 'Rise: cXP';

-- Phase 7 Task 26: who holds a title of the king. Table document: docs/data/tables/king_title_holder.md.
-- Approved: K240 (1) (P15 of the Phase 7 plan).
-- The two keys are the rules: a title has one holder per nation, and a character holds one title.

CREATE TABLE game.king_title_holder (
    nation integer NOT NULL,
    title_id smallint NOT NULL,
    character_id bigint NOT NULL,
    assigned_by_character_id bigint,
    assigned_at timestamptz NOT NULL,
    CONSTRAINT king_title_holder_pkey PRIMARY KEY (nation, title_id),
    CONSTRAINT king_title_holder_character_id_key UNIQUE (character_id),
    CONSTRAINT king_title_holder_title_id_fkey FOREIGN KEY (title_id) REFERENCES content.king_title (title_id) ON DELETE RESTRICT,
    CONSTRAINT king_title_holder_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT king_title_holder_assigned_by_character_id_fkey FOREIGN KEY (assigned_by_character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT king_title_holder_nation_check CHECK (nation IN (1, 2))
);
CREATE INDEX king_title_holder_title_id_idx ON game.king_title_holder (title_id);
CREATE INDEX king_title_holder_assigned_by_character_id_idx ON game.king_title_holder (assigned_by_character_id);
COMMENT ON TABLE game.king_title_holder IS 'Rise: SDK KingTitleOwnerInfo; who holds a title of the king, per nation';
COMMENT ON COLUMN game.king_title_holder.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN game.king_title_holder.title_id IS 'server: new';
COMMENT ON COLUMN game.king_title_holder.character_id IS 'server: new';
COMMENT ON COLUMN game.king_title_holder.assigned_by_character_id IS 'server: new';
COMMENT ON COLUMN game.king_title_holder.assigned_at IS 'server: new';

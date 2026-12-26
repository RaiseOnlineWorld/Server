-- Phase 7 Task 31 (K233 (1)): the scores of the weekly hunting race. Table document:
-- docs/data/tables/hunting_race_score.md. Approved: K244 (4).

CREATE TABLE game.hunting_race_score (
    event_run_id bigint NOT NULL,
    character_id bigint NOT NULL,
    points bigint NOT NULL,
    reached_at timestamptz NOT NULL,
    CONSTRAINT hunting_race_score_pkey PRIMARY KEY (event_run_id, character_id),
    CONSTRAINT hunting_race_score_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT hunting_race_score_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT hunting_race_score_points_check CHECK (points > 0)
);
CREATE INDEX hunting_race_score_character_id_idx ON game.hunting_race_score (character_id);
COMMENT ON TABLE game.hunting_race_score IS 'server: new; the score of a character in a hunting race (K233)';
COMMENT ON COLUMN game.hunting_race_score.event_run_id IS 'server: new';
COMMENT ON COLUMN game.hunting_race_score.character_id IS 'server: new';
COMMENT ON COLUMN game.hunting_race_score.points IS 'server: new';
COMMENT ON COLUMN game.hunting_race_score.reached_at IS 'server: new';

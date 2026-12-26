-- Phase 7 Task 25 (P11, P12, P19 of the plan, approved: K244 (4)): the season of the battle points.
-- Additive. Pages: docs/data/tables/{ranking_period,ranking_result,character}.md.

CREATE TABLE game.ranking_period (
    ranking_period_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    started_at timestamptz NOT NULL,
    ends_at timestamptz,
    closed_at timestamptz,
    CONSTRAINT ranking_period_pkey PRIMARY KEY (ranking_period_id),
    CONSTRAINT ranking_period_time_check CHECK ((ends_at IS NULL OR ends_at > started_at) AND (closed_at IS NULL OR closed_at >= started_at))
);
-- One open season.
CREATE UNIQUE INDEX ranking_period_open_key ON game.ranking_period ((closed_at IS NULL)) WHERE closed_at IS NULL;
COMMENT ON TABLE game.ranking_period IS 'server: new; the seasons of the battle points (character.loyalty_monthly), one of them open';
COMMENT ON COLUMN game.ranking_period.ranking_period_id IS 'server: new';
COMMENT ON COLUMN game.ranking_period.started_at IS 'server: new';
COMMENT ON COLUMN game.ranking_period.ends_at IS 'server: new';
COMMENT ON COLUMN game.ranking_period.closed_at IS 'server: new';

CREATE TABLE game.ranking_result (
    ranking_period_id bigint NOT NULL,
    nation integer NOT NULL,
    placement integer NOT NULL,
    character_id bigint NOT NULL,
    battle_points bigint NOT NULL,
    CONSTRAINT ranking_result_pkey PRIMARY KEY (ranking_period_id, nation, placement),
    CONSTRAINT ranking_result_character_key UNIQUE (character_id, ranking_period_id),
    CONSTRAINT ranking_result_ranking_period_id_fkey FOREIGN KEY (ranking_period_id) REFERENCES game.ranking_period (ranking_period_id) ON DELETE RESTRICT,
    CONSTRAINT ranking_result_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT ranking_result_value_check CHECK (nation IN (1, 2) AND placement >= 1 AND battle_points > 0)
);
COMMENT ON TABLE game.ranking_result IS 'server: new; the places with a title at the end of a season';
COMMENT ON COLUMN game.ranking_result.ranking_period_id IS 'server: new';
COMMENT ON COLUMN game.ranking_result.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN game.ranking_result.placement IS 'server: new';
COMMENT ON COLUMN game.ranking_result.character_id IS 'server: new';
COMMENT ON COLUMN game.ranking_result.battle_points IS 'server: new';

ALTER TABLE game.character
    ADD COLUMN loyalty_period_id bigint,
    ADD CONSTRAINT character_loyalty_period_id_fkey FOREIGN KEY (loyalty_period_id) REFERENCES game.ranking_period (ranking_period_id) ON DELETE RESTRICT;
CREATE INDEX character_loyalty_period_id_idx ON game.character (loyalty_period_id);
COMMENT ON COLUMN game.character.loyalty_period_id IS 'server: new';

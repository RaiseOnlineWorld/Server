-- Phase 7 Task 30a: the rounds of the lucky draw and their tickets. Table documents:
-- docs/data/tables/lucky_draw_round.md, lucky_draw_ticket.md. Approved: K244 (4) (P10 of the Phase 7 plan and
-- one table beside it).

CREATE TABLE game.lucky_draw_round (
    event_run_id bigint NOT NULL,
    lucky_draw_id integer NOT NULL,
    sales_closed_at timestamptz,
    finished_at timestamptz,
    result text,
    draw_method smallint,
    draw_seed bytea,
    CONSTRAINT lucky_draw_round_pkey PRIMARY KEY (event_run_id),
    CONSTRAINT lucky_draw_round_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_round_lucky_draw_id_fkey FOREIGN KEY (lucky_draw_id) REFERENCES content.lucky_draw (lucky_draw_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_round_result_check CHECK (result IN ('drawn', 'too_few_players', 'stopped')),
    CONSTRAINT lucky_draw_round_finish_check CHECK ((finished_at IS NULL) = (result IS NULL) AND (finished_at IS NULL OR sales_closed_at IS NOT NULL)),
    CONSTRAINT lucky_draw_round_draw_check CHECK ((result IS NOT DISTINCT FROM 'drawn') = (draw_seed IS NOT NULL) AND (draw_seed IS NULL) = (draw_method IS NULL)),
    CONSTRAINT lucky_draw_round_draw_seed_check CHECK (octet_length(draw_seed) = 32)
);
CREATE INDEX lucky_draw_round_lucky_draw_id_idx ON game.lucky_draw_round (lucky_draw_id);
COMMENT ON TABLE game.lucky_draw_round IS 'server: new; one round of a lucky draw, its result and the seed that proves it';
COMMENT ON COLUMN game.lucky_draw_round.event_run_id IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.lucky_draw_id IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.sales_closed_at IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.finished_at IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.result IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.draw_method IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_round.draw_seed IS 'server: new';

CREATE TABLE game.lucky_draw_ticket (
    event_run_id bigint NOT NULL,
    character_id bigint NOT NULL,
    ticket_count smallint NOT NULL,
    paid_gold bigint NOT NULL DEFAULT 0,
    paid_items jsonb NOT NULL DEFAULT '{}'::jsonb,
    winning_group smallint,
    refunded_at timestamptz,
    CONSTRAINT lucky_draw_ticket_pkey PRIMARY KEY (event_run_id, character_id),
    CONSTRAINT lucky_draw_ticket_event_run_id_winning_group_key UNIQUE (event_run_id, winning_group),
    CONSTRAINT lucky_draw_ticket_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.lucky_draw_round (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_ticket_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_ticket_ticket_count_check CHECK (ticket_count > 0),
    CONSTRAINT lucky_draw_ticket_paid_gold_check CHECK (paid_gold >= 0),
    CONSTRAINT lucky_draw_ticket_paid_items_check CHECK (jsonb_typeof(paid_items) = 'object'),
    CONSTRAINT lucky_draw_ticket_winning_group_check CHECK (winning_group > 0),
    CONSTRAINT lucky_draw_ticket_outcome_check CHECK (winning_group IS NULL OR refunded_at IS NULL)
);
CREATE INDEX lucky_draw_ticket_character_id_idx ON game.lucky_draw_ticket (character_id);
COMMENT ON TABLE game.lucky_draw_ticket IS 'server: new; the tickets of a character in a round of the lucky draw and what was paid for them';
COMMENT ON COLUMN game.lucky_draw_ticket.event_run_id IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.character_id IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.ticket_count IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.paid_gold IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.paid_items IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.winning_group IS 'server: new';
COMMENT ON COLUMN game.lucky_draw_ticket.refunded_at IS 'server: new';

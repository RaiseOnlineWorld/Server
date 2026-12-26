-- Phase 7 Task 7 (P1, approved: K240 (1)): what a player was promised and does not hold yet. A row
-- is written with the claim of the reward, in one transaction, and marked delivered in the transaction that
-- gives it. Design: docs/data/tables/pending_reward.md. New table, additive.
CREATE TABLE game.pending_reward (
    pending_reward_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    character_id bigint NOT NULL,
    source_kind text NOT NULL,
    source_id bigint NOT NULL,
    line_number smallint NOT NULL,
    item_id integer,
    item_count integer,
    item_duration integer,
    remaining_rental_time integer,
    expiration_time integer,
    item_flag smallint,
    gold bigint,
    experience bigint,
    loyalty bigint,
    action_points bigint,
    created_at timestamptz NOT NULL,
    delivered_at timestamptz,
    held_until timestamptz,
    CONSTRAINT pending_reward_pkey PRIMARY KEY (pending_reward_id),
    -- The exactly-once key; its first column serves the foreign key too.
    CONSTRAINT pending_reward_source_line_key UNIQUE (character_id, source_kind, source_id, line_number),
    CONSTRAINT pending_reward_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT pending_reward_source_kind_check CHECK (source_kind IN ('event_room', 'event_run', 'lucky_draw', 'lucky_draw_refund', 'ranking', 'bingo', 'collection_race', 'entry_key')),
    CONSTRAINT pending_reward_line_number_check CHECK (line_number >= 1),
    CONSTRAINT pending_reward_content_check CHECK (num_nonnulls(item_id, gold, experience, loyalty, action_points) = 1),
    CONSTRAINT pending_reward_item_shape_check CHECK (num_nonnulls(item_id, item_count, item_duration, remaining_rental_time, expiration_time, item_flag) IN (0, 6)),
    CONSTRAINT pending_reward_item_check CHECK (item_id IS NULL OR (item_count > 0 AND item_duration >= 0 AND expiration_time >= 0 AND item_flag BETWEEN 0 AND 255)),
    CONSTRAINT pending_reward_amount_check CHECK ((gold IS NULL OR gold > 0) AND (experience IS NULL OR experience > 0) AND (loyalty IS NULL OR loyalty > 0) AND (action_points IS NULL OR action_points BETWEEN 1 AND 2147483647)),
    CONSTRAINT pending_reward_delivered_at_check CHECK (delivered_at IS NULL OR delivered_at >= created_at),
    CONSTRAINT pending_reward_held_until_check CHECK (held_until IS NULL OR (held_until > created_at AND delivered_at IS NULL))
);
CREATE INDEX pending_reward_character_id_waiting_idx ON game.pending_reward (character_id) WHERE delivered_at IS NULL;
COMMENT ON TABLE game.pending_reward IS 'server: new; rewards a character was promised and does not hold yet, each delivered once';
COMMENT ON COLUMN game.pending_reward.pending_reward_id IS 'server: new';
COMMENT ON COLUMN game.pending_reward.character_id IS 'server: new';
COMMENT ON COLUMN game.pending_reward.source_kind IS 'server: new';
COMMENT ON COLUMN game.pending_reward.source_id IS 'server: new';
COMMENT ON COLUMN game.pending_reward.line_number IS 'server: new';
COMMENT ON COLUMN game.pending_reward.item_id IS 'server: new';
COMMENT ON COLUMN game.pending_reward.item_count IS 'server: new';
COMMENT ON COLUMN game.pending_reward.item_duration IS 'Rise: Duration';
COMMENT ON COLUMN game.pending_reward.remaining_rental_time IS 'Rise: RemainingRentalTime';
COMMENT ON COLUMN game.pending_reward.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN game.pending_reward.item_flag IS 'Rise: bFlag; enum: ItemFlag';
COMMENT ON COLUMN game.pending_reward.gold IS 'server: new';
COMMENT ON COLUMN game.pending_reward.experience IS 'server: new';
COMMENT ON COLUMN game.pending_reward.loyalty IS 'server: new';
COMMENT ON COLUMN game.pending_reward.action_points IS 'server: new';
COMMENT ON COLUMN game.pending_reward.created_at IS 'server: new';
COMMENT ON COLUMN game.pending_reward.delivered_at IS 'server: new';
COMMENT ON COLUMN game.pending_reward.held_until IS 'server: new';

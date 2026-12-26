-- Phase 7 Task 27 (K217): the daily sign-in, a list of gifts a character takes one a day, in order. Table
-- documents: docs/data/tables/sign_in_event.md, sign_in_reward.md. Approved: K244 (4) (P3 and P4 of the
-- Phase 7 plan).
-- Server-owned: an import never touches these tables. The 28 gifts are those of the official session of
-- 2026-12-04 (docs/phase-7/sign-in-rewards.csv). No foreign key to content.item: it is imported, so it is
-- empty when this migration seeds the rows (ruling P70); the loader checks every item.

CREATE TABLE content.sign_in_event (
    sign_in_event_id integer NOT NULL,
    event_name text NOT NULL,
    event_hash integer NOT NULL,
    starts_at timestamptz,
    completes_at timestamptz,
    is_enabled boolean NOT NULL DEFAULT true,
    CONSTRAINT sign_in_event_pkey PRIMARY KEY (sign_in_event_id),
    CONSTRAINT sign_in_event_event_hash_key UNIQUE (event_hash),
    CONSTRAINT sign_in_event_event_name_check CHECK (btrim(event_name) <> ''),
    CONSTRAINT sign_in_event_completes_at_check CHECK (completes_at > starts_at)
);
COMMENT ON TABLE content.sign_in_event IS 'Rise: SDK SequentialRewardModule; one daily sign-in event (K217)';
COMMENT ON COLUMN content.sign_in_event.sign_in_event_id IS 'server: new';
COMMENT ON COLUMN content.sign_in_event.event_name IS 'server: new';
COMMENT ON COLUMN content.sign_in_event.event_hash IS 'Rise: EventHash';
COMMENT ON COLUMN content.sign_in_event.starts_at IS 'server: new';
COMMENT ON COLUMN content.sign_in_event.completes_at IS 'server: new';
COMMENT ON COLUMN content.sign_in_event.is_enabled IS 'server: new';

CREATE TABLE content.sign_in_reward (
    sign_in_event_id integer NOT NULL,
    reward_index smallint NOT NULL,
    item_id integer NOT NULL,
    item_count integer NOT NULL,
    duration integer NOT NULL,
    unused_expiry_minutes integer,
    CONSTRAINT sign_in_reward_pkey PRIMARY KEY (sign_in_event_id, reward_index),
    CONSTRAINT sign_in_reward_sign_in_event_id_fkey FOREIGN KEY (sign_in_event_id) REFERENCES content.sign_in_event (sign_in_event_id) ON DELETE RESTRICT,
    CONSTRAINT sign_in_reward_reward_index_check CHECK (reward_index >= 0),
    CONSTRAINT sign_in_reward_item_count_check CHECK (item_count > 0),
    CONSTRAINT sign_in_reward_duration_check CHECK (duration >= 0),
    CONSTRAINT sign_in_reward_unused_expiry_minutes_check CHECK (unused_expiry_minutes > 0)
);
COMMENT ON TABLE content.sign_in_reward IS 'Rise: SDK SequentialRewardData; the gifts of a daily sign-in event in their order (K217)';
COMMENT ON COLUMN content.sign_in_reward.sign_in_event_id IS 'server: new';
COMMENT ON COLUMN content.sign_in_reward.reward_index IS 'server: new';
COMMENT ON COLUMN content.sign_in_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.sign_in_reward.item_count IS 'Rise: Amount';
COMMENT ON COLUMN content.sign_in_reward.duration IS 'Rise: Duration';
COMMENT ON COLUMN content.sign_in_reward.unused_expiry_minutes IS 'Rise: ExpirationTime; unit: minutes';

INSERT INTO content.sign_in_event (sign_in_event_id, event_name, event_hash, starts_at, completes_at, is_enabled)
VALUES (1, 'Daily sign-in, list of 2026-12-04', 0, NULL, NULL, true);

INSERT INTO content.sign_in_reward (sign_in_event_id, reward_index, item_id, item_count, duration, unused_expiry_minutes)
VALUES
    (1, 0, 800051000, 1, 2, 43200),
    (1, 1, 810410700, 1, 500, 43200),
    (1, 2, 810410800, 1, 500, 43200),
    (1, 3, 379129000, 1, 5, 43200),
    (1, 4, 800010000, 1, 5, 43200),
    (1, 5, 800013000, 1, 5, 43200),
    (1, 6, 810413000, 1, 1, 43200),
    (1, 7, 800550210, 1, 720, 43200),
    (1, 8, 508149220, 1, 72, 10080),
    (1, 9, 800450140, 1, 72, 10080),
    (1, 10, 511573477, 1, 1, 4320),
    (1, 11, 810410700, 1, 500, 43200),
    (1, 12, 810410800, 1, 500, 43200),
    (1, 13, 810413000, 1, 1, 43200),
    (1, 14, 810417000, 1, 10, 43200),
    (1, 15, 379129000, 1, 5, 43200),
    (1, 16, 810438000, 1, 1, 4320),
    (1, 17, 810638010, 1, 1, 1440),
    (1, 18, 508149220, 1, 72, 10080),
    (1, 19, 800450140, 1, 72, 10080),
    (1, 20, 810413300, 1, 1, 4320),
    (1, 21, 810410600, 1, 1, 43200),
    (1, 22, 810410700, 1, 1000, 43200),
    (1, 23, 810410800, 1, 1000, 43200),
    (1, 24, 800014000, 1, 5, 43200),
    (1, 25, 800017000, 1, 5, 43200),
    (1, 26, 800016000, 1, 5, 43200),
    (1, 27, 800023000, 1, 5, 43200);

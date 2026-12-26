-- Phase 7 Task 29 (K309 (1)): the bingo of the New Year. Table documents: docs/data/tables/bingo_event.md,
-- bingo_reward.md, bingo_number_source.md. Approved: K309 (1) (QUESTIONS-NOON item 18; RE B1 to B7 in
-- docs/phase-9/re-p9-bingo-task29.md).
-- Server-owned: an import never touches these tables. No foreign key to content.item: it is imported, so it is
-- empty when this migration seeds the rows; the loader checks every item.

CREATE TABLE content.bingo_event (
    bingo_event_id integer NOT NULL,
    event_id integer,
    starts_at timestamptz,
    ends_at timestamptz,
    number_max smallint NOT NULL,
    draw_ticket_price bigint NOT NULL,
    chip_item_id integer NOT NULL,
    background_r real NOT NULL,
    background_g real NOT NULL,
    background_b real NOT NULL,
    is_enabled boolean NOT NULL DEFAULT true,
    CONSTRAINT bingo_event_pkey PRIMARY KEY (bingo_event_id),
    CONSTRAINT bingo_event_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT bingo_event_number_max_check CHECK (number_max BETWEEN 1 AND 90),
    CONSTRAINT bingo_event_draw_ticket_price_check CHECK (draw_ticket_price > 0),
    CONSTRAINT bingo_event_ends_at_check CHECK (ends_at > starts_at)
);
CREATE INDEX bingo_event_event_id_idx ON content.bingo_event (event_id);
COMMENT ON TABLE content.bingo_event IS 'server: new; one bingo season (K309 (1))';
COMMENT ON COLUMN content.bingo_event.bingo_event_id IS 'server: new';
COMMENT ON COLUMN content.bingo_event.event_id IS 'server: new';
COMMENT ON COLUMN content.bingo_event.starts_at IS 'server: new';
COMMENT ON COLUMN content.bingo_event.ends_at IS 'server: new';
COMMENT ON COLUMN content.bingo_event.number_max IS 'server: new';
COMMENT ON COLUMN content.bingo_event.draw_ticket_price IS 'server: new';
COMMENT ON COLUMN content.bingo_event.chip_item_id IS 'server: new';
COMMENT ON COLUMN content.bingo_event.background_r IS 'Rise: TicketBGColor.R';
COMMENT ON COLUMN content.bingo_event.background_g IS 'Rise: TicketBGColor.G';
COMMENT ON COLUMN content.bingo_event.background_b IS 'Rise: TicketBGColor.B';
COMMENT ON COLUMN content.bingo_event.is_enabled IS 'server: new';

CREATE TABLE content.bingo_reward (
    bingo_event_id integer NOT NULL,
    row_number smallint NOT NULL,
    line_number smallint NOT NULL,
    item_id integer NOT NULL,
    item_count integer NOT NULL,
    duration integer NOT NULL,
    flag smallint NOT NULL,
    drop_rate integer NOT NULL,
    CONSTRAINT bingo_reward_pkey PRIMARY KEY (bingo_event_id, row_number, line_number),
    CONSTRAINT bingo_reward_bingo_event_id_fkey FOREIGN KEY (bingo_event_id) REFERENCES content.bingo_event (bingo_event_id) ON DELETE RESTRICT,
    CONSTRAINT bingo_reward_row_number_check CHECK (row_number BETWEEN 0 AND 3),
    CONSTRAINT bingo_reward_line_number_check CHECK (line_number >= 1),
    CONSTRAINT bingo_reward_item_count_check CHECK (item_count > 0),
    CONSTRAINT bingo_reward_duration_check CHECK (duration >= 0),
    CONSTRAINT bingo_reward_flag_check CHECK (flag BETWEEN 0 AND 255)
);
COMMENT ON TABLE content.bingo_reward IS 'Rise: BingoEventTicketGenerateResultInfo.rewards; the rewards of the rows of a bingo card (K309 (1))';
COMMENT ON COLUMN content.bingo_reward.bingo_event_id IS 'server: new';
COMMENT ON COLUMN content.bingo_reward.row_number IS 'server: new';
COMMENT ON COLUMN content.bingo_reward.line_number IS 'server: new';
COMMENT ON COLUMN content.bingo_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.bingo_reward.item_count IS 'Rise: Amount';
COMMENT ON COLUMN content.bingo_reward.duration IS 'Rise: Duration';
COMMENT ON COLUMN content.bingo_reward.flag IS 'Rise: bFlag';
COMMENT ON COLUMN content.bingo_reward.drop_rate IS 'Rise: Droprate';

CREATE TABLE content.bingo_number_source (
    bingo_event_id integer NOT NULL,
    npc_template_id integer NOT NULL,
    chance_percent smallint NOT NULL,
    farm_premium_chance_percent smallint NOT NULL,
    CONSTRAINT bingo_number_source_pkey PRIMARY KEY (bingo_event_id, npc_template_id),
    CONSTRAINT bingo_number_source_bingo_event_id_fkey FOREIGN KEY (bingo_event_id) REFERENCES content.bingo_event (bingo_event_id) ON DELETE RESTRICT,
    CONSTRAINT bingo_number_source_chance_check CHECK (chance_percent BETWEEN 0 AND 100 AND farm_premium_chance_percent BETWEEN 0 AND 100)
);
COMMENT ON TABLE content.bingo_number_source IS 'server: new; which monsters drop the chips of a bingo (K309 (1))';
COMMENT ON COLUMN content.bingo_number_source.bingo_event_id IS 'server: new';
COMMENT ON COLUMN content.bingo_number_source.npc_template_id IS 'server: new';
COMMENT ON COLUMN content.bingo_number_source.chance_percent IS 'server: new; unit: percent x 1';
COMMENT ON COLUMN content.bingo_number_source.farm_premium_chance_percent IS 'server: new; unit: percent x 1';

-- The New Year bingo of 2027: it runs while the event christmas runs (content 0542); 90 numbers; the colour of the
-- official card is not in the recording (guessed white, RE B1); the price of a draw ticket is not known (guessed).
-- Its chip is Bingo Chips (2027), 800655000: the client's IsActiveYearBingoCoupon tests exactly this id, its
-- IsOldYearBingoCoupon the four older ones (docs/phase-9/re-p9-bingo-coupon-register.md Q3).
INSERT INTO content.bingo_event (bingo_event_id, event_id, starts_at, ends_at, number_max, draw_ticket_price,
    chip_item_id, background_r, background_g, background_b, is_enabled)
SELECT 1, event_id, NULL, NULL, 90, 1000000, 800655000, 1, 1, 1, true
FROM content.event_definition WHERE code = 'christmas';

-- The rewards of rows 1 to 3 as the official card of 2026-12-22 showed them (RE B4: row n gives reward n).
INSERT INTO content.bingo_reward (bingo_event_id, row_number, line_number, item_id, item_count, duration, flag, drop_rate)
SELECT bingo_event_id, reward.row_number, 1, reward.item_id, 1, 10, 10, 10000
FROM content.bingo_event,
    (VALUES (1::smallint, 800021000), (2::smallint, 800022000), (3::smallint, 800023000)) AS reward(row_number, item_id)
WHERE bingo_event_id = 1;

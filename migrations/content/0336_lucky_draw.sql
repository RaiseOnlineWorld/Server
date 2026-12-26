-- Phase 7 Task 30a: the kinds of lucky draw, their price and their prizes. Table documents:
-- docs/data/tables/lucky_draw.md, lucky_draw_cost.md, lucky_draw_reward.md. Approved: K244 (4) (P9 of the
-- Phase 7 plan). Server-owned and empty: price and prizes are question U10. A schedule without a draw opens
-- no round.

CREATE TABLE content.lucky_draw (
    lucky_draw_id integer NOT NULL,
    title text NOT NULL,
    schedule_number smallint,
    ticket_cooldown_seconds smallint NOT NULL,
    minimum_participants integer NOT NULL,
    maximum_participants integer NOT NULL,
    maximum_tickets_per_player smallint NOT NULL,
    duration_minutes smallint NOT NULL,
    is_enabled boolean NOT NULL DEFAULT false,
    CONSTRAINT lucky_draw_pkey PRIMARY KEY (lucky_draw_id),
    CONSTRAINT lucky_draw_schedule_number_key UNIQUE (schedule_number),
    CONSTRAINT lucky_draw_lucky_draw_id_check CHECK (lucky_draw_id > 0),
    CONSTRAINT lucky_draw_title_check CHECK (btrim(title) <> ''),
    CONSTRAINT lucky_draw_ticket_cooldown_seconds_check CHECK (ticket_cooldown_seconds >= 0),
    CONSTRAINT lucky_draw_minimum_participants_check CHECK (minimum_participants > 0),
    CONSTRAINT lucky_draw_maximum_participants_check CHECK (maximum_participants >= minimum_participants),
    CONSTRAINT lucky_draw_maximum_tickets_per_player_check CHECK (maximum_tickets_per_player > 0),
    CONSTRAINT lucky_draw_duration_minutes_check CHECK (duration_minutes > 0)
);
COMMENT ON TABLE content.lucky_draw IS 'Rise: SDK LuckyDrawSettings; one kind of lucky draw';
COMMENT ON COLUMN content.lucky_draw.lucky_draw_id IS 'Rise: lucky_id';
COMMENT ON COLUMN content.lucky_draw.title IS 'Rise: title';
COMMENT ON COLUMN content.lucky_draw.schedule_number IS 'server: new';
COMMENT ON COLUMN content.lucky_draw.ticket_cooldown_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.lucky_draw.minimum_participants IS 'Rise: min_joiner';
COMMENT ON COLUMN content.lucky_draw.maximum_participants IS 'Rise: max_joiner';
COMMENT ON COLUMN content.lucky_draw.maximum_tickets_per_player IS 'Rise: max_unique_user';
COMMENT ON COLUMN content.lucky_draw.duration_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.lucky_draw.is_enabled IS 'server: new';

CREATE TABLE content.lucky_draw_cost (
    lucky_draw_id integer NOT NULL,
    line_number smallint NOT NULL,
    item_id integer NOT NULL,
    item_count bigint NOT NULL,
    CONSTRAINT lucky_draw_cost_pkey PRIMARY KEY (lucky_draw_id, line_number),
    CONSTRAINT lucky_draw_cost_lucky_draw_id_item_id_key UNIQUE (lucky_draw_id, item_id),
    CONSTRAINT lucky_draw_cost_lucky_draw_id_fkey FOREIGN KEY (lucky_draw_id) REFERENCES content.lucky_draw (lucky_draw_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_cost_line_number_check CHECK (line_number > 0),
    CONSTRAINT lucky_draw_cost_item_count_check CHECK (item_count > 0)
);
COMMENT ON TABLE content.lucky_draw_cost IS 'Rise: SDK LuckyDrawSettings; the price of a ticket';
COMMENT ON COLUMN content.lucky_draw_cost.lucky_draw_id IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_cost.line_number IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_cost.item_id IS 'Rise: item_id';
COMMENT ON COLUMN content.lucky_draw_cost.item_count IS 'Rise: quantity';

CREATE TABLE content.lucky_draw_reward (
    lucky_draw_id integer NOT NULL,
    group_number smallint NOT NULL,
    line_number smallint NOT NULL,
    item_id integer NOT NULL,
    item_count integer NOT NULL,
    CONSTRAINT lucky_draw_reward_pkey PRIMARY KEY (lucky_draw_id, group_number, line_number),
    CONSTRAINT lucky_draw_reward_lucky_draw_id_fkey FOREIGN KEY (lucky_draw_id) REFERENCES content.lucky_draw (lucky_draw_id) ON DELETE RESTRICT,
    CONSTRAINT lucky_draw_reward_group_number_check CHECK (group_number > 0),
    CONSTRAINT lucky_draw_reward_line_number_check CHECK (line_number > 0),
    CONSTRAINT lucky_draw_reward_item_count_check CHECK (item_count > 0)
);
COMMENT ON TABLE content.lucky_draw_reward IS 'Rise: SDK LuckyDrawSettings; the prizes of a lucky draw';
COMMENT ON COLUMN content.lucky_draw_reward.lucky_draw_id IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_reward.group_number IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_reward.line_number IS 'server: new';
COMMENT ON COLUMN content.lucky_draw_reward.item_id IS 'Rise: ITEM_ID';
COMMENT ON COLUMN content.lucky_draw_reward.item_count IS 'Rise: COUNT';

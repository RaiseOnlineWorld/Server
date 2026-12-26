-- Phase 7 Task 28: the wheels of the spin board. Table documents: docs/data/tables/spin_board_group.md,
-- spin_board_item.md. Approved: K244 (4) (P6 of the Phase 7 plan).
-- Server-owned: an import never touches these tables. The three wheels are those of the client's assets
-- (docs/phase-7/client-event-assets.md). They look like samples, so they are switched off. No foreign key to
-- content.item: it is imported, so it is empty when this migration seeds the rows (ruling P70).

CREATE TABLE content.spin_board_group (
    group_type smallint NOT NULL,
    group_name text NOT NULL,
    price_type smallint NOT NULL,
    price bigint NOT NULL,
    required_empty_weight integer NOT NULL,
    requires_premium boolean NOT NULL,
    required_level smallint,
    daily_spin_limit smallint,
    is_enabled boolean NOT NULL DEFAULT false,
    CONSTRAINT spin_board_group_pkey PRIMARY KEY (group_type),
    CONSTRAINT spin_board_group_group_name_check CHECK (btrim(group_name) <> ''),
    CONSTRAINT spin_board_group_price_type_check CHECK (price_type BETWEEN 1 AND 4),
    CONSTRAINT spin_board_group_price_check CHECK (price > 0),
    CONSTRAINT spin_board_group_required_empty_weight_check CHECK (required_empty_weight >= 0),
    CONSTRAINT spin_board_group_required_level_check CHECK (required_level > 0),
    CONSTRAINT spin_board_group_daily_spin_limit_check CHECK (daily_spin_limit > 0)
);
COMMENT ON TABLE content.spin_board_group IS 'Rise: SDK SpinBoardEvent; one wheel of the spin board';
COMMENT ON COLUMN content.spin_board_group.group_type IS 'Rise: GroupType';
COMMENT ON COLUMN content.spin_board_group.group_name IS 'Rise: SpinGroupName';
COMMENT ON COLUMN content.spin_board_group.price_type IS 'Rise: SpinPriceType; enum: SpinBoardPriceType';
COMMENT ON COLUMN content.spin_board_group.price IS 'Rise: SpinPrice';
COMMENT ON COLUMN content.spin_board_group.required_empty_weight IS 'Rise: NeedEmptyWeight';
COMMENT ON COLUMN content.spin_board_group.requires_premium IS 'Rise: NeedPremiumForSpin';
COMMENT ON COLUMN content.spin_board_group.required_level IS 'server: new';
COMMENT ON COLUMN content.spin_board_group.daily_spin_limit IS 'server: new';
COMMENT ON COLUMN content.spin_board_group.is_enabled IS 'server: new';

CREATE TABLE content.spin_board_item (
    group_type smallint NOT NULL,
    item_number smallint NOT NULL,
    item_id integer NOT NULL,
    item_count integer NOT NULL,
    duration integer,
    drop_weight integer NOT NULL,
    CONSTRAINT spin_board_item_pkey PRIMARY KEY (group_type, item_number),
    CONSTRAINT spin_board_item_group_type_fkey FOREIGN KEY (group_type) REFERENCES content.spin_board_group (group_type) ON DELETE RESTRICT,
    CONSTRAINT spin_board_item_item_number_check CHECK (item_number > 0),
    CONSTRAINT spin_board_item_item_count_check CHECK (item_count > 0),
    CONSTRAINT spin_board_item_duration_check CHECK (duration >= 0),
    CONSTRAINT spin_board_item_drop_weight_check CHECK (drop_weight > 0)
);
COMMENT ON TABLE content.spin_board_item IS 'Rise: SDK SpinBoardEvent item list; the fields of a wheel';
COMMENT ON COLUMN content.spin_board_item.group_type IS 'server: new';
COMMENT ON COLUMN content.spin_board_item.item_number IS 'server: new';
COMMENT ON COLUMN content.spin_board_item.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.spin_board_item.item_count IS 'Rise: Amount';
COMMENT ON COLUMN content.spin_board_item.duration IS 'Rise: Duration';
COMMENT ON COLUMN content.spin_board_item.drop_weight IS 'Rise: Droprate';

INSERT INTO content.spin_board_group (group_type, group_name, price_type, price, required_empty_weight, requires_premium, required_level, daily_spin_limit, is_enabled)
VALUES
    (1, 'First Group', 1, 1000000, 0, false, 80, 50, false),
    (2, 'Second Group', 1, 5000000, 0, false, 80, 50, false),
    (3, 'Third Group', 1, 10000000, 0, false, 80, 50, false);

INSERT INTO content.spin_board_item (group_type, item_number, item_id, item_count, duration, drop_weight)
VALUES
    (1, 1, 900000000, 100000, NULL, 1000),
    (1, 2, 900001000, 250000, NULL, 1000),
    (1, 3, 900002000, 250, NULL, 1000),
    (1, 4, 900003000, 120, NULL, 1000),
    (1, 5, 205001001, 1, NULL, 1000),
    (1, 6, 206001001, 1, NULL, 1000),
    (1, 7, 241001001, 1, NULL, 1000),
    (1, 8, 243001001, 1, NULL, 1000),
    (1, 9, 244001001, 1, NULL, 1000),
    (1, 10, 245001001, 1, NULL, 1000),
    (1, 11, 261001001, 1, NULL, 1000),
    (2, 1, 201001001, 1, NULL, 1000),
    (2, 2, 202001001, 1, NULL, 1000),
    (2, 3, 203001001, 1, NULL, 1000),
    (2, 4, 204001001, 1, NULL, 1000),
    (2, 5, 205001001, 1, NULL, 1000),
    (2, 6, 206001001, 1, NULL, 1000),
    (2, 7, 241001001, 1, NULL, 1000),
    (2, 8, 243001001, 1, NULL, 1000),
    (2, 9, 244001001, 1, NULL, 1000),
    (2, 10, 245001001, 1, NULL, 1000),
    (2, 11, 261001001, 1, NULL, 1000),
    (3, 1, 201001001, 1, NULL, 1000),
    (3, 2, 202001001, 1, NULL, 1000),
    (3, 3, 203001001, 1, NULL, 1000),
    (3, 4, 204001001, 1, NULL, 1000),
    (3, 5, 205001001, 1, NULL, 1000),
    (3, 6, 206001001, 1, NULL, 1000),
    (3, 7, 241001001, 1, NULL, 1000),
    (3, 8, 243001001, 1, NULL, 1000),
    (3, 9, 244001001, 1, NULL, 1000),
    (3, 10, 245001001, 1, NULL, 1000),
    (3, 11, 261001001, 1, NULL, 1000);

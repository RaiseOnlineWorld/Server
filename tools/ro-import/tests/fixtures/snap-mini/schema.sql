CREATE TABLE content.rank_row (
    level   integer NOT NULL,
    max_exp bigint NOT NULL,
    CONSTRAINT rank_row_pkey PRIMARY KEY (level)
);
CREATE TABLE content.shop_row (
    selling_group_id integer NOT NULL,
    item_template_id integer NOT NULL,
    buy_price        bigint NOT NULL,
    sell_price       bigint NOT NULL,
    CONSTRAINT shop_row_pkey PRIMARY KEY (selling_group_id, item_template_id)
);
CREATE TABLE content.zone_perk (
    zone_id         smallint NOT NULL,
    experience_percent smallint NOT NULL,
    noah_percent    smallint NOT NULL,
    loyalty_percent smallint NOT NULL,
    military_count  smallint NOT NULL,
    zone_kick_count smallint NOT NULL,
    note            text,
    CONSTRAINT zone_perk_pkey PRIMARY KEY (zone_id)
);

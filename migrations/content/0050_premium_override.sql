-- Phase 4 Task 14 (K189): premium values the user decided against the client data, in override tables
-- (K52, spec 11.1.1; docs/data/tables/premium_type.md 2c, premium_exp.md 2c): the same key as the
-- imported table, every other column nullable, NULL = the imported value. An import never touches
-- them, so it cannot bring the old values back. No foreign key to the imported table: its rows do not
-- exist yet when this migration runs on a new database (the rule of the companion tables).

CREATE TABLE content.premium_type_override (
    premium_type smallint NOT NULL,
    experience_restore_percent integer,
    noah_percent integer,
    drop_percent integer,
    bonus_loyalty bigint,
    repair_discount_percent integer,
    item_sell_percent integer,
    upgrade_cost_discount_percent integer,
    teleport_cost_discount_percent integer,
    rune_cost_discount_percent integer,
    crafting_cost_discount_percent integer,
    free_stat_redistribution integer,
    free_skill_redistribution integer,
    maximum_weight_bonus_percent integer,
    auction_house_usage_limit integer,
    auction_house_expiration_hours integer,
    daily_row_assistant_gift_hours integer,
    solace_item_bonus_percent integer,
    crafting_mix_speed_bonus_percent integer,
    crafting_mix_experience_bonus_percent integer,
    gathering_turn_rate_bonus_percent integer,
    gathering_experience_percent_bonus integer,
    gathering_different_tick_rate_seconds integer,
    gathering_teleport_skill_tick_rate_seconds integer,
    gathering_channel_change_tick_rate_seconds integer,
    crafting_cooldown_reduce_percent integer,
    fishing_speed_rate_bonus_percent integer,
    fishing_experience_bonus_percent integer,
    fishing_success_rate_bonus_percent integer,
    gathering_double_drop_rate_bonus_percent integer,
    gathering_double_experience_rate_bonus_percent integer,
    crafting_double_experience_rate_bonus_percent integer,
    source text NOT NULL,
    CONSTRAINT premium_type_override_pkey PRIMARY KEY (premium_type),
    CONSTRAINT premium_type_override_experience_restore_percent_check
        CHECK (experience_restore_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_noah_percent_check
        CHECK (noah_percent >= 0),
    CONSTRAINT premium_type_override_drop_percent_check
        CHECK (drop_percent >= 0),
    CONSTRAINT premium_type_override_bonus_loyalty_check
        CHECK (bonus_loyalty >= 0),
    CONSTRAINT premium_type_override_repair_discount_percent_check
        CHECK (repair_discount_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_item_sell_percent_check
        CHECK (item_sell_percent BETWEEN 0 AND 400),
    CONSTRAINT premium_type_override_upgrade_cost_discount_percent_check
        CHECK (upgrade_cost_discount_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_teleport_cost_discount_percent_check
        CHECK (teleport_cost_discount_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_rune_cost_discount_percent_check
        CHECK (rune_cost_discount_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_crafting_cost_discount_percent_check
        CHECK (crafting_cost_discount_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_free_stat_redistribution_check
        CHECK (free_stat_redistribution BETWEEN 0 AND 1),
    CONSTRAINT premium_type_override_free_skill_redistribution_check
        CHECK (free_skill_redistribution BETWEEN 0 AND 1),
    CONSTRAINT premium_type_override_maximum_weight_bonus_percent_check
        CHECK (maximum_weight_bonus_percent >= 0),
    CONSTRAINT premium_type_override_auction_house_usage_limit_check
        CHECK (auction_house_usage_limit >= 0),
    CONSTRAINT premium_type_override_auction_house_expiration_hours_check
        CHECK (auction_house_expiration_hours >= 0),
    CONSTRAINT premium_type_override_daily_row_assistant_gift_hours_check
        CHECK (daily_row_assistant_gift_hours >= 0),
    CONSTRAINT premium_type_override_solace_item_bonus_percent_check
        CHECK (solace_item_bonus_percent >= 0),
    CONSTRAINT premium_type_override_crafting_mix_speed_bonus_percent_check
        CHECK (crafting_mix_speed_bonus_percent >= 0),
    CONSTRAINT premium_type_override_crafting_mix_experience_bonus_check
        CHECK (crafting_mix_experience_bonus_percent >= 0),
    CONSTRAINT premium_type_override_gathering_turn_rate_bonus_percent_check
        CHECK (gathering_turn_rate_bonus_percent >= 0),
    CONSTRAINT premium_type_override_gathering_experience_percent_bonus_check
        CHECK (gathering_experience_percent_bonus >= 0),
    CONSTRAINT premium_type_override_gathering_different_tick_rate_check
        CHECK (gathering_different_tick_rate_seconds > 0),
    CONSTRAINT premium_type_override_gathering_teleport_skill_tick_rate_check
        CHECK (gathering_teleport_skill_tick_rate_seconds > 0),
    CONSTRAINT premium_type_override_gathering_channel_change_tick_rate_check
        CHECK (gathering_channel_change_tick_rate_seconds > 0),
    CONSTRAINT premium_type_override_crafting_cooldown_reduce_percent_check
        CHECK (crafting_cooldown_reduce_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_fishing_speed_rate_bonus_percent_check
        CHECK (fishing_speed_rate_bonus_percent >= 0),
    CONSTRAINT premium_type_override_fishing_experience_bonus_percent_check
        CHECK (fishing_experience_bonus_percent >= 0),
    CONSTRAINT premium_type_override_fishing_success_rate_bonus_percent_check
        CHECK (fishing_success_rate_bonus_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_gathering_double_drop_rate_check
        CHECK (gathering_double_drop_rate_bonus_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_gathering_double_experience_rate_check
        CHECK (gathering_double_experience_rate_bonus_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_crafting_double_experience_rate_check
        CHECK (crafting_double_experience_rate_bonus_percent BETWEEN 0 AND 100),
    CONSTRAINT premium_type_override_source_check CHECK (btrim(source) <> '')
);

COMMENT ON TABLE content.premium_type_override IS 'server: changed values of content.premium_type; NULL = the imported value; never written by the import';
COMMENT ON COLUMN content.premium_type_override.premium_type IS 'server: new; premium_type of content.premium_type';
COMMENT ON COLUMN content.premium_type_override.experience_restore_percent IS 'server: new; replaces premium_type.experience_restore_percent';
COMMENT ON COLUMN content.premium_type_override.noah_percent IS 'server: new; replaces premium_type.noah_percent';
COMMENT ON COLUMN content.premium_type_override.drop_percent IS 'server: new; replaces premium_type.drop_percent';
COMMENT ON COLUMN content.premium_type_override.bonus_loyalty IS 'server: new; replaces premium_type.bonus_loyalty';
COMMENT ON COLUMN content.premium_type_override.repair_discount_percent IS 'server: new; replaces premium_type.repair_discount_percent';
COMMENT ON COLUMN content.premium_type_override.item_sell_percent IS 'server: new; replaces premium_type.item_sell_percent';
COMMENT ON COLUMN content.premium_type_override.upgrade_cost_discount_percent IS 'server: new; replaces premium_type.upgrade_cost_discount_percent';
COMMENT ON COLUMN content.premium_type_override.teleport_cost_discount_percent IS 'server: new; replaces premium_type.teleport_cost_discount_percent';
COMMENT ON COLUMN content.premium_type_override.rune_cost_discount_percent IS 'server: new; replaces premium_type.rune_cost_discount_percent';
COMMENT ON COLUMN content.premium_type_override.crafting_cost_discount_percent IS 'server: new; replaces premium_type.crafting_cost_discount_percent';
COMMENT ON COLUMN content.premium_type_override.free_stat_redistribution IS 'server: new; replaces premium_type.free_stat_redistribution';
COMMENT ON COLUMN content.premium_type_override.free_skill_redistribution IS 'server: new; replaces premium_type.free_skill_redistribution';
COMMENT ON COLUMN content.premium_type_override.maximum_weight_bonus_percent IS 'server: new; replaces premium_type.maximum_weight_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.auction_house_usage_limit IS 'server: new; replaces premium_type.auction_house_usage_limit';
COMMENT ON COLUMN content.premium_type_override.auction_house_expiration_hours IS 'server: new; replaces premium_type.auction_house_expiration_hours';
COMMENT ON COLUMN content.premium_type_override.daily_row_assistant_gift_hours IS 'server: new; replaces premium_type.daily_row_assistant_gift_hours';
COMMENT ON COLUMN content.premium_type_override.solace_item_bonus_percent IS 'server: new; replaces premium_type.solace_item_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.crafting_mix_speed_bonus_percent IS 'server: new; replaces premium_type.crafting_mix_speed_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.crafting_mix_experience_bonus_percent IS 'server: new; replaces premium_type.crafting_mix_experience_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.gathering_turn_rate_bonus_percent IS 'server: new; replaces premium_type.gathering_turn_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.gathering_experience_percent_bonus IS 'server: new; replaces premium_type.gathering_experience_percent_bonus';
COMMENT ON COLUMN content.premium_type_override.gathering_different_tick_rate_seconds IS 'server: new; replaces premium_type.gathering_different_tick_rate_seconds';
COMMENT ON COLUMN content.premium_type_override.gathering_teleport_skill_tick_rate_seconds IS 'server: new; replaces premium_type.gathering_teleport_skill_tick_rate_seconds';
COMMENT ON COLUMN content.premium_type_override.gathering_channel_change_tick_rate_seconds IS 'server: new; replaces premium_type.gathering_channel_change_tick_rate_seconds';
COMMENT ON COLUMN content.premium_type_override.crafting_cooldown_reduce_percent IS 'server: new; replaces premium_type.crafting_cooldown_reduce_percent';
COMMENT ON COLUMN content.premium_type_override.fishing_speed_rate_bonus_percent IS 'server: new; replaces premium_type.fishing_speed_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.fishing_experience_bonus_percent IS 'server: new; replaces premium_type.fishing_experience_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.fishing_success_rate_bonus_percent IS 'server: new; replaces premium_type.fishing_success_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.gathering_double_drop_rate_bonus_percent IS 'server: new; replaces premium_type.gathering_double_drop_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.gathering_double_experience_rate_bonus_percent IS 'server: new; replaces premium_type.gathering_double_experience_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.crafting_double_experience_rate_bonus_percent IS 'server: new; replaces premium_type.crafting_double_experience_rate_bonus_percent';
COMMENT ON COLUMN content.premium_type_override.source IS 'server: new; who decided the value and from what';

CREATE TABLE content.premium_exp_override (
    premium_exp_id integer NOT NULL,
    premium_type smallint,
    minimum_level smallint,
    maximum_level smallint,
    percent integer,
    source text NOT NULL,
    CONSTRAINT premium_exp_override_pkey PRIMARY KEY (premium_exp_id),
    CONSTRAINT premium_exp_override_levels_check CHECK (minimum_level <= maximum_level),
    CONSTRAINT premium_exp_override_percent_check CHECK (percent >= 0),
    CONSTRAINT premium_exp_override_source_check CHECK (btrim(source) <> '')
);

COMMENT ON TABLE content.premium_exp_override IS 'server: changed values of content.premium_exp; NULL = the imported value; never written by the import';
COMMENT ON COLUMN content.premium_exp_override.premium_exp_id IS 'server: new; premium_exp_id of content.premium_exp';
COMMENT ON COLUMN content.premium_exp_override.premium_type IS 'server: new; replaces premium_exp.premium_type';
COMMENT ON COLUMN content.premium_exp_override.minimum_level IS 'server: new; replaces premium_exp.minimum_level';
COMMENT ON COLUMN content.premium_exp_override.maximum_level IS 'server: new; replaces premium_exp.maximum_level';
COMMENT ON COLUMN content.premium_exp_override.percent IS 'server: new; replaces premium_exp.percent; unit: percent x 1';
COMMENT ON COLUMN content.premium_exp_override.source IS 'server: new; who decided the value and from what';

-- Craft: 20 auction listing slots (the client data has 16).
INSERT INTO content.premium_type_override (premium_type, auction_house_usage_limit, source) VALUES
    (6, 20, 'K189: official shop text (2026-12-19) and fan site');

-- Elite: 51-60 20 %, 61-75 10 %, 76-85 5 % (the client data: 51-65 20, 66-75 15, 76-80 10, 81-85 5).
-- Row 6 (81-85, 5 %) stays as imported: it lies inside the new band of row 5 and says the same.
INSERT INTO content.premium_exp_override
    (premium_exp_id, premium_type, minimum_level, maximum_level, percent, source) VALUES
    (3, 1, 51, 60, 20, 'K189: official shop text (2026-12-19)'),
    (4, 1, 61, 75, 10, 'K189: official shop text (2026-12-19)'),
    (5, 1, 76, 85, 5, 'K189: official shop text (2026-12-19)');

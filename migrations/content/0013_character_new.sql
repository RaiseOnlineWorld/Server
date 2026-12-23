-- Phase 1 Task 20: the start template of a new character (K98 O-2), approved by the user on 2026-12-08 (K101).
-- Documents: docs/data/tables/character_new_{value,item,skillbar}.md. Server-owned: never written by the import.
-- No foreign keys: a server-owned table never ties the import (K52, K69); the content loader checks the item,
-- magic and creatable-pair references at boot and refuses to start on a failure. No CHECK on enum columns (N-19).

CREATE TABLE content.character_new_value (
    nation integer NOT NULL,
    character_class integer NOT NULL,
    gold bigint NOT NULL DEFAULT 0,
    bank_money bigint NOT NULL DEFAULT 0,
    loyalty bigint NOT NULL DEFAULT 0,
    loyalty_monthly bigint NOT NULL DEFAULT 0,
    action_points integer NOT NULL DEFAULT 0,
    premium_type smallint NOT NULL DEFAULT 0,
    premium_hours integer NOT NULL DEFAULT 0,
    clan_id integer,
    CONSTRAINT character_new_value_pkey PRIMARY KEY (nation, character_class),
    CONSTRAINT character_new_value_gold_check CHECK (gold >= 0),
    CONSTRAINT character_new_value_bank_money_check CHECK (bank_money >= 0),
    CONSTRAINT character_new_value_loyalty_check CHECK (loyalty >= 0),
    CONSTRAINT character_new_value_loyalty_monthly_check CHECK (loyalty_monthly >= 0),
    CONSTRAINT character_new_value_action_points_check CHECK (action_points >= 0),
    CONSTRAINT character_new_value_premium_hours_check CHECK (premium_hours >= 0)
);
COMMENT ON TABLE content.character_new_value IS 'server: new; start values of a new character per nation and class (K98 O-2, K101), never written by the import';
COMMENT ON COLUMN content.character_new_value.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN content.character_new_value.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN content.character_new_value.gold IS 'server: new';
COMMENT ON COLUMN content.character_new_value.bank_money IS 'server: new';
COMMENT ON COLUMN content.character_new_value.loyalty IS 'server: new';
COMMENT ON COLUMN content.character_new_value.loyalty_monthly IS 'server: new';
COMMENT ON COLUMN content.character_new_value.action_points IS 'server: new';
COMMENT ON COLUMN content.character_new_value.premium_type IS 'server: new; enum: EPremiumType';
COMMENT ON COLUMN content.character_new_value.premium_hours IS 'server: new; unit: hours';
COMMENT ON COLUMN content.character_new_value.clan_id IS 'server: new';

-- The normal start is empty (K98 O-2): one zero row per nation (1 Karus, 2 Elmorad) and class (0-3).
INSERT INTO content.character_new_value (nation, character_class)
SELECT nation, character_class
FROM generate_series(1, 2) AS n(nation), generate_series(0, 3) AS c(character_class);

CREATE TABLE content.character_new_item (
    nation integer NOT NULL,
    character_class integer NOT NULL,
    container smallint NOT NULL,
    slot_number integer NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer,
    item_flag smallint NOT NULL DEFAULT 0,
    expiration_hours integer,
    CONSTRAINT character_new_item_pkey PRIMARY KEY (nation, character_class, container, slot_number),
    CONSTRAINT character_new_item_slot_number_check CHECK (slot_number >= 0),
    CONSTRAINT character_new_item_amount_check CHECK (amount >= 1),
    CONSTRAINT character_new_item_duration_check CHECK (duration IS NULL OR duration >= 0),
    CONSTRAINT character_new_item_expiration_hours_check CHECK (expiration_hours IS NULL OR expiration_hours > 0)
);
COMMENT ON TABLE content.character_new_item IS 'server: new; start items of a new character per nation and class (K98 O-2, K101), never written by the import';
COMMENT ON COLUMN content.character_new_item.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN content.character_new_item.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN content.character_new_item.container IS 'server: new; enum: ELogTimingProcessSourceType';
COMMENT ON COLUMN content.character_new_item.slot_number IS 'server: new';
COMMENT ON COLUMN content.character_new_item.item_id IS 'server: new';
COMMENT ON COLUMN content.character_new_item.amount IS 'server: new';
COMMENT ON COLUMN content.character_new_item.duration IS 'server: new; unit: unresolved';
COMMENT ON COLUMN content.character_new_item.item_flag IS 'server: new; enum: ItemFlag';
COMMENT ON COLUMN content.character_new_item.expiration_hours IS 'server: new; unit: hours';

CREATE TABLE content.character_new_skillbar (
    nation integer NOT NULL,
    character_class integer NOT NULL,
    bar smallint NOT NULL,
    slot smallint NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT character_new_skillbar_pkey PRIMARY KEY (nation, character_class, bar, slot),
    -- the fixed size of the list, as game.character_skillbar: 8 bars x 10 slots
    CONSTRAINT character_new_skillbar_bar_check CHECK (bar BETWEEN 0 AND 7),
    CONSTRAINT character_new_skillbar_slot_check CHECK (slot BETWEEN 0 AND 9)
);
COMMENT ON TABLE content.character_new_skillbar IS 'server: new; start skill bar of a new character per nation and class (K98 O-2, K101), never written by the import';
COMMENT ON COLUMN content.character_new_skillbar.nation IS 'server: new; enum: Nation';
COMMENT ON COLUMN content.character_new_skillbar.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN content.character_new_skillbar.bar IS 'server: new';
COMMENT ON COLUMN content.character_new_skillbar.slot IS 'server: new';
COMMENT ON COLUMN content.character_new_skillbar.magic_id IS 'server: new';

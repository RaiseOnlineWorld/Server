-- Phase 4 Task 33 (G-P4-18): the time of the player helper, the client's "ROW Assistant". Table
-- document: docs/data/tables/character_helper.md. Approved 2026-12-22 (K211).
-- Dynamic. The two "bought" columns are written only by the item transaction that uses a Magic Puppet
-- or a Power Up up; every other column only by the character save (K171). So no save takes bought time
-- back and none adds it twice.

CREATE TABLE game.character_helper (
    character_id                   bigint NOT NULL,
    period_started_at              timestamptz,
    magic_puppet_bought_seconds    bigint NOT NULL DEFAULT 0,
    magic_puppet_used_seconds      bigint NOT NULL DEFAULT 0,
    power_up_bought_seconds        bigint NOT NULL DEFAULT 0,
    power_up_used_seconds          bigint NOT NULL DEFAULT 0,
    free_left_seconds              integer NOT NULL DEFAULT 0,
    magic_puppet_day_left_seconds  integer NOT NULL DEFAULT 0,
    power_up_day_left_seconds      integer NOT NULL DEFAULT 0,
    used_today_seconds             integer NOT NULL DEFAULT 0,
    CONSTRAINT character_helper_pkey PRIMARY KEY (character_id),
    CONSTRAINT character_helper_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_helper_magic_puppet_check CHECK (
        magic_puppet_used_seconds BETWEEN 0 AND magic_puppet_bought_seconds
    ),
    CONSTRAINT character_helper_power_up_check CHECK (
        power_up_used_seconds BETWEEN 0 AND power_up_bought_seconds
    ),
    CONSTRAINT character_helper_seconds_check CHECK (
        free_left_seconds >= 0 AND magic_puppet_day_left_seconds >= 0
        AND power_up_day_left_seconds >= 0 AND used_today_seconds >= 0
    )
);

COMMENT ON TABLE game.character_helper IS 'Rise: SDK PlayerControllerNative.PlayerAIDb (MMOPlayerHelperDb); the ROW Assistant time of a character';
COMMENT ON COLUMN game.character_helper.character_id IS 'server: new; owner';
COMMENT ON COLUMN game.character_helper.period_started_at IS 'Rise: MMOPlayerHelperDb.FreeBegin and PremiumBegin; the start of the daily period, NULL = never ran';
COMMENT ON COLUMN game.character_helper.magic_puppet_bought_seconds IS 'Rise: HelperTotalMinutes is this minus the used seconds; unit: seconds; written by the item transaction only';
COMMENT ON COLUMN game.character_helper.magic_puppet_used_seconds IS 'server: new; unit: seconds; written by the character save only';
COMMENT ON COLUMN game.character_helper.power_up_bought_seconds IS 'Rise: HelperPowerTotalMinutes is this minus the used seconds; unit: seconds; written by the item transaction only';
COMMENT ON COLUMN game.character_helper.power_up_used_seconds IS 'server: new; unit: seconds; written by the character save only';
COMMENT ON COLUMN game.character_helper.free_left_seconds IS 'Rise: HelperFreeCurrentMinutes; unit: seconds';
COMMENT ON COLUMN game.character_helper.magic_puppet_day_left_seconds IS 'Rise: HelperPremiumLimit; unit: seconds';
COMMENT ON COLUMN game.character_helper.power_up_day_left_seconds IS 'Rise: HelperPremiumPowerCurrentMinutes; unit: seconds';
COMMENT ON COLUMN game.character_helper.used_today_seconds IS 'Rise: HelperTotalDailyMinutes (seconds in spite of its name)';

-- Phase 3 Task 9 (K133, K27): named server constants of the combat mechanics. Server-owned, never
-- written by the import (K52). The seed holds only the keys whose value is known at design time
-- (docs/data/tables/mechanic_setting.md section 2); every other key is seeded by the task that
-- consumes it, in its own migration, with the value Task 37a approves (R-PROTO-10).

CREATE TABLE content.mechanic_setting (
    setting_key text PRIMARY KEY,
    value       numeric NOT NULL,
    unit        text,
    status      text NOT NULL,
    source      text NOT NULL,
    note        text,
    CONSTRAINT mechanic_setting_status_check CHECK (status IN ('verified', 'observed', 'guessed')),
    CONSTRAINT mechanic_setting_source_check CHECK (source <> '')
);

COMMENT ON TABLE content.mechanic_setting IS 'server: named constants of regeneration, combat windows, death, loot and AI cadence; never written by the import';
COMMENT ON COLUMN content.mechanic_setting.setting_key IS 'server: new; constant name, equals a variant of the code enum MechanicKey';
COMMENT ON COLUMN content.mechanic_setting.value IS 'server: new; value in the unit of the key';
COMMENT ON COLUMN content.mechanic_setting.unit IS 'server: new; ms, cm, percent, factor, count or gold; NULL for a dimensionless count';
COMMENT ON COLUMN content.mechanic_setting.status IS 'server: new; verified, observed or guessed';
COMMENT ON COLUMN content.mechanic_setting.source IS 'server: new; capture, session, document or HDKO file the value comes from';
COMMENT ON COLUMN content.mechanic_setting.note IS 'server: new; free explanation';

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('CombatRecentDamageWindowMs', 3000, 'ms', 'verified',
     '0x38 reasons 2/3 in the existing captures', NULL),
    ('ChannelChangeCombatWindowMs', 3000, 'ms', 'guessed', 'K121 U-8', NULL),
    ('GoldCarryCap', 2100000000, 'gold', 'guessed', 'G-P4-10, the client''s purchase limit', NULL);

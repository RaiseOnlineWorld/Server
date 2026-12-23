-- Phase 3 Task 28: the constants of the buffs, as named mechanic constants of
-- content.mechanic_setting (D-7; docs/data/tables/mechanic_setting.md section 2).
--
-- FreezeMinMs and FreezeMaxMs are the bounds of the client's own clamp of a freeze or stun: the
-- native SetFrezePlayer (FUN_1456b5f90 on NativeCharacterMovementComponent) stores the end of the
-- movement lock as clamp(colldown, 1.0, 5.0) seconds after the world time (docs/phase-3/blockers.md
-- R3-07, read by decompile). The server ends its freeze slot at the same instant, so that the
-- server and the client release the unit together. The clamp is a compiled value of the client:
-- K151 approved it at that value, status guessed (R-PROTO-10), source the native address.
-- The stacking and resist constants of Task 28 are HDKO thresholds: named code constants with a
-- register row (K155), not keys of this table.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('FreezeMinMs', 1000, 'ms', 'guessed',
     'compiled clamp of the client''s SetFrezePlayer, lower bound 1.0 s (native 0x1456B5F90; blockers.md R3-07), K151',
     'the shortest movement lock of a freeze or stun: a shorter row duration holds the unit this long'),
    ('FreezeMaxMs', 5000, 'ms', 'guessed',
     'compiled clamp of the client''s SetFrezePlayer, upper bound 5.0 s (native 0x1456B5F90; blockers.md R3-07), K151',
     'the longest movement lock of a freeze or stun: a longer row duration holds the unit this long');

-- Phase 3 Task 14 (K139): the character level cap as a named mechanic constant of
-- content.mechanic_setting (D-7; docs/data/tables/mechanic_setting.md section 2). The value is the
-- user's decision K139 (2026-12-12) and agrees with the client's settings block (0x14BEEB660 = 85,
-- docs/phase-3/formulas-progression-loot.md section 0.4) and the highest zone level range of the
-- client tables; content.level_exp keeps levels 1..100. A level is a dimensionless count (unit NULL).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('LevelCap', 85, NULL, 'verified',
     'K139 (user decision 2026-12-12); the client''s setting 0x14BEEB660 holds 85 (fpl 0.4)',
     'highest character level, the user''s decision (K139), not a claim about the official server''s value; content.level_exp holds 1..100');

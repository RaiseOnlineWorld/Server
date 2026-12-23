-- Phase 3 Task 26: the constants of death and revive, as named mechanic constants of
-- content.mechanic_setting (D-7; docs/data/tables/mechanic_setting.md section 2).
--
-- DeathExpLossPercent is the user's decision K142 over the one observed death of the official
-- session 2026-12-12 (a Priest of level 82 without a premium lost 221,315,968 experience, exactly
-- 4 % of the level's maximum 5,532,899,200; docs/phase-3/official-session-mining.md section 9):
-- status observed, one sample. It replaces HDKO's 5 %. The premium reduction of K142 is guessed and
-- has its own row in docs/phase-3/guessed-values.md.
--
-- SameVictimKillLimit is a compiled tunable of the death handler OnDeathNative_Implementation
-- (0x1457A2840, docs/phase-3/formulas-progression-loot.md sections 0.4 and 2): the client image holds
-- 50 at 0x14BEEB754; K151 approved it at that value, status guessed (R-PROTO-10).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('DeathExpLossPercent', 4, 'percent', 'observed',
     'official session 2026-12-12, K142: level 82 without a premium lost 221,315,968 = 4 % of 5,532,899,200',
     'the percent of the level''s maximum experience a player loses at a death; a premium lowers it by its experience_restore_percent (guessed, K142)'),
    ('SameVictimKillLimit', 50, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB754 (fpl 0.4, 2), K151',
     'the most rewarded kills of the same enemy player in a row; above it the attacker gets no reward; 0 = no limit');

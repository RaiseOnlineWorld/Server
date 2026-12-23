-- Phase 3 Task 22: the compiled tunable the stat recalc reads, as a named mechanic constant of
-- content.mechanic_setting (D-7, K141 porting rule 6; docs/data/tables/mechanic_setting.md section 2).
-- `ext(kind, value)`, the sum of the external title bonuses (docs/phase-3/formulas-attack-defence.md
-- section 1.8, 0x1457C84D0), returns 0 while the client's compiled tunable 0x14BEEB692 is 0; the
-- analysed image holds 1. Approved by the user as proposed (K150, the Task 37a follow-up question):
-- 1, status guessed, source the client's compiled tunable; the official server's value is unknown and
-- is confirmed by observation once titles exist (Phase 7). A switch is a dimensionless count, 0 or 1.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('ExternalTitleBonusesOn', 1, 'count', 'guessed',
     'the client''s compiled tunable 0x14BEEB692 (fad 0.4, 1.8; K150)',
     'non-zero: the external title bonuses (king, achievement, rankings, grand master, nation) count in the stat recalc; no title bonus exists before Phase 7');

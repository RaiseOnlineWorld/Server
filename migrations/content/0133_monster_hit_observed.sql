-- Phase 4 Task 38c: two constants of a monster's hit are measured (docs/phase-3/guessed-values.md). Values stay.
-- The other four stay guessed: the attack factor and the base factor only scale the fitted attack of each
-- monster, 250 fits as well as the defence offset 240, and no hit reached the least damage.

UPDATE content.mechanic_setting SET status = 'observed', source = 'official recording of 2026-12-22: 949 hits of 16 monsters on one Rogue, defence 1 to 178; 1.49 and 1.51 do not fit'
WHERE setting_key = 'MonsterHitGreatPercent';
UPDATE content.mechanic_setting SET status = 'observed', source = 'official recording of 2026-12-22: 949 hits of 16 monsters on one Rogue, defence 1 to 178; with a base factor of 0.85, 0.29 and 0.31 do not fit'
WHERE setting_key = 'MonsterHitSpreadFactor';

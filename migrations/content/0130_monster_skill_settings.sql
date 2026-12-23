-- Phase 4 Task 38c: the settings of the monsters' scripted skills (docs/phase-4/monster-skills.md section 3).
-- Two are observed on the one monster whose skills were ever recorded, the others are guessed.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('MonsterAreaHitDelayMs', 1000, 'ms', 'observed', 'official recording of 2026-12-22: Snowman, MultiCastAgreeAlanSkill to the damage 1.0 s, one clear case', 'how long after its start an area of a monster''s scripted skill lands'),
    ('MonsterAreaWarningMs', 3000, 'ms', 'guessed', 'patch note 6.0.0 (1 Jun 2023): a visual warning 3 seconds before the areas of Frosthorn and Gor''Khan; guessed for every other monster', 'the same for an area whose row names a mark on the ground (trigger_effect_path, trigger_niagara_path)'),
    ('MonsterThrowDelayMs', 450, 'ms', 'observed', 'official recording of 2026-12-22: Snowman, MultiCastAgreModePlayAnim to AIFlyAtack and the damage, median of 23', 'how long after its start a skill thrown at a target lands'),
    ('MonsterTurnWaitPercent', 100, 'percent', 'guessed', 'the column names say seconds; the Snowman casts about four times as often (official recording of 2026-12-22), no other monster was seen', 'the wait columns of content.npc_agree_mode are read as this percent of seconds'),
    ('MonsterRandomAreaIntervalMs', 2500, 'ms', 'guessed', 'the developers'' note in the name of skill 29951146: they fall for 15 to 20 seconds; the rows hold 7 places', 'the time between two of the single areas a monster throws around itself');

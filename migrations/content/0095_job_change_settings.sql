-- Phase 4 Task 34 (K208 (1); user, 2026-12-22): the two settings of the free job change, both guessed:
-- the client shows no limit of either kind.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('JobChangeCooldownMs', 60000, 'ms', 'guessed', 'user decision K208 (1), 2026-12-22: 60 seconds between two job changes', 'the least time between two job changes of a character'),
    ('JobChangeMinimumLevel', 1, 'count', 'guessed', 'user decision K208 (1), 2026-12-22: the level must be enough for the job; every class_start class is open at level 1', 'the least character level of a job change');

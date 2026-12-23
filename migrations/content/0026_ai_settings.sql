-- Phase 3 Task 21: the monster AI constants of content.mechanic_setting (D-7) with the values Task 37a
-- approved (K146, docs/data/tables/mechanic_setting.md section 2). All six are guesses: the think
-- interval, the keep-or-switch thresholds and the activity margin come from HDKO (K138, design
-- inspiration only), the leash is a fallback for a monster profile that has neither a give-up distance
-- nor a slot distance of its own (none in the 2026-12-04 build). Each has a row in
-- docs/phase-3/guessed-values.md (R-PROTO-10).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('AiScanIntervalMs', 300, 'ms', 'guessed',
     'HDKO constants/Npc.h:40-52, Monster.cpp:327-335 (think 300 ms)',
     'the think clock of a monster: one think pass every interval; confirmed by #a4 (the delay before the first chase move)'),
    ('AiKeepHarderHitPercent', 50, 'percent', 'guessed',
     'HDKO keep-or-switch rule (hdko-npc-ai.md)',
     'a keep-or-switch roll (0..=100) below it keeps the target when the target''s last hit was harder than the strike'),
    ('AiKeepFartherStrikerPercent', 80, 'percent', 'guessed',
     'HDKO keep-or-switch rule (hdko-npc-ai.md)',
     'a keep-or-switch roll below it (and not below AiKeepHarderHitPercent) keeps the target when the striker is farther away'),
    ('AiKeepLowerDefencePercent', 95, 'percent', 'guessed',
     'HDKO keep-or-switch rule (hdko-npc-ai.md)',
     'a keep-or-switch roll below it (and not below AiKeepFartherStrikerPercent) keeps the target when its defence is lower; a higher roll switches'),
    ('AiLeashCm', 8000, 'cm', 'guessed',
     'fallback only when a profile has no give-up distance; 8000 = the largest AttackMelee beyond-distance in Rise''s data',
     'used only by a profile with neither a reachable give-up distance (the AttackMelee beyond trigger to Idle, or the AttackRanged one with a ranged switch) nor an idle_maximum_slot_distance; measured from the spawn point'),
    ('AiActivityMarginCm', 4800, 'cm', 'guessed',
     'HDKO activity cell of 48 m (Monster.cpp:152-159)',
     'no player within the larger of the aggro and give-up distances plus this margin: the monster skips its acquire scan (D-6)');

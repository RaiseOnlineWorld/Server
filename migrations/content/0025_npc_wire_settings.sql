-- Phase 3 Task 20: the movement broadcast interval of a spawned NPC in content.mechanic_setting
-- (D-7, docs/data/tables/mechanic_setting.md section 2). The user keeps 200 ms, the guess Task 37a
-- approved from the 5 Hz NetUpdateFrequency of the class default (K146), although the official
-- session 2026-12-12 measured 250 ms: 37,596 intervals between two moving states of the monsters of
-- four official captures, p10 250 ms, median 253 ms (docs/phase-3/official-session-mining.md §14).
-- K149: status guessed, a recorded departure from the official value (R-PROTO-10).

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('NpcMoveBroadcastIntervalMs', 200, 'ms', 'guessed',
     'K146/K149 user decision; official observed 250 ms',
     'a moving spawned NPC writes its movement state at most once per this interval');

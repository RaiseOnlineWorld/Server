-- Phase 4 Task 34 (K220 (1); user, 2026-12-22): the prices of the battle point packages, one setting each.
-- Guessed for the PC edition: they are the official prices of the mobile edition.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('BattlePoints100Price', 100000, 'gold', 'guessed', 'user decision K220 (1), 2026-12-22: the official price of the mobile edition', 'the gold for 100 battle points'),
    ('BattlePoints250Price', 400000, 'gold', 'guessed', 'user decision K220 (1), 2026-12-22: the official price of the mobile edition', 'the gold for 250 battle points'),
    ('BattlePoints500Price', 1000000, 'gold', 'guessed', 'user decision K220 (1), 2026-12-22: the official price of the mobile edition', 'the gold for 500 battle points');

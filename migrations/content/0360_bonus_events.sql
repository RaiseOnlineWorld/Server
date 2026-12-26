-- Phase 7 Task 24: the five bonus events a game master starts (docs/data/event-configuration.md, module
-- bonus; docs/data/tables/event_definition.md). They have no schedule: nothing starts by itself. A start
-- brings its own rate, length and zone; the values here hold for a start without them. An operator who
-- wants a bonus every weekend adds an event of their own with a schedule.
-- Server-owned numbers below 0, never sent to a client. The kinds are the client's (GMBonusEventTypes) and
-- the official ones (PN 8.0.0).

INSERT INTO content.event_definition
    (event_id, code, name, module, run_mode, duration_minutes, priority, rule_override, configuration,
     configuration_version, is_enabled, row_status, row_basis)
VALUES
    (-31, 'bonus_experience', 'Experience Bonus', 'bonus', 'attach', 60, 0, '{}', '{"bonus_type": 1, "bonus_rate": 100}', 1, true, 'guessed', 'server: new; GMBonusEventTypes 1; rate and length are our own default'),
    (-32, 'bonus_gold', 'Gold Bonus', 'bonus', 'attach', 60, 0, '{}', '{"bonus_type": 2, "bonus_rate": 100}', 1, true, 'guessed', 'server: new; GMBonusEventTypes 2; rate and length are our own default'),
    (-33, 'bonus_battle_points', 'Battle Point Bonus', 'bonus', 'attach', 60, 0, '{}', '{"bonus_type": 3, "bonus_rate": 100}', 1, true, 'guessed', 'server: new; GMBonusEventTypes 3; rate and length are our own default'),
    (-34, 'bonus_gathering_experience', 'Gathering Experience Bonus', 'bonus', 'attach', 60, 0, '{}', '{"bonus_type": 4, "bonus_rate": 100}', 1, true, 'guessed', 'server: new; GMBonusEventTypes 4; rate and length are our own default'),
    (-35, 'bonus_crafting_experience', 'Crafting Experience Bonus', 'bonus', 'attach', 60, 0, '{}', '{"bonus_type": 5, "bonus_rate": 100}', 1, true, 'guessed', 'server: new; GMBonusEventTypes 5; rate and length are our own default');

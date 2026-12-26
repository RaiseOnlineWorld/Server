-- Phase 7 Task 31 (K233 (1), K247 (3)): the weekly hunting race. docs/data/event-configuration.md, module hunting_race;
-- docs/data/tables/event_definition.md, hunting_race_score.md. Our own event: no source names its rules. Its number is
-- below 0 and is never sent to a client.
-- Monday 00:00 Turkish time to Sunday 23:50: the ten minutes let one race be paid before the next one starts.

INSERT INTO content.event_definition
    (event_id, code, name, module, run_mode, duration_minutes, priority, rule_override, configuration,
     configuration_version, is_enabled, row_status, row_basis)
VALUES
    (-36, 'weekly_hunting_race', 'Weekly Hunting Race', 'hunting_race', 'attach', 10070, 0, '{}',
     '{"minimum_level": 60, "levels_below": 10, "minimum_kills": 500}', 1, true, 'guessed',
     'K233 (1): the most kills of monsters that fit the level; the lowest level, the distance and the least number of kills are our own');

-- A server that was down on Monday starts the race late; it ends with the week.
INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, weekday_mask, start_minute_of_day, channel_scope, missed_start, is_enabled, row_status, row_basis)
VALUES
    (-36, 1, 'weekly', 1, 0, 'all', 'run_late', true, 'guessed', 'K233 (1): a week; that it begins on Monday at 00:00 is our own');

-- The prizes of K247 (3): 3, 2 and 1 Royal Chests. content.item is imported, so a new database gets these rows from the
-- seed (`ro-import level-spawner`); there this statement finds no item.
INSERT INTO content.event_completion_reward
    (event_id, reward_number, result, minimum_rank, maximum_rank, item_id, amount, duration, remaining_rental_time,
     expiration_time, flag, is_enabled, row_status, row_basis)
SELECT -36, prize.place, 'any', prize.place, prize.place, item.item_id, prize.amount, 0, 0, 0, 0, true, 'guessed',
       'K247 (3): prizes of the weekly hunting race for the first three'
FROM (VALUES (1::smallint, 3), (2::smallint, 2), (3::smallint, 1)) AS prize(place, amount)
JOIN content.item AS item ON item.item_id = 385054000;

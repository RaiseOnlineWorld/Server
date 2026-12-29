-- P9-442 (Phase 6 Task 18): the first day of a month of the action points becomes a mechanic setting, read by
-- PointCalendar with the daily reset and the server's zone, with the value the code held until now.
-- docs/data/tables/mechanic_setting.md section 2.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('SeasonResetDayOfMonth', 1, 'count', 'observed', 'patch notes 11.0.3: the action points start again on the first of every month', 'the day of the month a month of the action points starts on, at the daily reset; 1 to 28');

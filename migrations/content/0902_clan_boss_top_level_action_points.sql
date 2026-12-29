-- K386 (controller ruling, following K351): the action points a clan needs for the clan boss of the highest level
-- become a mechanic setting, read by the clan boss desk, with the value the code held until now (guessed).
-- docs/data/tables/mechanic_setting.md section 2.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('ClanBossTopLevelActionPoints', 10000, 'count', 'guessed', 'patch notes 11.0.3 and 14.0.0: the clan boss has the level of the clan; the highest level needs action points (the number 10,000 is ours, K386)', 'the action points a clan needs for the clan boss of the highest level; a clan of the highest grade with fewer meets the level below it');

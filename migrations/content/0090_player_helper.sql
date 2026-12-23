-- Phase 4 Task 33 (K211; user, 2026-12-22): where the ROW Assistant may run and its daily free time.
--
-- zone_channel_rule: IsRowEnable is "the assistant may run on this channel". Observed in zoneChannelInfo
-- and CurrentChannelSpesificRules of the official sessions of 2026-12-06, 2026-12-10 and 2026-12-12
-- (docs/data/tables/zone_channel_rule.md section 7); every other flag was false. Lunaskar 2 was seen on
-- the smaller official server only. A channel without a row has the flag false, as Lunaskar 1 and
-- Haddar 1 were observed.

INSERT INTO content.zone_channel_rule
    (zone_id, channel_id, is_row_enable, is_crafting_disabled, is_fishing_disabled, is_all_drop_disabled, is_item_drop_disabled, is_gold_drop_disabled)
VALUES
    (2000, 2, true, false, false, false, false, false),
    (2000, 3, true, false, false, false, false, false),
    (2000, 4, true, false, false, false, false, false),
    (2000, 5, true, false, false, false, false, false),
    (2000, 7, true, false, false, false, false, false),
    (3000, 3, true, false, false, false, false, false),
    (3000, 4, true, false, false, false, false, false),
    (3000, 5, true, false, false, false, false, false),
    (3000, 7, true, false, false, false, false, false),
    (3000, 8, true, false, false, false, false, false),
    (6000, 1, true, false, false, false, false, false),
    (7000, 1, true, false, false, false, false, false),
    (7000, 2, true, false, false, false, false, false),
    (7000, 3, true, false, false, false, false, false),
    (7000, 4, true, false, false, false, false, false),
    (7000, 5, true, false, false, false, false, false),
    (7000, 6, true, false, false, false, false, false),
    (7000, 7, true, false, false, false, false, false),
    (7000, 8, true, false, false, false, false, false),
    (7000, 9, true, false, false, false, false, false),
    (7000, 10, true, false, false, false, false, false);

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('HelperFreeDailyMinutes', 120, 'count', 'guessed', 'K211 (user, 2026-12-22): 2 hours a day for premium players; the captured 117 minutes left beside 205 seconds used fit 120', 'the free minutes of the ROW Assistant a player with a premium other than Elite gets per daily period; the premium''s own hours count instead where its row has any');

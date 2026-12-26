-- Phase 7 Tasks 28 and 30: the prices, prizes and chances the user decided (K247 (1) and (2)). Rows only; table documents:
-- docs/data/tables/spin_board_group.md, spin_board_item.md, lucky_draw.md, lucky_draw_cost.md, lucky_draw_reward.md.
-- The rows are the operator's: a game master changes them, no code names them.

-- The wheel of 5,000,000 gold. Number 5 is the wheel the client's window pays with gold: it shows the picture of the
-- coins and the player's gold beside it; 1 to 4 show a number of keys. The three wheels of the client's assets stay off.
INSERT INTO content.spin_board_group (group_type, group_name, price_type, price, required_empty_weight, requires_premium, required_level, daily_spin_limit, is_enabled)
VALUES (5, 'Coin Spin', 1, 5000000, 0, false, 80, 50, true);

-- The rewards of the publisher (PN 11.0.4), one piece each. It never published the chances, so they are guessed:
-- scrolls 60 %, Nyra items and enhancers 25 %, Royal and Celestial Chest 10 %, cloak, crystal and charm 5 %.
-- The enhancer is one reward in three strengths, which share its chance.
INSERT INTO content.spin_board_item (group_type, item_number, item_id, item_count, duration, drop_weight)
VALUES
    (5, 1, 800021000, 1, NULL, 1500),
    (5, 2, 800024000, 1, NULL, 1500),
    (5, 3, 800023000, 1, NULL, 1500),
    (5, 4, 800027000, 1, NULL, 1500),
    (5, 5, 385165000, 1, NULL, 833),
    (5, 6, 385166000, 1, NULL, 833),
    (5, 7, 379262000, 1, NULL, 278),
    (5, 8, 379263000, 1, NULL, 278),
    (5, 9, 379264000, 1, NULL, 278),
    (5, 10, 385054000, 1, NULL, 500),
    (5, 11, 385058000, 1, NULL, 500),
    (5, 12, 810650000, 1, NULL, 167),
    (5, 13, 385064000, 1, NULL, 167),
    (5, 14, 379258000, 1, NULL, 166);

-- One draw for each schedule of the event -7, which the level-spawner seed numbers in the order of the client's calendar:
-- 1 = 14:30, 2 = 19:00, 3 = 21:00, 4 = 01:00. The draw of 21:00 is the recorded one; 10 tickets, the prizes of 19:00 and
-- the 60 minutes are guessed. An operator's own draw (no schedule) is not set up.
INSERT INTO content.lucky_draw (lucky_draw_id, title, schedule_number, ticket_cooldown_seconds, minimum_participants, maximum_participants, maximum_tickets_per_player, duration_minutes, is_enabled)
VALUES
    (1, 'Lucky Draw (14:30)', 1, 10, 1, 10000, 10, 60, true),
    (2, 'Lucky Draw (19:00)', 2, 10, 1, 10000, 10, 60, true),
    (3, 'Lucky Draw (21:00)', 3, 10, 1, 10000, 10, 60, true),
    (4, 'Lucky Draw (01:00)', 4, 10, 1, 10000, 10, 60, true);

-- 900000000 = gold, 508210007 = Kill Coin.
INSERT INTO content.lucky_draw_cost (lucky_draw_id, line_number, item_id, item_count)
VALUES
    (1, 1, 900000000, 10000),
    (2, 1, 900000000, 100000),
    (3, 1, 900000000, 500000),
    (3, 2, 508210007, 50),
    (4, 1, 900000000, 10000);

-- Every prize is one Nyra Container and is won by one player.
INSERT INTO content.lucky_draw_reward (lucky_draw_id, group_number, line_number, item_id, item_count)
SELECT draw.id, prize.number, 1, 385166000, 1
FROM (VALUES (1, 10), (2, 30), (3, 70), (4, 10)) AS draw(id, prizes)
CROSS JOIN LATERAL generate_series(1, draw.prizes) AS prize(number);

-- A new database gets the schedules switched on from the seed (`ro-import level-spawner`); there this finds no row.
UPDATE content.event_schedule
SET is_enabled = true,
    row_basis = replace(row_basis, 'seeded disabled (decision 6)', 'on (K247 (1))')
WHERE event_id = -7 AND calendar_event_key IS NOT NULL;

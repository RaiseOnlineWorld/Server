-- Phase 3 Task 35 (K162, 2026-12-15): npc_stat.attack_delay of the Phase 3 monsters, data only.
--
-- The AI swings a monster at its attack_delay, read as milliseconds (register row "npc_stat.attack_delay
-- is read as milliseconds"); a row without it never swings (gap G-P3-141, closed by this migration).
-- Observed: the median gap between two hits of one monster on the observation priest in the official
-- session of 2026-12-12 (official-session-mining.md section 6; the attacker of a hit is the monster
-- whose s2c 0x26 montage precedes it): Mountain Harpie 70002 1240 ms (n 148), Stalker 40038 1170 ms,
-- Bandit Mage 40039 1520 ms. Guessed: every other monster of content 0035 1240 ms (Mountain Harpie's,
-- the middle of the three). The user approved both (K162). Every value gets its status row
-- (R-PROTO-10).

UPDATE content.npc_stat AS s SET attack_delay = v.attack_delay
FROM (VALUES
    (40038, 1170.0),
    (40039, 1520.0),
    (70002, 1240.0)
) AS v (npc_id, attack_delay)
WHERE s.npc_id = v.npc_id;

UPDATE content.npc_stat SET attack_delay = 1240.0 WHERE npc_id IN (
    20002, 20114, 20115, 20116, 20117, 40001, 40002, 40003, 40004, 40005, 40006, 40007,
    40008, 40009, 40010, 40011, 40012, 40013, 40014, 40015, 40016, 40017, 40018, 40019,
    40020, 40021, 40022, 40023, 40024, 40025, 40026, 40027, 40028, 40029, 40030, 40031,
    40032, 40033, 40034, 40035, 40036, 40037, 40040, 40041, 40042, 40043, 40044, 40045,
    40046, 40047, 40048, 40049, 40050, 40051, 40052, 40053, 40054, 40055, 40056, 40057,
    40058, 40059, 40060, 40061, 40064, 52001, 52002, 52003, 52004, 52005, 52006, 52007,
    52008, 52009, 52010, 52011, 52012, 52013, 52014, 52015, 52016, 52017, 52018, 52019,
    52020, 52021, 52022, 52023, 55001, 55002, 55005, 55006, 55007, 55008, 55009, 70003,
    505050, 505051, 505052
);

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at) VALUES
    (40038, 'attack_delay', 'observed', 'K162 observed: Stalker 1170 ms, the median gap between two of its hits on the observation priest (15 hits), official session 2026-12-12 (official-session-mining.md section 6)', TIMESTAMPTZ '2026-12-15 00:00:00+00'),
    (40039, 'attack_delay', 'observed', 'K162 observed: Bandit Mage 1520 ms, the median gap between two of its hits on the observation priest (7 hits), official session 2026-12-12 (official-session-mining.md section 6)', TIMESTAMPTZ '2026-12-15 00:00:00+00'),
    (70002, 'attack_delay', 'observed', 'K162 observed: Mountain Harpie 1240 ms, the median gap between two of its hits on the observation priest (n 148), official session 2026-12-12 (official-session-mining.md section 6)', TIMESTAMPTZ '2026-12-15 00:00:00+00');

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT npc_id, 'attack_delay', 'guessed', 'K162 guessed: 1240 ms, Mountain Harpie''s observed interval (the middle of the three observed monsters) for every other Phase 3 monster', TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM unnest(ARRAY[
    20002, 20114, 20115, 20116, 20117, 40001, 40002, 40003, 40004, 40005, 40006, 40007,
    40008, 40009, 40010, 40011, 40012, 40013, 40014, 40015, 40016, 40017, 40018, 40019,
    40020, 40021, 40022, 40023, 40024, 40025, 40026, 40027, 40028, 40029, 40030, 40031,
    40032, 40033, 40034, 40035, 40036, 40037, 40040, 40041, 40042, 40043, 40044, 40045,
    40046, 40047, 40048, 40049, 40050, 40051, 40052, 40053, 40054, 40055, 40056, 40057,
    40058, 40059, 40060, 40061, 40064, 52001, 52002, 52003, 52004, 52005, 52006, 52007,
    52008, 52009, 52010, 52011, 52012, 52013, 52014, 52015, 52016, 52017, 52018, 52019,
    52020, 52021, 52022, 52023, 55001, 55002, 55005, 55006, 55007, 55008, 55009, 70003,
    505050, 505051, 505052
]) AS g (npc_id);

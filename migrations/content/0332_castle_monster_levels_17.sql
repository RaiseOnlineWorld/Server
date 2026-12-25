-- Phase 5 Task 1c (the switch to client 17.0.0) with the fill rule of Task 6 (K161, npc_stat.md section 7): content 0111
-- took rule r1 (the lowest MinLevel of a monster's kill quests + 4) from the quests of client build 2026-12-04. The server
-- serves client build 2026-12-17 since the switch (K248), whose Haddar quests ask for other levels: six castle monsters
-- get the rule's level of the new quests and every value the rule derives from it (r2, r3, r6, r7, r8, r9, r10);
-- attack and defence are the generated K244 (3) values (content 9008), not r4 and r5.
-- 70011 keeps its observed level; 70034 (r1a before) has a kill quest now, of level 60: its row stays (64), its basis
-- names r1. Data only, guessed as before; a row an operator or a measurement changed since stays (old level checked).
-- The generated official values (data/official-values, content 9001 on) give attack and defence by K244 (3) at the new
-- levels: generated again after this file.

UPDATE content.npc_stat AS s
SET level = v.level, maximum_health = v.maximum_health, maximum_mana = v.maximum_mana, hit_rate = v.hit_rate, evade_rate = v.evade_rate, fire_resistance = v.fire_resistance, cold_resistance = v.cold_resistance, lightning_resistance = v.lightning_resistance, magic_resistance = v.magic_resistance, disease_resistance = v.disease_resistance, poison_resistance = v.poison_resistance, experience = v.experience, money = v.money
FROM (VALUES
    (70004, 64, 71, 32796, 6347, 172, 314, 275, 275, 275, 275, 275, 275, 11445.0, 1956.0),
    (70005, 64, 69, 27084, 5863, 163, 300, 267, 267, 267, 267, 267, 267, 9452.0, 1900.0),
    (70010, 64, 74, 43700, 7151, 186, 337, 287, 287, 287, 287, 287, 287, 15251.0, 2038.0),
    (70016, 69, 74, 43700, 7151, 186, 337, 287, 287, 287, 287, 287, 287, 15251.0, 2038.0),
    (70029, 74, 80, 77589, 9074, 215, 383, 310, 310, 310, 310, 310, 310, 27078.0, 2204.0),
    (70032, 74, 80, 77589, 9074, 215, 383, 310, 310, 310, 310, 310, 310, 27078.0, 2204.0)
) AS v (npc_id, old_level, level, maximum_health, maximum_mana, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, experience, money)
WHERE s.npc_id = v.npc_id AND s.level = v.old_level;

UPDATE content.npc_stat_value_status AS t
SET value_basis = v.value_basis
FROM (VALUES
    (70004, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 67 + 4 (Haddar/Kesme/SweepingHarpies, client build 2026-12-17)'),
    (70005, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 65 + 4 (Haddar/Kesme/DefeatWingedMaidens, client build 2026-12-17)'),
    (70010, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 70 + 4 (Haddar/Kesme/DefeatUndeadKings, client build 2026-12-17)'),
    (70016, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 70 + 4 (Haddar/Kesme/DefeatGravecrawlers, client build 2026-12-17)'),
    (70029, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 76 + 4 (Haddar/Repeatable/RepeatableXA, client build 2026-12-17)'),
    (70032, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 76 + 4 (Haddar/Repeatable/RepeatablePD, client build 2026-12-17)'),
    (70034, 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 60 + 4 (Haddar/Repeatable/RepeatableUD, client build 2026-12-17; before it r1a)')
) AS v (npc_id, value_basis)
WHERE t.npc_id = v.npc_id AND t.column_name = 'level';

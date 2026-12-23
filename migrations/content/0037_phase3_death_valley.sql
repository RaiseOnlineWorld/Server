-- Phase 3 Task 35 fix round 1 (K161, K162; 2026-12-15): the Death Valley monsters, stored disabled.
--
-- K161 approved Death Valley's 38 monster types "added disabled if the content model has a way to
-- disable them". It has one: spawn_group.is_enabled, which the spawn loader and the spawnable report
-- honour (ro-content load/spawn.rs, spawn_report.rs). The spawn seed (ro-import level-spawner) sets a
-- group's is_enabled only when it creates the group: it compares a group by level_path alone and never
-- overwrites the switch (level_spawner/seed_row.rs, diff.rs), and a zone link whose group already
-- exists must exist too, or the seed reports it missing. So this migration writes the Death Valley
-- level group disabled together with its zone 6000 link, before or after the seed: on a fresh
-- database the seed finds both "same" and adds the points, entries and locations to the disabled
-- group; on a seeded database the upsert switches the group off. The header of content 0035 states
-- the opposite ("no switch a content migration can set"); that statement is wrong and is corrected
-- here and in npc_stat.md section 7 (0035 itself is left unchanged, R-DATA-3).
--
-- The 38 npc_stat rows are the approval table's (section 6, generated from its rows, never edited by
-- hand): 30 values each by the fill rule of npc_stat.md section 7, all guessed (nothing of Death
-- Valley was observed), and attack_delay 1240 ms guessed (K162: every other Phase 3 monster). With
-- the group disabled no Death Valley monster spawns in Phase 3 (gap G-P3-140); an operator who
-- enables the group gets every monster of its field slots and boss points combat-ready. The time-boss
-- and hour-window groups of the level are untouched (their events stay disabled).

INSERT INTO content.spawn_group (spawn_group_code, level_path, description, channel_number, is_enabled, row_status, row_basis)
VALUES ('L_IsleOfConquest_Revize/level', '/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'spawners of /Game/Maps/DeathValley/L_IsleOfConquest_Revize (seed level_spawner)', NULL, false, 'guessed',
    'server: new; grouping of the seed level_spawner (spawn_group.md); disabled by K161 (content 0037): the Death Valley monsters were never observed')
ON CONFLICT (spawn_group_code) DO UPDATE SET is_enabled = false;

INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, channel_number, row_status, row_basis)
VALUES (6000, 'L_IsleOfConquest_Revize/level', '/Game/Maps/DeathValley/L_IsleOfConquest_Revize', NULL, 'guessed',
    'server: new; content.zone_map row (6000, /Game/Maps/DeathValley/L_IsleOfConquest_Revize) of 14f; zone_spawn_group.md')
ON CONFLICT DO NOTHING;

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (60004, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 25, 0, 74, 74, 0, 1240.0),
    (60005, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 25, 0, 74, 74, 0, 1240.0),
    (60008, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 28, 0, 74, 74, 0, 1240.0),
    (60011, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 28, 0, 74, 74, 0, 1240.0),
    (60020, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 23, 0, 74, 74, 0, 1240.0),
    (60025, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 23, 0, 74, 74, 0, 1240.0),
    (62001, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 0.0, 0.0, 0, 0, 0, 0, 74, 74, 0, 1240.0),
    (62007, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 5858.0, 1763.0, 0, 0, 13, 0, 74, 74, 0, 1240.0),
    (62015, 64, 16786, 4807, 1839, 355, 141, 265, 248, 248, 248, 248, 248, 248, 0, 0, 0, 0, 0, 0, 0, 0, 0.0, 0.0, 0, 0, 0, 0, 74, 74, 0, 1240.0),
    (60006, 65, 18471, 5002, 2024, 360, 146, 272, 252, 252, 252, 252, 252, 252, 0, 0, 0, 0, 0, 0, 0, 0, 6446.0, 1790.0, 0, 0, 24, 0, 75, 75, 0, 1240.0),
    (60007, 65, 18471, 5002, 2024, 360, 146, 272, 252, 252, 252, 252, 252, 252, 0, 0, 0, 0, 0, 0, 0, 0, 6446.0, 1790.0, 0, 0, 24, 0, 75, 75, 0, 1240.0),
    (60012, 65, 18471, 5002, 2024, 360, 146, 272, 252, 252, 252, 252, 252, 252, 0, 0, 0, 0, 0, 0, 0, 0, 6446.0, 1790.0, 0, 0, 20, 0, 75, 75, 0, 1240.0),
    (60013, 65, 18471, 5002, 2024, 360, 146, 272, 252, 252, 252, 252, 252, 252, 0, 0, 0, 0, 0, 0, 0, 0, 6446.0, 1790.0, 0, 0, 20, 0, 75, 75, 0, 1240.0),
    (60009, 69, 27084, 5863, 2968, 383, 163, 300, 267, 267, 267, 267, 267, 267, 0, 0, 0, 0, 0, 0, 0, 0, 9452.0, 1900.0, 0, 0, 23, 0, 79, 79, 0, 1240.0),
    (60010, 69, 27084, 5863, 2968, 383, 163, 300, 267, 267, 267, 267, 267, 267, 0, 0, 0, 0, 0, 0, 0, 0, 9452.0, 1900.0, 0, 0, 23, 0, 79, 79, 0, 1240.0),
    (60014, 69, 27084, 5863, 2968, 383, 163, 300, 267, 267, 267, 267, 267, 267, 0, 0, 0, 0, 0, 0, 0, 0, 9452.0, 1900.0, 0, 0, 23, 0, 79, 79, 0, 1240.0),
    (60015, 69, 27084, 5863, 2968, 383, 163, 300, 267, 267, 267, 267, 267, 267, 0, 0, 0, 0, 0, 0, 0, 0, 9452.0, 1900.0, 0, 0, 24, 0, 79, 79, 0, 1240.0),
    (60018, 69, 27084, 5863, 2968, 383, 163, 300, 267, 267, 267, 267, 267, 267, 0, 0, 0, 0, 0, 0, 0, 0, 9452.0, 1900.0, 0, 0, 13, 0, 79, 79, 0, 1240.0),
    (60016, 71, 32796, 6347, 3594, 394, 172, 314, 275, 275, 275, 275, 275, 275, 0, 0, 0, 0, 0, 0, 0, 0, 11445.0, 1956.0, 0, 0, 31, 0, 81, 81, 0, 1240.0),
    (60017, 72, 36089, 6605, 3954, 399, 176, 322, 279, 279, 279, 279, 279, 279, 0, 0, 0, 0, 0, 0, 0, 0, 12595.0, 1983.0, 0, 0, 31, 0, 82, 82, 0, 1240.0),
    (70033, 79, 70509, 8721, 7726, 438, 210, 375, 306, 306, 306, 306, 306, 306, 0, 0, 0, 0, 0, 0, 0, 0, 24607.0, 2176.0, 0, 0, 24, 0, 89, 89, 0, 1240.0),
    (20008, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20101, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 0, 255, 98, 98, 0, 1240.0),
    (20102, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20103, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20104, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20105, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20106, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20109, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 9, 255, 98, 98, 0, 1240.0),
    (20208, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 0, 255, 98, 98, 0, 1240.0),
    (20209, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 3, 0, 255, 98, 98, 0, 1240.0),
    (60023, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 14, 0, 98, 98, 0, 1240.0),
    (61001, 88, 166812, 12468, 18280, 488, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 13, 0, 98, 98, 0, 1240.0),
    (20007, 93, 269149, 15206, 29495, 516, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 3, 9, 255, 103, 103, 0, 1240.0),
    (62010, 93, 269149, 15206, 29495, 516, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 12, 0, 103, 103, 0, 1240.0),
    (62011, 93, 269149, 15206, 29495, 516, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 12, 0, 103, 103, 0, 1240.0),
    (62012, 93, 269149, 15206, 29495, 516, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 12, 0, 103, 103, 0, 1240.0),
    (62013, 93, 269149, 15206, 29495, 516, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 12, 0, 103, 103, 0, 1240.0);

-- The status and basis of every value: one line per monster with the basis code of each column, in
-- the column order of the insert above; the codes are listed after it.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM (VALUES
    (60004, ARRAY['d01', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60005, ARRAY['d01', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60008, ARRAY['d01', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60011, ARRAY['d01', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60020, ARRAY['d17', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60025, ARRAY['d17', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62001, ARRAY['d17', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd18', 'd19', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62007, ARRAY['d17', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62015, ARRAY['d17', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd18', 'd19', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60006, ARRAY['d20', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60007, ARRAY['d20', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60012, ARRAY['d20', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60013, ARRAY['d20', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60009, ARRAY['d21', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60010, ARRAY['d21', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60014, ARRAY['d21', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60015, ARRAY['d21', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60018, ARRAY['d21', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60016, ARRAY['d22', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60017, ARRAY['d23', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (70033, ARRAY['d24', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20008, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20101, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20102, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20103, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20104, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20105, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20106, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20109, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20208, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20209, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (60023, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (61001, ARRAY['d25', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (20007, ARRAY['d26', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62010, ARRAY['d26', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62011, ARRAY['d26', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62012, ARRAY['d26', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16']),
    (62013, ARRAY['d26', 'd02', 'd03', 'd04', 'd05', 'd06', 'd07', 'd08', 'd08', 'd08', 'd08', 'd08', 'd08', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd09', 'd10', 'd11', 'd12', 'd13', 'd13', 'd13', 'd14', 'd14', 'd15', 'd16'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('d01', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 60 + 4'),
    ('d02', 'guessed', 'K161 guessed, rule r2 (task-35 approval table, npc_stat.md section 7): trunc(exp(3.6048243724837485 + 0.09567952811008364 x level)) in f64, the level fit of the 22 observed monsters'),
    ('d03', 'guessed', 'K161 guessed, rule r3 (task-35 approval table, npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level)) in f64, the level fit of the 22 observed monsters'),
    ('d04', 'guessed', 'K161 guessed, rule r4 (task-35 approval table, npc_stat.md section 7): trunc(maximum_health x 1806 / 16480), the middle damage-per-HP ratio of 9 fitted monsters'),
    ('d05', 'guessed', 'K161 guessed, rule r5 (task-35 approval table, npc_stat.md section 7): trunc(272 x level / 49), the middle defence-per-level ratio of 7 fitted monsters'),
    ('d06', 'guessed', 'K161 guessed, rule r7 (task-35 approval table, npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), guessed (HDKO): the KO 2369 level pattern of the hit rate'),
    ('d07', 'guessed', 'K161 guessed, rule r8 (task-35 approval table, npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), guessed (HDKO): the KO 2369 level pattern of the evade rate'),
    ('d08', 'guessed', 'K161 guessed, rule r6 (task-35 approval table, npc_stat.md section 7): trunc(233 x level / 60), proportional to level through Mountain Harpie''s fitted poison resistance'),
    ('d09', 'guessed', 'K161 guessed, rule r6w (task-35 approval table, npc_stat.md section 7): 0, neutral (no observation needs another value)'),
    ('d10', 'guessed', 'K161 guessed, rule r9 (task-35 approval table, npc_stat.md section 7): trunc(maximum_health x 0.349), the geometric mean of the two observed experience-per-HP ratios'),
    ('d11', 'guessed', 'K161 guessed, rule r10 (task-35 approval table, npc_stat.md section 7): trunc(27.55 x level), the geometric mean of the two observed money-per-level ratios'),
    ('d12', 'guessed', 'K161 guessed, rule r11 (task-35 approval table, npc_stat.md section 7): 0: one roll shared by the loot owner (every observed kill dropped a box, so not below 0)'),
    ('d13', 'guessed', 'K161 guessed, rule r14 (task-35 approval table, npc_stat.md section 7): the client template''s value (content.npc_template, MonsterInfoDb)'),
    ('d14', 'guessed', 'K161 guessed, rule r12 (task-35 approval table, npc_stat.md section 7): level + 10 (the six zero-reward observations allow any offset 0 .. 18)'),
    ('d15', 'guessed', 'K161 guessed, rule r13 (task-35 approval table, npc_stat.md section 7): 0: the client derives it from title only with the runtime switch 0x14C48DF4C on (compiled 0)'),
    ('d16', 'guessed', 'K162 guessed: 1240 ms, Mountain Harpie''s observed interval (the middle of the three observed monsters) for every other Phase 3 monster'),
    ('d17', 'guessed', 'K161 guessed, rule r1a (task-35 approval table, npc_stat.md section 7): no kill quest, not a boss: the lowest r1 level of its map (Death Valley 64)'),
    ('d18', 'guessed', 'K161 guessed, rule r9x (task-35 approval table, npc_stat.md section 7): 0: the two seasonal Death Valley monsters (Santa Claus, Ramadan Drummer) give no experience'),
    ('d19', 'guessed', 'K161 guessed, rule r10x (task-35 approval table, npc_stat.md section 7): 0: the two seasonal Death Valley monsters (Santa Claus, Ramadan Drummer) give no gold'),
    ('d20', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 61 + 4'),
    ('d21', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 65 + 4'),
    ('d22', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 67 + 4'),
    ('d23', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 68 + 4'),
    ('d24', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 75 + 4'),
    ('d25', 'guessed', 'K161 guessed, rule r1 (task-35 approval table, npc_stat.md section 7): lowest MinLevel of the monster''s kill quests (client quest assets, KillTasks) + 4, the lower middle of the gap on the 20 observed monsters with a kill quest; here lowest kill-quest MinLevel 84 + 4'),
    ('d26', 'guessed', 'K161 guessed, rule r1b (task-35 approval table, npc_stat.md section 7): a boss point without a kill quest: the highest level of its map + 5 (Death Valley 88 + 5 = 93)')
) AS b (code, value_status, value_basis) ON b.code = c.code;

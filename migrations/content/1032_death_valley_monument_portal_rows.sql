-- Phase 11 BATCH17-A, K415 (10) (user, 2026-12-30): Death Valley's Monument of Fate (Nation Crystal 65001) and its
-- three portals (Acid/Toxic 65014, Lava 65015, Void 65016) spawn now as persistent guessed spawns (ro-game npc::spawn),
-- so they need combat values; they had no npc_stat row. Each row is the row of npc_stat.md section 7 (the values of
-- tools/monster-calibration/dungeon_rows.py `values`: K244 (3) attack and defence, K242 (5) no drop level limit), the
-- K400 calibration (9NNN_monster_calibration) then fits every value nobody measured, as for every hand-written row.
-- Level 93 by rule r1b (npc_stat.md section 7): a boss point without a kill quest takes the highest level of its map
-- + 5 (Death Valley 93); the monument and the portals stand on boss points (`bossPoint_C`, RE A8). Title, family and
-- rank are the client template's (MonsterInfoDb: 0, 0, 0). Every value is guessed. A row that already exists stops the
-- migration: nothing is overwritten.

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (65001, 93, 269149, 15206, 3089, 678, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (65014, 93, 269149, 15206, 3089, 678, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (65015, 93, 269149, 15206, 3089, 678, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (65016, 93, 269149, 15206, 3089, 678, 285, 491, 361, 361, 361, 361, 361, 361, 0, 0, 0, 0, 0, 0, 0, 0, 93933.0, 2562.0, 0, 0, 0, 0, 0, 0, 0, 1240.0);

-- The status, basis and day of every value: the basis codes of each row in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, b.recorded_at::timestamptz
FROM (VALUES
    (65001, ARRAY['b01', 'd05', 'd06', 'd07', 'd08', 'd09', 'd10', 'd11', 'd11', 'd11', 'd11', 'd11', 'd11', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd13', 'd14', 'd15', 'd16', 'd16', 'd16', 'd17', 'd17', 'd18', 'd19']),
    (65014, ARRAY['b01', 'd05', 'd06', 'd07', 'd08', 'd09', 'd10', 'd11', 'd11', 'd11', 'd11', 'd11', 'd11', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd13', 'd14', 'd15', 'd16', 'd16', 'd16', 'd17', 'd17', 'd18', 'd19']),
    (65015, ARRAY['b01', 'd05', 'd06', 'd07', 'd08', 'd09', 'd10', 'd11', 'd11', 'd11', 'd11', 'd11', 'd11', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd13', 'd14', 'd15', 'd16', 'd16', 'd16', 'd17', 'd17', 'd18', 'd19']),
    (65016, ARRAY['b01', 'd05', 'd06', 'd07', 'd08', 'd09', 'd10', 'd11', 'd11', 'd11', 'd11', 'd11', 'd11', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd12', 'd13', 'd14', 'd15', 'd16', 'd16', 'd16', 'd17', 'd17', 'd18', 'd19'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('b01', 'guessed', 'K161 guessed, rule r1b (npc_stat.md section 7): a boss point without a kill quest; the highest level of Death Valley + 5 = 93 (K415 (10), content 1032)', '2026-12-30 00:00:00+00'),
    ('d05', 'guessed', 'K161 guessed, rule r2 (npc_stat.md section 7): trunc(exp(3.6048243724837485 + 0.09567952811008364 x level)) in f64', '2026-12-30 00:00:00+00'),
    ('d06', 'guessed', 'K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level)) in f64', '2026-12-30 00:00:00+00'),
    ('d07', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(0.227 x level^2.10), never measured; K245 (4): a boss takes the standard rule', '2026-12-30 00:00:00+00'),
    ('d08', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(7.99 x level^0.98), never measured; K245 (4): a boss takes the standard rule', '2026-12-30 00:00:00+00'),
    ('d09', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern', '2026-12-30 00:00:00+00'),
    ('d10', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern', '2026-12-30 00:00:00+00'),
    ('d11', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', '2026-12-30 00:00:00+00'),
    ('d12', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', '2026-12-30 00:00:00+00'),
    ('d13', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)', '2026-12-30 00:00:00+00'),
    ('d14', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)', '2026-12-30 00:00:00+00'),
    ('d15', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner', '2026-12-30 00:00:00+00'),
    ('d16', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template, MonsterInfoDb of build 2026-12-23)', '2026-12-30 00:00:00+00'),
    ('d17', 'guessed', 'K242 (5) guessed (npc_stat.md section 7, content 0161): 0, no limit; the rules by level difference are in code', '2026-12-30 00:00:00+00'),
    ('d18', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off', '2026-12-30 00:00:00+00'),
    ('d19', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval', '2026-12-30 00:00:00+00')
) AS b (code, value_status, value_basis, recorded_at) ON b.code = c.code;

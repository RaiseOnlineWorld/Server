-- Phase 5 Task 6 (K161 fill rule, K268, 2026-12-23): the npc_stat rows of the two Christmas monsters of client
-- 17.0.0, Snowman 62002 and Chestmunch 62006, which had none. Data only.
--
-- Their level, HP and MP were read from the server's monster entries in the official recording of 2026-12-22
-- (client 17.0.0, 15 entries each): observed. Every other value follows npc_stat.md section 7 and is guessed;
-- title, family type and rank are the client template's (62002: 0, 0, 0; 62006: 0, 13, 0). The generated
-- migrations after this one (tools/capture-content) give attack and defence by the rule of K244 (3) and the
-- Snowman its measured swing interval. The Snowman takes a fixed 20 per hit officially (docs/phase-5/
-- monster-stats-measured.md section 2.1), which no column of this row expresses. A row that already exists
-- stops the migration: nothing is overwritten.

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (62002, 70, 200, 25, 21, 388, 167, 307, 271, 271, 271, 271, 271, 271, 0, 0, 0, 0, 0, 0, 0, 0, 69.0, 1928.0, 0, 0, 0, 0, 80, 80, 0, 1240.0),
    (62006, 70, 200, 25, 21, 388, 167, 307, 271, 271, 271, 271, 271, 271, 0, 0, 0, 0, 0, 0, 0, 0, 69.0, 1928.0, 0, 0, 13, 0, 80, 80, 0, 1240.0);

-- The status and basis of every value: the basis codes of each row in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-22 00:00:00+00'
FROM (VALUES
    (62002, ARRAY['c01', 'c01', 'c01', 'c02', 'c03', 'c04', 'c05', 'c06', 'c06', 'c06', 'c06', 'c06', 'c06', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c08', 'c09', 'c10', 'c11', 'c11', 'c11', 'c12', 'c12', 'c13', 'c14']),
    (62006, ARRAY['c01', 'c01', 'c01', 'c02', 'c03', 'c04', 'c05', 'c06', 'c06', 'c06', 'c06', 'c06', 'c06', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c07', 'c08', 'c09', 'c10', 'c11', 'c11', 'c11', 'c12', 'c12', 'c13', 'c14'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('c01', 'observed', 'observed: s2c 0x03/0x05 monster entry, official recording of 2026-12-22 with client 17.0.0, 15 entries each (tools/monster-stats; level, HP, MP)'),
    ('c02', 'guessed', 'K161 guessed, rule r4 (npc_stat.md section 7): trunc(maximum_health x 1806 / 16480)'),
    ('c03', 'guessed', 'K161 guessed, rule r5 (npc_stat.md section 7): trunc(272 x level / 49)'),
    ('c04', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern'),
    ('c05', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern'),
    ('c06', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)'),
    ('c07', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral'),
    ('c08', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)'),
    ('c09', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)'),
    ('c10', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner'),
    ('c11', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client templates value (content.npc_template)'),
    ('c12', 'guessed', 'K161 guessed, rule r12 (npc_stat.md section 7): level + 10'),
    ('c13', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off'),
    ('c14', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpies observed interval')
) AS b (code, value_status, value_basis) ON b.code = c.code;

-- Phase 5 Task 5b, package 2 (K219 (2), docs/phase-5/maps.md): Sevenfold, zone 7500, prepared and closed. Data only.
--
-- The zone row (baseline), its only level L_SevenFold as default and its spawn group (spawn seed) are there already.
-- The zone is closed: its entry is the world event of Phase 7 (the winning clan, then the nations), so it gets no
-- endpoint in the development rows; docs/tools/game-servers.md has the rows an operator adds to open it (endpoint 12).
-- Landing (content 0300, guessed): PlayerTown5_0 (El Morad) and PlayerTown6_1 (Karus) carry LevelNumber 21, the
-- four Death Valley copies (CzHumanGate*, CzKarusTown*) 6000; three of those four stand outside the ground data
-- (docs/phase-5/maps.md section 3a), so the two points of 21 are the landing.
--
-- The npc_stat rows of its 8 monsters (84001 .. 84008, one body in each of the 47 field slots), which had none.
-- Every value follows npc_stat.md section 7, but for attack and defence (K244 (3)) and the drop level limits
-- (K242 (5)), and is guessed. No monster of the map has a kill quest, so r1a has no level of the map to take: the
-- level is the lowest MinLevel of the two quests that need the zone, + 4 (rule r1z, npc_stat.md section 9).
-- Drops need no migration: `ro-import copy-drops` gives 84001 .. 84007 their client lists (three slots each) with
-- the K172 placeholder chances; 84008 has none. A row that already exists stops the migration: nothing is overwritten.

UPDATE content.zone_map
SET landing_level_number = 21,
    row_basis = row_basis || '; landing LevelNumber 21 (guessed): PlayerTown5_0 and PlayerTown6_1; the 6000 copies '
        'of Death Valley mostly stand outside the ground (content 0304)'
WHERE zone_id = 7500 AND level_path = '/Game/Maps/SevenFold/L_SevenFold';

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (84001, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84002, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84003, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84004, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84005, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84006, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84007, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0),
    (84008, 88, 166812, 12468, 2750, 642, 257, 448, 341, 341, 341, 341, 341, 341, 0, 0, 0, 0, 0, 0, 0, 0, 58217.0, 2424.0, 0, 0, 0, 0, 0, 0, 0, 1240.0);

-- The status and basis of every value: the basis codes of each row in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-23 00:00:00+00'
FROM (VALUES
    (84001, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84002, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84003, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84004, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84005, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84006, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84007, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16']),
    (84008, ARRAY['s01', 's02', 's03', 's05', 's06', 's08', 's09', 's10', 's10', 's10', 's10', 's10', 's10', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's11', 's12', 's13', 's14', 's15', 's15', 's15', 's07', 's07', 's04', 's16'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('s01', 'guessed', 'K161 guessed, rule r1z (npc_stat.md section 9): no monster of the map has a kill quest, so r1a has no level; the lowest MinLevel of the quests that need the zone (NeedZones 7500: AyazAtaLunaskar, AyazAtaProtean) + 4; here 84 + 4'),
    ('s02', 'guessed', 'K161 guessed, rule r2 (npc_stat.md section 7): trunc(exp(3.6048243724837485 + 0.09567952811008364 x level)) in f64'),
    ('s03', 'guessed', 'K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level)) in f64'),
    ('s04', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off'),
    ('s05', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(0.227 x level^2.10), never measured'),
    ('s06', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(7.99 x level^0.98), never measured'),
    ('s07', 'guessed', 'K242 (5) guessed (npc_stat.md section 7, content 0161): 0, no limit; the rules by level difference are in code'),
    ('s08', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern'),
    ('s09', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern'),
    ('s10', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)'),
    ('s11', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral'),
    ('s12', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)'),
    ('s13', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)'),
    ('s14', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner'),
    ('s15', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template)'),
    ('s16', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval')
) AS b (code, value_status, value_basis) ON b.code = c.code;

-- K331 (2026-12-25, user: "Gözlenen 1.000.000 HP"): the boss of Narungard's 23:00 event of the New Year (patch 17.0.0,
-- event -26 `santa_narungard` of content 0542) is Ayaz Ata 62018 at the level's only spawner, the boss point
-- `BossBloodspiller_0` of the seasonal Santa Claus 62005, in a group of the event's own (`L_Narungard/santa`), so it
-- spawns only while the event runs. Data only. A new database gets the point from the seed (`ro-import
-- level-spawner`, seed.rs SEASONS: the slot's 62005 becomes 62018); a seeded one is changed here.
--
-- 62018 has no row: 62018 and 62020 are the same client row and no level places either (docs/phase-9/
-- research-server-C.md P9-128). Its level and health are those observed of Ayaz Ata 62019 in the official recording
-- of 2026-12-22 (content 0542: level 70, 1,000,000 health), guessed for 62018 (K331). Every other value follows
-- npc_stat.md section 7 at level 70, attack and defence the rule of K244 (3) (bosses too, K245 (4)); title, family
-- type and rank are the client template's (0, 0, 0). A row that already exists stops the migration.

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (62018, 70, 1000000, 6100, 1701, 513, 167, 307, 271, 271, 271, 271, 271, 271, 0, 0, 0, 0, 0, 0, 0, 0, 349000.0, 1928.0, 0, 0, 0, 0, 80, 80, 0, 1240.0);

-- The status and basis of every value: the basis codes in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-25 00:00:00+00'
FROM (VALUES
    (62018, ARRAY['n01', 'n01', 'n02', 'n03', 'n04', 'n05', 'n06', 'n07', 'n07', 'n07', 'n07', 'n07', 'n07', 'n08', 'n08', 'n08', 'n08', 'n08', 'n08', 'n08', 'n08', 'n09', 'n10', 'n11', 'n12', 'n12', 'n12', 'n13', 'n13', 'n14', 'n15'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('n01', 'guessed', 'K331 guessed: Ayaz Ata 62019 as observed in the official recording of 2026-12-22 (content 0542: level 70, 1,000,000 health), taken for 62018'),
    ('n02', 'guessed', 'K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level))'),
    ('n03', 'guessed', 'K244 (3), K245 (4) guessed: 0.227 x level^2.10 at level 70'),
    ('n04', 'guessed', 'K244 (3), K245 (4) guessed: 7.99 x level^0.98 at level 70'),
    ('n05', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern'),
    ('n06', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern'),
    ('n07', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)'),
    ('n08', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral'),
    ('n09', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)'),
    ('n10', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)'),
    ('n11', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner'),
    ('n12', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template)'),
    ('n13', 'guessed', 'K161 guessed, rule r12 (npc_stat.md section 7): level + 10'),
    ('n14', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off'),
    ('n15', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval')
) AS b (code, value_status, value_basis) ON b.code = c.code;

-- The event's group; nothing attaches it to a zone: only the event brings it (as `L_Dorion/christmas`, content 0542).
INSERT INTO content.spawn_group (spawn_group_code, level_path, description, is_enabled, row_status, row_basis) VALUES
    ('L_Narungard/santa', '/Game/Maps/Narungard/L_Narungard', 'New Year: Ayaz Ata at 23:00; only the event santa_narungard brings it', true,
     'guessed', 'server: new; K331, patch 17.0.0: Narungard, daily at 23:00');

INSERT INTO content.event_spawn (event_id, spawn_group_code, action, despawn_on_end, row_status, row_basis) VALUES
    (-26, 'L_Narungard/santa', 'add', false, 'guessed', 'server: new; K331: the group spawns while the run is active, as a time boss (decision 3)');

-- The event has its group now: the operator may start it (docs/data/new-year-event.md); its schedule stays off.
UPDATE content.event_definition SET
    is_enabled = true,
    row_basis = row_basis || '; K331 (content 0552): its group L_Narungard/santa holds Ayaz Ata 62018'
WHERE event_id = -26 AND code = 'santa_narungard';

-- A seeded database: the point moves to the event's group and holds 62018.
UPDATE content.spawn_point SET spawn_group_code = 'L_Narungard/santa'
WHERE level_path = '/Game/Maps/Narungard/L_Narungard'
  AND slot_object_name = 'BossBloodspiller_0'
  AND spawn_group_code = 'L_Narungard/level';

UPDATE content.spawn_point_entry SET
    npc_id = 62018,
    row_status = 'guessed',
    row_basis = row_basis || '; monster: K331: the boss of Narungard''s 23:00 event (patch 17.0.0) is Ayaz Ata 62018 at the level''s Santa Claus point, guessed (content 0552)'
WHERE level_path = '/Game/Maps/Narungard/L_Narungard'
  AND slot_object_name = 'BossBloodspiller_0'
  AND npc_id = 62005;

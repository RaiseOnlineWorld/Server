-- Phase 11 BATCH21-M (user report 2026-12-31: the enemy nation's guard towers of Death Valley did not shoot): the
-- placed guard towers (`AICharacter_ChildKule_C`, SSid 100000; 44 in Death Valley, 26 in Arden Valley, 37 in
-- Sevenfold, 42 in Blood Valley) stand with their level (`SpawnerClass::stands_with_its_level`) and attack the other
-- nation's players inside their area (`ro_game::ai::tower`). Data only; no table or column.
--
-- 1. NPC 100000 gets its combat row. The official server sends a guard tower as a monster entry named `Tower`:
--    level 70, 1,000,000 HP, 2000 MP, nation 1 (`KARUS`), box drop type 0 (26 entries of the Death Valley recording
--    D6A-V, capture full-proxy-20261206-190608, zone TCP port 26000, first frame 15546;
--    docs/phase-3/observation-offline.md section 3, G-P3-01). Attack, defence, hit, evade and resistances follow the
--    rules of npc_stat.md section 7 as content 1032 applies them (K244 (3) attack and defence); no experience, gold
--    or drop (the level's `LootExp`, `LootCoin` and `LootLoyalty` are 0 on every tower, read as no reward: guessed);
--    title, family and rank are the client template's (MonsterInfoDb row 100000: 0, 23, 0); the attack interval is
--    rule r15's 1240 ms; its name is the recorded `Tower`, which the monster entry sends instead of the client
--    template's `Oracle` (K420: the entry prefers npc_stat.name where it is set). A row that already exists stops the
--    migration: nothing is overwritten.
-- 2. A database seeded before this change holds the towers' entries without times (the seed read none), and an
--    untimed entry never stands. `ro-import level-spawner` never changes a row (spawn_point.md section 7), so they take
--    here what the seed now reads (level_spawner/seed.rs, Spawns::Tower): the character's `RespawnTime` 20 s and
--    `OnDeathDisappearTime` 60 s, the values of every tower of build 2026-12-23's export (guessed as a placed pawn's,
--    K390 (3)). The point has no slot and `is_map_npc` false, so a destroyed tower does not come back until the
--    instance starts again, as the level's `ReSpawn` false says (guessed). A new database gets the same from the seed.

INSERT INTO content.npc_stat (npc_id, name, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (100000, 'Tower', 70, 1000000, 2000, 1701, 513, 167, 307, 271, 271, 271, 271, 271, 271, 0, 0, 0, 0, 0, 0, 0, 0, 0.0, 0.0, -1, 0, 23, 0, 0, 0, 0, 1240.0);

-- The status, basis and day of every value: the basis codes in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, b.recorded_at::timestamptz
FROM (VALUES
    (100000, ARRAY['t01', 't01', 't01', 't02', 't03', 't04', 't05', 't06', 't06', 't06', 't06', 't06', 't06', 't07', 't07', 't07', 't07', 't07', 't07', 't07', 't07', 't08', 't08', 't09', 't10', 't10', 't10', 't11', 't11', 't12', 't13'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('t01', 'observed', 'observed: s2c 0x03/0x05 monster entry `Tower` (level 70, maximum HP 1000000 and MP 2000, nation 1, box drop type 0), capture full-proxy-20261206-190608 (D6A-V, Death Valley 1), zone TCP port 26000, first frame 15546, 26 actors (docs/phase-3/observation-offline.md section 3; content 1040)', '2026-12-06 00:00:00+00'),
    ('t02', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(0.227 x level^2.10), never measured (content 1040)', '2026-12-31 00:00:00+00'),
    ('t03', 'guessed', 'K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(7.99 x level^0.98), never measured (content 1040)', '2026-12-31 00:00:00+00'),
    ('t04', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern (content 1040)', '2026-12-31 00:00:00+00'),
    ('t05', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern (content 1040)', '2026-12-31 00:00:00+00'),
    ('t06', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60) (content 1040)', '2026-12-31 00:00:00+00'),
    ('t07', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral (content 1040)', '2026-12-31 00:00:00+00'),
    ('t08', 'guessed', 'guessed: 0, no experience or gold for a guard tower: the level''s LootExp and LootCoin are 0 on every AICharacter_ChildKule_C of build 2026-12-23 (content 1040)', '2026-12-31 00:00:00+00'),
    ('t09', 'guessed', 'guessed: -1, no drops (rule r11''s value for an NPC that drops nothing): no tower drop is recorded and the level gives the tower no loot (content 1040)', '2026-12-31 00:00:00+00'),
    ('t10', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template, MonsterInfoDb row 100000 of build 2026-12-23) (content 1040)', '2026-12-31 00:00:00+00'),
    ('t11', 'guessed', 'K242 (5) guessed (npc_stat.md section 7, content 0161): 0, no limit (content 1040)', '2026-12-31 00:00:00+00'),
    ('t12', 'observed', 'observed: box drop type 0 in the 26 Tower entries of D6A-V (content 1040)', '2026-12-06 00:00:00+00'),
    ('t13', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval; no tower attack is recorded (content 1040)', '2026-12-31 00:00:00+00')
) AS b (code, value_status, value_basis, recorded_at) ON b.code = c.code;

-- The name's status (K420).
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at) VALUES
    (100000, 'name', 'observed', 'observed: the name `Tower` of the 26 s2c 0x03/0x05 monster entries of D6A-V (capture full-proxy-20261206-190608, zone TCP port 26000, first frame 15546); the client template 100000 is `Oracle`; K420: the entry sends npc_stat.name where it is set (content 1040)', '2026-12-06 00:00:00+00');

-- 2. The towers' entries of an older seed take the times the seed now reads. A time the operator set is kept.
UPDATE content.spawn_point_entry AS e SET
    respawn_time_seconds = 20,
    maximum_respawn_time_seconds = 20,
    disappear_time_seconds = 60,
    row_status = 'guessed',
    row_basis = e.row_basis || '; times: the character''s RespawnTime 20 s and OnDeathDisappearTime 60 s, read as a placed pawn''s (K390 (3)); the point never respawns its body (is_map_npc false, the level''s ReSpawn false) (Phase 11 BATCH21-M, content 1040)'
FROM content.spawn_point AS p
WHERE e.level_path = p.level_path AND e.slot_object_name = p.slot_object_name
    AND p.spawner_class = 'AICharacter_ChildKule_C'
    AND e.respawn_time_seconds IS NULL
    AND e.disappear_time_seconds IS NULL;

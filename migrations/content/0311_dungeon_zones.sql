-- Phase 5 Task 5b, package 3 (K219 (2), 2026-12-23): the dungeons with a proven number, prepared as closed zones.
-- Data only. The list and what is guessed: docs/phase-5/maps.md section 6.
--
-- Zones 2500, 8000, 8500, 9000, 16500, 17000 and 17500 (the client's dungeon table DT_DungeonInfoDB) and 16000 (the
-- level's Zone Info only, guessed) already have their zone row and their one default level (content 0000, zone_map
-- level_selection 'only'); their entry is closed by content 0310 and their landing is set by content 0319. Every
-- spawner of these levels is a dungeon, wave or event-room spawner, which Phase 7 owns and which stays off, except
-- the one boss point of L_ClanBoss_5v5: Balrog 21005 (bossSpawner_C BossRazorclaw_0, ZoneID 2500, respawn 129600 s).
-- It gets the row of npc_stat.md section 7 here, so it spawns when the zone boots; every value is guessed.
--
-- Not written here, on purpose: the stats of the monsters of the dungeon spawners (94001 .. 94004, the 79 of
-- L_SwampDungeon, the 57 of L_Svaland, the 112 of L_KalebDungeon, 96001 .. 96006, the 45 of L_SoloDungeon). Their level
-- is the dungeon difficulty's (content.dungeon_difficulty: 74-85 .. 85-85, 80-85 ...), which one npc_stat row cannot
-- hold; they come with the difficulty rule of Phase 7 Task 11a (gap row G-P5-20).

-- Balrog 21005, level 90: rule r1b (a boss point without a kill quest: the highest level of its map + 5; the dungeon
-- table gives 1-85 for every difficulty of 2500). HP, MP, rates, resistances, experience and money by r2, r3, r7, r8,
-- r6, r9, r10; attack and defence by the rule of K244 (3) (tools/capture-content/rules.py; K245: bosses take the
-- standard rule for now); title, family and rank from the client template (npcTitle 0, familyType 24, npcRank 255);
-- both drop-level limits 0 (K242 (5)); attack delay 1240 ms (r15). Computed by the rule, never edited by hand.
INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (21005, 90, 201991, 13498, 2883, 657, 268, 465, 349, 349, 349, 349, 349, 349, 0, 0, 0, 0, 0, 0, 0, 0, 70494.0, 2479.0, 0, 0, 24, 255, 0, 0, 0, 1240.0);

-- The status and basis of every value, in the column order above.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-23 00:00:00+00'
FROM (VALUES
    (21005, ARRAY['b01', 'b02', 'b03', 'b04', 'b05', 'b06', 'b07', 'b08', 'b08', 'b08', 'b08', 'b08', 'b08', 'b09', 'b09', 'b09', 'b09', 'b09', 'b09', 'b09', 'b09', 'b10', 'b11', 'b12', 'b13', 'b13', 'b13', 'b14', 'b14', 'b15', 'b16'])
) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(
    ARRAY['level', 'maximum_health', 'maximum_mana', 'damage', 'defense', 'hit_rate', 'evade_rate', 'fire_resistance', 'cold_resistance', 'lightning_resistance', 'magic_resistance', 'disease_resistance', 'poison_resistance', 'dagger_resistance', 'sword_resistance', 'axe_resistance', 'mace_resistance', 'spear_resistance', 'bow_resistance', 'jamadar_resistance', 'mage_magic_resistance', 'experience', 'money', 'item', 'title', 'family_type', 'npc_rank', 'maximum_gold_drop_level', 'maximum_experience_drop_level', 'box_drop_type', 'attack_delay'],
    r.codes
) AS c (column_name, code)
JOIN (VALUES
    ('b01', 'guessed', 'K161 guessed, rule r1b (npc_stat.md section 7): a boss point without a kill quest, the highest level of its map + 5; here 85 (DT_DungeonInfoDB 2500: 1-85) + 5'),
    ('b02', 'guessed', 'K161 guessed, rule r2 (npc_stat.md section 7): trunc(exp(3.6048243724837485 + 0.09567952811008364 x level)) in f64'),
    ('b03', 'guessed', 'K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level)) in f64'),
    ('b04', 'guessed', 'K244 (3) guessed, the attack rule of tools/capture-content/rules.py: trunc(0.227 x level^2.10); K245: a boss takes the standard rule for now'),
    ('b05', 'guessed', 'K244 (3) guessed, the defence rule of tools/capture-content/rules.py: trunc(7.99 x level^0.98); K245: a boss takes the standard rule for now'),
    ('b06', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern'),
    ('b07', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern'),
    ('b08', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)'),
    ('b09', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0'),
    ('b10', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)'),
    ('b11', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)'),
    ('b12', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0, one shared roll'),
    ('b13', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template (npcTitle 0, familyType 24, npcRank 255)'),
    ('b14', 'guessed', 'K242 (5) guessed: 0, no limit (rule r12 withdrawn, content 0161)'),
    ('b15', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off'),
    ('b16', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval')
) AS b (code, value_status, value_basis) ON b.code = c.code;

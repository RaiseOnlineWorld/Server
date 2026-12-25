-- The npc_stat row of Hexcaller 70037 (Phase 5 Task 19, client build 2026-12-17). Data only.
--
-- Hexcaller is new in client build 2026-12-17: it stands in the spawners of L_HaddarLighlandsNew and L_HagardCastleNew,
-- and the two new quests Haddar/Repeatable/RepeatableIT and Haggard/Repeatable/RepeatableIT ask for it. Without a row it
-- does not fight, so it does not spawn, and both quests could never be finished (docs/phase-5/quest-coverage-17.csv).
-- Written by Phase 5 Task 19 as content 0173 of the build folder; moved into migrations/content as 0175 with the switch
-- to client build 2026-12-17 (Phase 5 Task 1c; 0173 is the gamedb migration). On a database of the older build the row
-- names a monster that build's template does not have, and nothing spawns it.
--
-- Every value is guessed: the fill rule of docs/data/tables/npc_stat.md section 7 at level 74 (the lowest MinLevel of
-- its kill quests, 70, + 4), with attack and defence by the rule of K244 (3) (tools/capture-content/rules.py) and both
-- drop-level limits 0 (K242 (5)). Title, family and rank are the client template's (monster-info of 2026-12-17). It is
-- the row of Paralyzed Dragonkin 70032 (content 0111, also level 74) but for the family and the K244 values. A row that
-- already exists stops the migration: nothing is overwritten.

INSERT INTO content.npc_stat (npc_id, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, disease_resistance, poison_resistance, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, experience, money, item, title, family_type, npc_rank, maximum_gold_drop_level, maximum_experience_drop_level, box_drop_type, attack_delay) VALUES
    (70037, 74, 43700, 7151, 1911, 542, 186, 337, 287, 287, 287, 287, 287, 287, 0, 0, 0, 0, 0, 0, 0, 0, 15251.0, 2038.0, 0, 0, 23, 0, 0, 0, 0, 1240.0);

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at) VALUES
    (70037, 'level', 'guessed', 'K161 guessed, rule r1 (npc_stat.md section 7): lowest MinLevel of the monster''s kill quests + 4; here 70 + 4', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'maximum_health', 'guessed', 'K161 guessed, rule r2 (npc_stat.md section 7): trunc(exp(3.6048243724837485 + 0.09567952811008364 x level)) in f64', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'maximum_mana', 'guessed', 'K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + 0.039707730391456114 x level)) in f64', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'damage', 'guessed', 'K244 (3) guessed: 0.227 x level^2.10 at level 74 (tools/capture-content/rules.py)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'defense', 'guessed', 'K244 (3) guessed: 7.99 x level^0.98 at level 74 (tools/capture-content/rules.py)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'hit_rate', 'guessed', 'K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), HDKO level pattern', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'evade_rate', 'guessed', 'K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), HDKO level pattern', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'fire_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'cold_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'lightning_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'magic_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'disease_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'poison_resistance', 'guessed', 'K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'dagger_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'sword_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'axe_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'mace_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'spear_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'bow_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'jamadar_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'mage_magic_resistance', 'guessed', 'K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'experience', 'guessed', 'K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'money', 'guessed', 'K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'item', 'guessed', 'K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'title', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'family_type', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'npc_rank', 'guessed', 'K161 guessed, rule r14 (npc_stat.md section 7): the client template''s value (content.npc_template)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'maximum_gold_drop_level', 'guessed', 'K242 (5) guessed: 0, no limit (content 0161)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'maximum_experience_drop_level', 'guessed', 'K242 (5) guessed: 0, no limit (content 0161)', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'box_drop_type', 'guessed', 'K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title only with a runtime switch that is off', TIMESTAMPTZ '2026-12-23 00:00:00+00'),
    (70037, 'attack_delay', 'guessed', 'K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie''s observed interval', TIMESTAMPTZ '2026-12-23 00:00:00+00');

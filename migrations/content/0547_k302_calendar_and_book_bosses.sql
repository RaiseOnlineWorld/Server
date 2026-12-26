-- K302 (4), the official answers the user took (2026-12-24), for a database seeded before; a new database gets
-- the same from the seed (`ro-import level-spawner`: room_events.rs HOUR_CORRECTIONS, seed.rs CHANNEL_GROUPS).
-- A value the operator has changed already is kept.
--
-- (1) The first Lucky Draw is at 14:00 (PN 3.2.3 and the official events page), not at the client calendar's
--     14:30, which no official text supports.
UPDATE content.event_schedule SET
    start_minute_of_day = 840,
    row_basis = row_basis || '; K302 (4): the first Lucky Draw is at 14:00 (PN 3.2.3 and the official events page); the client''s 14:30 has no official support'
WHERE calendar_event_key = 'LuckyEvent' AND start_minute_of_day = 870;

-- (2) The four skill book bosses of Death Valley (Lizardbane, Wyrmcaster, Lizardflame, Lizardblade) spawn on
--     channels 1 and 2 only and every 4 minutes, all four alike (PN 9.0.4). They get a group of their own with
--     the channel limit of content 0340, linked to Death Valley like its level group. The body time stays the
--     level's 10 s (guessed; Lizardflame's 320 s looks shifted, Phase 7 Task 8 report U-2). Where the level group
--     is missing (a database without Death Valley) nothing is written.
INSERT INTO content.spawn_group (spawn_group_code, level_path, description, maximum_channel_number, is_enabled, row_status, row_basis)
SELECT 'L_IsleOfConquest_Revize/skill_book', level_path,
       'spawners of /Game/Maps/DeathValley/L_IsleOfConquest_Revize on the first 2 channels (seed level_spawner)',
       2, is_enabled, 'guessed',
       'server: new; K302 (4): the four skill book bosses of Death Valley spawn on channels 1 and 2 only (PN 9.0.4) and every 4 minutes, all four alike (PN 9.0.4); the body time is guessed (the level''s 10 s)'
FROM content.spawn_group WHERE spawn_group_code = 'L_IsleOfConquest_Revize/level'
ON CONFLICT (spawn_group_code) DO NOTHING;

INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis)
SELECT z.zone_id, 'L_IsleOfConquest_Revize/skill_book', z.level_path, 'guessed',
       'server: new; content.zone_map row (' || z.zone_id || ', ' || z.level_path || ') of 14f; zone_spawn_group.md'
FROM content.zone_spawn_group z
WHERE z.spawn_group_code = 'L_IsleOfConquest_Revize/level'
  AND EXISTS (SELECT 1 FROM content.spawn_group g WHERE g.spawn_group_code = 'L_IsleOfConquest_Revize/skill_book')
ON CONFLICT DO NOTHING;

UPDATE content.spawn_point SET spawn_group_code = 'L_IsleOfConquest_Revize/skill_book'
WHERE level_path = '/Game/Maps/DeathValley/L_IsleOfConquest_Revize'
  AND slot_object_name IN ('SkillBook1_12', 'SkillBook2_13', 'SkillBook3_14', 'SkillBook4_15')
  AND spawn_group_code = 'L_IsleOfConquest_Revize/level';

UPDATE content.spawn_point_entry SET
    respawn_time_seconds = 240,
    maximum_respawn_time_seconds = 240,
    disappear_time_seconds = 10,
    row_status = 'guessed',
    row_basis = row_basis || '; times: K302 (4): every 4 minutes, all four alike (PN 9.0.4); the body time is guessed (the level''s 10 s)'
WHERE level_path = '/Game/Maps/DeathValley/L_IsleOfConquest_Revize'
  AND slot_object_name IN ('SkillBook1_12', 'SkillBook2_13', 'SkillBook3_14', 'SkillBook4_15');

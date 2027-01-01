-- Phase 11 events WP-A, K410 (9): the Crystal of Order and the Crystal of Chaos of Crystal Fortress War come back after
-- 10 minutes (the official guide F 12820, 2026 text), not after the level's 300 s, for a database that was seeded
-- before; a new database gets the same from the seed (`ro-import level-spawner`: level_spawner/seed.rs
-- ROOM_ACTOR_RETURNS). A time the operator has changed already is kept.
UPDATE content.spawn_point_entry SET
    respawn_time_seconds = 600,
    row_status = 'guessed',
    row_basis = row_basis || '; return: K410 (9): the Crystal of Order and the Crystal of Chaos come back after 10 minutes, as the official guide F 12820 (2026 text) says; the level''s ActorRespawnTime is 300 s'
WHERE level_path = '/Game/Maps/CrystalFortress/L_CrystalFortress'
    AND slot_object_name IN ('TeamAactorSpawn', 'TeamBActorSpawn')
    AND respawn_time_seconds = 300;

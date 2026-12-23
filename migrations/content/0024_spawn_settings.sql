-- Phase 3 Task 18: the spawn constants of content.mechanic_setting (D-7) with the values Task 37a
-- approved (K146, docs/data/tables/mechanic_setting.md section 2). All four are Rise's own rules,
-- read from the server-side Blueprint bytecode of the client package (docs/data/event-spawn-model.md
-- section 1.2): a field slot spawns 15 s after the level begins; a boss on channel 3 and up (zone
-- number above main + 1) spawns only when RandomIntegerInRange(0, 100) is at most 10.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('SpawnFirstDelayMs', 15000, 'ms', 'verified',
     'docs/data/event-spawn-model.md §1.2',
     'BP_SpawnerSlot_C spawns its monsters 15 s after the level begins'),
    ('BossUpperChannelFrom', 3, 'count', 'verified',
     'event-spawn-model.md §1.2',
     'the first channel on which a bossSpawner_C boss spawns only on a passed roll'),
    ('BossUpperChannelRollMax', 100, 'count', 'verified',
     'event-spawn-model.md §1.2 (roll 0..100)',
     'the upper-channel boss roll is drawn in 0..=100'),
    ('BossUpperChannelPassMax', 10, 'count', 'verified',
     'event-spawn-model.md §1.2 (spawn when the roll is at most 10)',
     'the boss spawns when the roll is at most 10: 11 of 101 values');

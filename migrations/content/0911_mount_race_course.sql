-- K390 (3): the event director runs the mount race (Phase 9, docs/phase-9/mount-race-plan.md). The course of the
-- race for a database whose events were seeded before; a new database gets the same values from the seed
-- (`ro-import level-spawner`, level_spawner/settings.rs MOUNT_RACE_COURSE). A value the operator has set already is
-- kept. The finish box is MountRace_EndPoint of L_MountRace: its middle from the level
-- (docs/phase-7/client-event-assets.md), its extent 32 on each axis (RE docs/phase-9/re-g1-mr-mount-race.md). The
-- race gives no mount: everybody rides its own.

UPDATE content.event_definition SET
    configuration = '{"finish": {"center_cm": [42962, -13044, 433], "half_extent_cm": [32, 32, 32]}}'::jsonb || configuration,
    row_basis = row_basis || '; finish box: MountRace_EndPoint of L_MountRace, its middle from the level (docs/phase-7/client-event-assets.md), its BoxComponent extent 32 on each axis at scale 1 (RE docs/phase-9/re-g1-mr-mount-race.md); the race gives no mount, everybody rides its own (RE g1-mr, K390 (3))'
WHERE code = 'mount_race' AND NOT configuration ? 'finish';

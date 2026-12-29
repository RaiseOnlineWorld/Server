-- K390 (3): the riders and the gate of the mount race (official GM guide F 16917, 2023; docs/phase-9/mount-race-plan.md)
-- for a database whose events were seeded before; a new database gets the same values from the seed
-- (`ro-import level-spawner`, level_spawner/settings.rs MOUNT_RACE_RULES). A value the operator has set already is
-- kept.

UPDATE content.event_definition SET
    configuration = '{"maximum_players": 20, "gate_wait_s": 30}'::jsonb || configuration,
    row_basis = row_basis || '; riders and gate: 20 riders per map, 30 s at the gate before it opens (official GM guide, forum.riseonlineworld.com/konular/binek-yarisi-mount-race.16917, 2023; K390 (3))'
WHERE code = 'mount_race' AND NOT configuration ? 'maximum_players';

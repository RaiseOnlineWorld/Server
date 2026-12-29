-- K390 (3): what a check point of the mount race gives (RE c1cc5c485, docs/phase-9/mount-race-plan.md), for a database
-- whose events were seeded before; a new database gets the same values from the seed (`ro-import level-spawner`,
-- level_spawner/settings.rs MOUNT_RACE_GIFTS). A value the operator has set already is kept.

UPDATE content.event_definition SET
    configuration = '{"gift_items": [660001110, 660001180, 660001130, 660001140, 660001150, 660001120, 660001190, 660001270]}'::jsonb || configuration,
    row_basis = row_basis || '; check point gifts: the eight race skill use items, the class default GiveItems of GiftBox_C (RE c1cc5c485); the boxes themselves wait for the level export (K390 (3))'
WHERE code = 'mount_race' AND NOT configuration ? 'gift_items';

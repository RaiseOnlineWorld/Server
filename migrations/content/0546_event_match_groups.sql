-- Phase 7 Task 14 (K255 (2)): Crystal Fortress War and Blood Valley match players by level group (official, PN 3.1.2; the
-- groups 60-69, 70-79 and 80-85), for a database whose events were seeded before; a new one gets them from the seed
-- (`ro-import level-spawner`, level_spawner/settings.rs), and there this finds no row. The server fills free places from
-- the next lower group. Groups the operator has set already are kept.

UPDATE content.event_definition SET
    configuration = '{"match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}]}'::jsonb || configuration,
    row_basis = row_basis || '; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)'
WHERE code IN ('crystal_fortress_war', 'blood_valley') AND NOT configuration ? 'match_groups';

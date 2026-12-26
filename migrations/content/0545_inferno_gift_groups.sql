-- Phase 7 Task 15 (K253 (2)): the level groups of Inferno Temple, for a database whose events were seeded before; a new one
-- gets them from the seed (`ro-import level-spawner`, level_spawner/settings.rs), and there this finds no row.
-- Without them its 18 result rows, which are lists of a group, were paid to nobody. The levels are those of the official
-- list F 31140; the three lists normal, hard and hell of the room hold exactly its crystals
-- (docs/phase-7/research-event-reward-bracket.md). Groups the operator has set already are kept.

UPDATE content.event_definition SET
    configuration = '{"gift_groups": [{"group": 1, "minimum_level": 79, "maximum_level": 81}, {"group": 2, "minimum_level": 82, "maximum_level": 83}, {"group": 3, "minimum_level": 84, "maximum_level": 85}]}'::jsonb || configuration,
    row_basis = row_basis || '; gift groups 1, 2, 3 are the levels 79-81, 82-83, 84-85 (F 31140)'
WHERE code = 'inferno_temple' AND NOT configuration ? 'gift_groups';

-- Phase 6 Task 3 (used by Tasks 12 and 18): the game day of the last monthly reset of the action points.
-- Table document: docs/data/tables/character.md. Approved 2026-12-22 (K231).
-- NULL (every existing row): never reset; the first write of the points sets the day and takes nothing.

ALTER TABLE game.character ADD COLUMN action_points_reset_day date;
-- The column's comment is its mapping's (docs/data/mapping/character.toml), which says the rest.
COMMENT ON COLUMN game.character.action_points_reset_day IS 'server: new';

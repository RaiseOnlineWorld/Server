-- Phase 4 Task 32: the end of a profession's crafting cooldown (Rise PlayerCraftInfo.TimeDuration), so that a
-- relog does not reset it. Table document: docs/data/tables/character_profession.md. Approved 2026-12-22
-- (K207 (5)). Written by the character save together with the experience; NULL = no cooldown.

ALTER TABLE game.character_profession ADD COLUMN cooldown_ends_at timestamptz;

COMMENT ON COLUMN game.character_profession.cooldown_ends_at IS 'Rise: TimeDuration';

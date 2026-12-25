-- Phase 5 Task 16 (K228 (2), K230 (3), K232): when and how a quest skill was unlocked. Design:
-- docs/data/tables/character_skill_quest.md. The table is empty before this migration, so the new NOT
-- NULL column without a default needs no value for old rows.

ALTER TABLE game.character_skill_quest
    ADD COLUMN unlocked_at timestamptz NOT NULL DEFAULT now(),
    ADD COLUMN unlock_source smallint NOT NULL,
    ADD CONSTRAINT character_skill_quest_unlock_source_check CHECK (unlock_source BETWEEN 1 AND 3);

COMMENT ON COLUMN game.character_skill_quest.unlocked_at IS 'server: new';
COMMENT ON COLUMN game.character_skill_quest.unlock_source IS 'server: new';

-- Phase 5 Task 8 (K230 (3)): what a finished quest still owes its character, and one wheel record per
-- character. Design: docs/data/tables/quest_progress.md, player_event_timing.md.
--
-- The turn-in writes the owed values in its own transaction. The character save that writes the
-- experience or the battle points sets them back to 0 in the same transaction, so a crash between the
-- two neither loses nor doubles them.

ALTER TABLE game.quest_progress
    ADD COLUMN owed_experience bigint NOT NULL DEFAULT 0,
    ADD COLUMN owed_battle_points bigint NOT NULL DEFAULT 0,
    ADD CONSTRAINT quest_progress_owed_experience_check CHECK (owed_experience >= 0),
    ADD CONSTRAINT quest_progress_owed_battle_points_check CHECK (owed_battle_points >= 0);

COMMENT ON COLUMN game.quest_progress.owed_experience IS 'server: new';
COMMENT ON COLUMN game.quest_progress.owed_battle_points IS 'server: new';

CREATE UNIQUE INDEX player_event_timing_character_id_data_type_key
    ON game.player_event_timing (character_id, data_type) WHERE character_id IS NOT NULL;

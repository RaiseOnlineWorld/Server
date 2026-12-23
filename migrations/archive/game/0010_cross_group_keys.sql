-- Final cross-group migration, game side (ruling P64, task 14Z): the foreign keys that a group could not
-- create because the referenced table belonged to a group whose migration was not merged yet. Merged
-- migrations are never edited (checksums); the keys are added here, after all groups. The content
-- migrations run first (crates/ro-db/src/migrate.rs), so the content targets exist.
-- Each key is exactly as section 3 of the table document says (name, columns, target, ON DELETE RESTRICT,
-- not deferrable); the documents name the group that listed it:
--   character.zone_id                     -> content.zone_definition (zone_id)   (14a -> 14f)
--   inventory_slot.character_id           -> game.character (character_id)       (14b -> 14a)
--   inventory_slot.account_id             -> game.account (account_id)           (14b -> 14a)
--   quest_progress.character_id           -> game.character (character_id)       (14d -> 14a)
--   character_skill_quest.character_id    -> game.character (character_id)       (14d -> 14a)
--   player_event_timing.character_id      -> game.character (character_id)       (14d -> 14a)
--   player_event_timing.account_id        -> game.account (account_id)           (14d -> 14a)
--   character_quest_reset.character_id    -> game.character (character_id)       (14d -> 14a)
--   account_quest_reset.account_id        -> game.account (account_id)           (14d -> 14a)
--   event_run.zone_id                     -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_event_room.old_zone_id      -> content.zone_definition (zone_id)   (14h -> 14f)
--   event_state.zone_id                   -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_event_ban.zone_id           -> content.zone_definition (zone_id)   (14h -> 14f)
--   character_dungeon_entry.zone_id       -> content.dungeon (zone_id)           (14h -> 14g)
-- content.dungeon is imported: the key names its whole primary key, so ro-import accepts it and refuses to
-- delete a dungeon a character entry still names (db/check.rs, db/sync.rs).
-- character_event_reward / collection_race_run -> game.event_run were created in game 0008 (14g fix round);
-- character.awake_level stays a checked reference (0 = not awakened has no content.awake_level row).
-- Indexes (N-28) for the key columns that are not the first column of a key or of an index; the others are
-- covered by character_zone_id_idx, the inventory_slot unique keys, the player_event_timing indexes and the
-- primary keys.

ALTER TABLE game.character
    ADD CONSTRAINT character_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.inventory_slot
    ADD CONSTRAINT inventory_slot_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    ADD CONSTRAINT inventory_slot_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.quest_progress
    ADD CONSTRAINT quest_progress_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.character_skill_quest
    ADD CONSTRAINT character_skill_quest_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.player_event_timing
    ADD CONSTRAINT player_event_timing_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    ADD CONSTRAINT player_event_timing_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.character_quest_reset
    ADD CONSTRAINT character_quest_reset_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT;

ALTER TABLE game.account_quest_reset
    ADD CONSTRAINT account_quest_reset_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES game.account (account_id) ON DELETE RESTRICT;

ALTER TABLE game.event_run
    ADD CONSTRAINT event_run_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_event_room
    ADD CONSTRAINT character_event_room_old_zone_id_fkey FOREIGN KEY (old_zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.event_state
    ADD CONSTRAINT event_state_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_event_ban
    ADD CONSTRAINT character_event_ban_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE game.character_dungeon_entry
    ADD CONSTRAINT character_dungeon_entry_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT;

CREATE INDEX event_run_zone_id_idx ON game.event_run (zone_id);
CREATE INDEX character_event_room_old_zone_id_idx ON game.character_event_room (old_zone_id);
CREATE INDEX event_state_zone_id_idx ON game.event_state (zone_id);
CREATE INDEX character_event_ban_zone_id_idx ON game.character_event_ban (zone_id);
CREATE INDEX character_dungeon_entry_zone_id_idx ON game.character_dungeon_entry (zone_id);

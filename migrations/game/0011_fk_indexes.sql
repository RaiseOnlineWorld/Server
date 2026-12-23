-- Decision K109 (2026-12-09): every foreign key gets a covering index, an index whose leading columns
-- are exactly the foreign key's child columns (content 0015 has the content tables). These are the game
-- foreign keys that had none (ro-db tests/migrate.rs `every_foreign_key_has_a_covering_index`). Table
-- documents, section 3.
-- Two indexes cover two foreign keys each: (event_id, event_run_id) of character_event_room covers
-- (event_id) and (event_run_id, event_id); (event_id, schedule_number) of event_run covers (event_id)
-- and (event_id, schedule_number).

CREATE INDEX character_collection_race_event_serial_fk_idx ON game.character_collection_race (event_serial);

CREATE INDEX character_event_room_event_id_event_run_id_fk_idx
    ON game.character_event_room (event_id, event_run_id);

CREATE INDEX collection_race_run_scenario_id_fk_idx ON game.collection_race_run (scenario_id);

CREATE INDEX event_run_event_id_schedule_number_fk_idx ON game.event_run (event_id, schedule_number);

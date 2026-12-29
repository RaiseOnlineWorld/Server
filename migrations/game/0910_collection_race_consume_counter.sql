-- K391 (1) (2026-12-27, user decision; plan Phase 7 P17): the fourth Collection Race Plus counter, the items a
-- character used up for a consume rule, keyed like the kill, gather and fish counters (game baseline). Table document:
-- docs/data/tables/collection_race_scenario_rules.md section 2.7.

CREATE TABLE game.character_collection_race_consume_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    item_id integer NOT NULL,
    consumed_count integer NOT NULL,
    CONSTRAINT character_collection_race_consume_counter_pkey
        PRIMARY KEY (character_id, event_serial, character_class, rule_id, item_id),
    CONSTRAINT character_collection_race_consume_counter_character_id_fkey FOREIGN KEY (character_id, event_serial)
        REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_consume_counter_count_check CHECK (consumed_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_consume_counter IS 'Rise: SDK CollectionRacePlusConsumeTarget (counter)';
COMMENT ON COLUMN game.character_collection_race_consume_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_consume_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_consume_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_consume_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_consume_counter.item_id IS 'Rise: Num';
COMMENT ON COLUMN game.character_collection_race_consume_counter.consumed_count IS 'server: new';

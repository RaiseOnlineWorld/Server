-- Phase 7 Task 4a (approved: K244 (4)): what a character paid for its entry stands beside its room
-- record, so that a restart gives back exactly that. Design: docs/data/tables/character_event_room.md
-- decision 4. The table is empty: no code before this one writes it. A row would stop this migration at the
-- first NOT NULL column.
ALTER TABLE game.character_event_room
    ADD COLUMN entry_charge text NOT NULL,
    ADD COLUMN charge_day integer,
    ADD COLUMN charge_item_id integer,
    ADD COLUMN charge_item_count integer,
    ADD CONSTRAINT character_event_room_entry_charge_check CHECK (entry_charge IN ('free', 'count', 'item')),
    ADD CONSTRAINT character_event_room_charge_shape_check CHECK ((entry_charge = 'count') = (charge_day IS NOT NULL) AND (entry_charge = 'item') = (charge_item_id IS NOT NULL) AND (charge_item_id IS NULL) = (charge_item_count IS NULL)),
    ADD CONSTRAINT character_event_room_charge_item_count_check CHECK (charge_item_count IS NULL OR charge_item_count > 0),
    ADD CONSTRAINT character_event_room_charge_item_id_fkey FOREIGN KEY (charge_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT;
CREATE INDEX character_event_room_charge_item_id_idx ON game.character_event_room (charge_item_id);
COMMENT ON COLUMN game.character_event_room.entry_charge IS 'server: new';
COMMENT ON COLUMN game.character_event_room.charge_day IS 'server: new';
COMMENT ON COLUMN game.character_event_room.charge_item_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.charge_item_count IS 'server: new';

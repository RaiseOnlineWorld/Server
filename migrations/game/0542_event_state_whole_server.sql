-- K289 (user, 2026-12-23): the state of an event for the whole server has no zone. zone_id becomes nullable: NULL is the
-- whole server, a set zone_id keeps its foreign key to content.zone_definition. The convention zone_id = 0 is gone (no
-- zone 0 exists, so the foreign key refused every such row). The key stays one row per event, zone and channel, with
-- NULL counted as one value.
ALTER TABLE game.event_state DROP CONSTRAINT event_state_pkey;
ALTER TABLE game.event_state ALTER COLUMN zone_id DROP NOT NULL;
ALTER TABLE game.event_state
    ADD CONSTRAINT event_state_event_id_zone_id_channel_number_key
        UNIQUE NULLS NOT DISTINCT (event_id, zone_id, channel_number);
COMMENT ON COLUMN game.event_state.zone_id IS 'server: new';

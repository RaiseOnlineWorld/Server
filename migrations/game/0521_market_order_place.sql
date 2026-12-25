-- docs/data/tables/market_order_place.md. Approved 2026-12-22 (K246).
-- Dynamic: written by the market repository only, in the transaction that lists the orders.

CREATE TABLE game.market_order_place (
    character_id bigint NOT NULL,
    zone_id      integer NOT NULL,
    channel      smallint NOT NULL,
    position_x   integer NOT NULL,
    position_y   integer NOT NULL,
    position_z   integer NOT NULL,
    yaw          real NOT NULL,
    CONSTRAINT market_order_place_pkey PRIMARY KEY (character_id),
    CONSTRAINT market_order_place_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT market_order_place_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT,
    CONSTRAINT market_order_place_channel_check CHECK (channel >= 1)
);

-- Every foreign key has a covering index (ro-db test `every_foreign_key_has_a_covering_index`).
CREATE INDEX market_order_place_zone_id_idx ON game.market_order_place (zone_id);

COMMENT ON TABLE game.market_order_place IS 'Rise: MerchantProxyLite_C; where the figure of a character''s marketplace orders stands';
COMMENT ON COLUMN game.market_order_place.character_id IS 'Rise: MerchantProxyLite_C.PlayerID';
COMMENT ON COLUMN game.market_order_place.zone_id IS 'server: new';
COMMENT ON COLUMN game.market_order_place.channel IS 'server: new; the channel of the zone it stands on';
COMMENT ON COLUMN game.market_order_place.position_x IS 'server: new; whole centimetres';
COMMENT ON COLUMN game.market_order_place.position_y IS 'server: new; whole centimetres';
COMMENT ON COLUMN game.market_order_place.position_z IS 'server: new; whole centimetres';
COMMENT ON COLUMN game.market_order_place.yaw IS 'server: new; degrees';

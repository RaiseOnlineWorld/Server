-- Phase 6 Task 3: hired merchants, goods for sale, buy orders and the "My Orders" box. Table documents:
-- docs/data/tables/{market_stall,market_listing,market_claim}.md. Approved 2026-12-22 (K231).
-- Dynamic: written by the market repository only (ro-db repo::market). An item on sale lies in container
-- 100 of its seller, an item in the box in container 101 of its owner (game/0234).

CREATE TABLE game.market_stall (
    character_id bigint NOT NULL,
    zone_id      integer NOT NULL,
    channel      smallint NOT NULL,
    position_x   integer NOT NULL,
    position_y   integer NOT NULL,
    position_z   integer NOT NULL,
    yaw          real NOT NULL,
    title        text NOT NULL,
    opened_at    timestamptz NOT NULL,
    closes_at    timestamptz NOT NULL,
    CONSTRAINT market_stall_pkey PRIMARY KEY (character_id),
    CONSTRAINT market_stall_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT market_stall_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT,
    CONSTRAINT market_stall_channel_check CHECK (channel >= 1),
    CONSTRAINT market_stall_closes_at_check CHECK (closes_at > opened_at)
);
CREATE INDEX market_stall_zone_id_idx ON game.market_stall (zone_id);

CREATE TABLE game.market_listing (
    -- drawn by the server like an item serial, not an identity: a listing written twice is refused
    market_listing_id  bigint NOT NULL,
    character_id       bigint NOT NULL,
    kind               smallint NOT NULL,
    stall_character_id bigint,
    item_id            integer NOT NULL,
    unit_price         bigint NOT NULL,
    amount_left        integer NOT NULL,
    item_serial        bigint,
    escrow_gold        bigint NOT NULL,
    listed_at          timestamptz NOT NULL,
    expires_at         timestamptz,
    CONSTRAINT market_listing_pkey PRIMARY KEY (market_listing_id),
    CONSTRAINT market_listing_item_serial_key UNIQUE (item_serial),
    CONSTRAINT market_listing_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT market_listing_stall_character_id_fkey FOREIGN KEY (stall_character_id)
        REFERENCES game.market_stall (character_id) ON DELETE RESTRICT,
    CONSTRAINT market_listing_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT market_listing_item_serial_fkey FOREIGN KEY (item_serial)
        REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT,
    CONSTRAINT market_listing_market_listing_id_check CHECK (market_listing_id > 0),
    CONSTRAINT market_listing_stall_check CHECK (stall_character_id = character_id),
    CONSTRAINT market_listing_amount_check CHECK (amount_left > 0 AND unit_price > 0),
    -- EPazarOpType: 2 SellPazar holds an item and no gold, 3 BuyPazar holds the gold of what is open
    CONSTRAINT market_listing_payload_check CHECK (
        (kind = 2 AND item_serial IS NOT NULL AND escrow_gold = 0)
        OR (kind = 3 AND item_serial IS NULL AND escrow_gold = unit_price * amount_left))
);
CREATE INDEX market_listing_kind_item_id_idx ON game.market_listing (kind, item_id);
CREATE INDEX market_listing_character_id_idx ON game.market_listing (character_id);
CREATE INDEX market_listing_stall_character_id_idx ON game.market_listing (stall_character_id);
CREATE INDEX market_listing_item_id_idx ON game.market_listing (item_id);

CREATE TABLE game.market_claim (
    market_claim_id   bigint GENERATED ALWAYS AS IDENTITY,
    character_id      bigint NOT NULL,
    reason            smallint NOT NULL,
    item_serial       bigint,
    gold              bigint NOT NULL,
    tax               bigint NOT NULL,
    market_listing_id bigint,
    created_at        timestamptz NOT NULL,
    CONSTRAINT market_claim_pkey PRIMARY KEY (market_claim_id),
    CONSTRAINT market_claim_item_serial_key UNIQUE (item_serial),
    CONSTRAINT market_claim_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT market_claim_item_serial_fkey FOREIGN KEY (item_serial)
        REFERENCES game.item_instance (item_serial) ON DELETE RESTRICT,
    -- exactly one of item and gold; only sold goods were taxed
    CONSTRAINT market_claim_payload_check CHECK (
        (item_serial IS NOT NULL AND gold = 0 AND tax = 0)
        OR (item_serial IS NULL AND gold > 0 AND tax >= 0))
);
CREATE INDEX market_claim_character_id_idx ON game.market_claim (character_id);

COMMENT ON TABLE game.market_stall IS 'Rise: PazarAIinfo; the hired merchants that stand in the world';
COMMENT ON COLUMN game.market_stall.character_id IS 'Rise: PazarAIinfo.OwnerPlayerID';
COMMENT ON COLUMN game.market_stall.zone_id IS 'server: new';
COMMENT ON COLUMN game.market_stall.channel IS 'server: new; the channel of the zone it stands on';
COMMENT ON COLUMN game.market_stall.position_x IS 'Rise: PazarAIinfo.SpawnLocation; whole centimetres';
COMMENT ON COLUMN game.market_stall.position_y IS 'Rise: PazarAIinfo.SpawnLocation; whole centimetres';
COMMENT ON COLUMN game.market_stall.position_z IS 'Rise: PazarAIinfo.SpawnLocation; whole centimetres';
COMMENT ON COLUMN game.market_stall.yaw IS 'Rise: PazarAIinfo.SpawnLocation; degrees';
COMMENT ON COLUMN game.market_stall.title IS 'Rise: the message of the stall';
COMMENT ON COLUMN game.market_stall.opened_at IS 'server: new';
COMMENT ON COLUMN game.market_stall.closes_at IS 'server: new; fixed at the opening (PN 14.0.0)';
COMMENT ON TABLE game.market_listing IS 'Rise: PazarSlotInfo; goods for sale and buy orders';
COMMENT ON COLUMN game.market_listing.market_listing_id IS 'server: new; drawn by the server, never given twice';
COMMENT ON COLUMN game.market_listing.character_id IS 'server: new; the seller or the buyer that waits';
COMMENT ON COLUMN game.market_listing.kind IS 'Rise: PazarType; enum: EPazarOpType; 2 a sale, 3 a buy order';
COMMENT ON COLUMN game.market_listing.stall_character_id IS 'server: new; the hired stall the line lies in; NULL = an order of the marketplace';
COMMENT ON COLUMN game.market_listing.item_id IS 'Rise: PazarSlotInfo.Items.ItemNum';
COMMENT ON COLUMN game.market_listing.unit_price IS 'Rise: PazarSlotInfo.Price; gold for one piece';
COMMENT ON COLUMN game.market_listing.amount_left IS 'Rise: PazarSlotInfo.Items.Amount; pieces still open';
COMMENT ON COLUMN game.market_listing.item_serial IS 'Rise: PazarSlotInfo.Items.SerialNum; the item on sale; NULL = a buy order';
COMMENT ON COLUMN game.market_listing.escrow_gold IS 'server: new; the gold a buy order holds';
COMMENT ON COLUMN game.market_listing.listed_at IS 'server: new';
COMMENT ON COLUMN game.market_listing.expires_at IS 'server: new; NULL = no end of its own';
COMMENT ON TABLE game.market_claim IS 'Rise: OfflineInventorySlot; the My Orders box';
COMMENT ON COLUMN game.market_claim.market_claim_id IS 'server: new';
COMMENT ON COLUMN game.market_claim.character_id IS 'server: new; who may take it';
COMMENT ON COLUMN game.market_claim.reason IS 'server: new; enum: MarketClaimReason; never sent';
COMMENT ON COLUMN game.market_claim.item_serial IS 'Rise: OfflineInventorySlot.IvnItem.SerialNum; NULL = gold';
COMMENT ON COLUMN game.market_claim.gold IS 'server: new; the gold the player gets; 0 = an item';
COMMENT ON COLUMN game.market_claim.tax IS 'server: new; the tax already taken from a sale, for the economy log';
COMMENT ON COLUMN game.market_claim.market_listing_id IS 'server: new; the listing it came from; no foreign key, the listing may be gone';
COMMENT ON COLUMN game.market_claim.created_at IS 'server: new';

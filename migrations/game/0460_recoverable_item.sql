-- K319 (2026-12-25, user decision): item recovery and the Gift of Reclamation are built for players. The client
-- windows Item-recovery (socket.io `item-recovery`, the buy-back of sold and lost items) and WBP_GiftofReclamation
-- (`item-failed-pool`, the items lost in failed upgrades) list what a character can buy back; the server keeps
-- those items here. Approved with the feature on 2026-12-25 (K319). Table document:
-- docs/data/tables/recoverable_item.md.
--
-- A row is written in the database transaction of the sale or of the failed upgrade that removed the item, and
-- marked claimed in the database transaction that gives it back: a conditional update on `claimed_at IS NULL`,
-- so a row is bought back once (spec 11.4). The item is kept whole, everything but the serial a claim draws anew.

CREATE TABLE game.recoverable_item (
    recoverable_item_id   bigint GENERATED ALWAYS AS IDENTITY,
    character_id          bigint NOT NULL,
    source                smallint NOT NULL,
    item_serial           bigint NOT NULL,
    item_id               integer NOT NULL,
    amount                integer NOT NULL,
    duration              integer NOT NULL,
    remaining_rental_time integer NOT NULL,
    expires_at            timestamptz,
    item_flag             smallint NOT NULL,
    is_test_shop_item     boolean NOT NULL,
    is_rune1_slot_empty   boolean NOT NULL,
    is_rune1_slot_open    boolean NOT NULL,
    rune1_type            smallint NOT NULL,
    rune1_value           integer NOT NULL,
    rune1_limited_slot    smallint NOT NULL,
    rune1_flag            smallint NOT NULL,
    rune1_expires_at      timestamptz,
    is_rune2_slot_empty   boolean NOT NULL,
    is_rune2_slot_open    boolean NOT NULL,
    rune2_type            smallint NOT NULL,
    rune2_value           integer NOT NULL,
    rune2_limited_slot    smallint NOT NULL,
    rune2_flag            smallint NOT NULL,
    rune2_expires_at      timestamptz,
    is_rune3_slot_empty   boolean NOT NULL,
    is_rune3_slot_open    boolean NOT NULL,
    rune3_type            smallint NOT NULL,
    rune3_value           integer NOT NULL,
    rune3_limited_slot    smallint NOT NULL,
    rune3_flag            smallint NOT NULL,
    rune3_expires_at      timestamptz,
    is_rune4_slot_empty   boolean NOT NULL,
    is_rune4_slot_open    boolean NOT NULL,
    rune4_type            smallint NOT NULL,
    rune4_value           integer NOT NULL,
    rune4_limited_slot    smallint NOT NULL,
    rune4_flag            smallint NOT NULL,
    rune4_expires_at      timestamptz,
    sale_price            bigint NOT NULL,
    price                 bigint NOT NULL,
    kept_at               timestamptz NOT NULL,
    claimed_at            timestamptz,
    CONSTRAINT recoverable_item_pkey PRIMARY KEY (recoverable_item_id),
    CONSTRAINT recoverable_item_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT recoverable_item_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT recoverable_item_source_check CHECK (source BETWEEN 1 AND 2),
    CONSTRAINT recoverable_item_amount_check CHECK (amount >= 1),
    CONSTRAINT recoverable_item_prices_check CHECK (sale_price >= 0 AND price >= 0),
    -- A loss pays nothing.
    CONSTRAINT recoverable_item_sale_price_check CHECK (source = 1 OR sale_price = 0)
);
-- The window's list: the character's rows of one source, newest first, since the oldest time still served.
CREATE INDEX recoverable_item_character_id_source_kept_at_idx
    ON game.recoverable_item (character_id, source, kept_at);
CREATE INDEX recoverable_item_item_id_idx ON game.recoverable_item (item_id);

COMMENT ON TABLE game.recoverable_item IS 'server: new (K319); an item a character sold to an NPC or lost in a failed upgrade, kept so that it can be bought back once';
COMMENT ON COLUMN game.recoverable_item.recoverable_item_id IS 'server: new; the number a claim names';
COMMENT ON COLUMN game.recoverable_item.character_id IS 'server: new; the character that sold or lost the item, the only one that may claim it';
COMMENT ON COLUMN game.recoverable_item.source IS 'server: new; 1 sold to an NPC (the item-recovery window), 2 destroyed by a failed upgrade (the Gift of Reclamation window)';
COMMENT ON COLUMN game.recoverable_item.item_serial IS 'server: new; the serial the item had (the economy log names it); a claim gives a new one. Not unique: a stack is sold in parts';
COMMENT ON COLUMN game.recoverable_item.item_id IS 'server: new; content.item';
COMMENT ON COLUMN game.recoverable_item.amount IS 'server: new; the pieces sold or lost, at least 1';
COMMENT ON COLUMN game.recoverable_item.duration IS 'server: new; as game.item_instance.duration when it was removed';
COMMENT ON COLUMN game.recoverable_item.remaining_rental_time IS 'server: new; as game.item_instance';
COMMENT ON COLUMN game.recoverable_item.expires_at IS 'server: new; as game.item_instance; a sale and an upgrade refuse an item with an end, so NULL in practice';
COMMENT ON COLUMN game.recoverable_item.item_flag IS 'server: new; ItemFlag, as game.item_instance';
COMMENT ON COLUMN game.recoverable_item.is_test_shop_item IS 'server: new; as game.item_instance; the server never keeps a test-shop item (K59), so false in practice';
COMMENT ON COLUMN game.recoverable_item.is_rune1_slot_empty IS 'server: new; the rune sockets 1 to 4, as game.item_instance';
COMMENT ON COLUMN game.recoverable_item.sale_price IS 'server: new; the gold the sale paid for these pieces; 0 for a loss';
COMMENT ON COLUMN game.recoverable_item.price IS 'server: new; the gold a claim costs, fixed when the item is kept (guessed rule, docs/phase-8/guessed-values.md)';
COMMENT ON COLUMN game.recoverable_item.kept_at IS 'server: new; the server''s time of the sale or of the failed upgrade';
COMMENT ON COLUMN game.recoverable_item.claimed_at IS 'server: new; the server''s time of the claim; NULL = not claimed. Set once, by a conditional update';

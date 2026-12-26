-- Phase 8 Task 12 (G-P4-182): an order keeps what was bought. Table document:
-- docs/data/tables/cash_shop_order_item.md. Approved 2026-12-22 (K234 (2), P6 of the Phase 8 plan).
-- Written in the purchase's own transaction, never changed. Without foreign keys to content.item and
-- content.premium_type, like content.cash_shop_product_item: the shop's rows exist before the import.

CREATE TABLE game.cash_shop_order_item (
    cash_shop_order_id bigint NOT NULL,
    line smallint NOT NULL,
    item_id integer,
    premium_type smallint,
    item_count integer,
    use_count integer,
    duration_hours integer,
    CONSTRAINT cash_shop_order_item_pkey PRIMARY KEY (cash_shop_order_id, line),
    CONSTRAINT cash_shop_order_item_cash_shop_order_id_fkey FOREIGN KEY (cash_shop_order_id)
        REFERENCES game.cash_shop_order (cash_shop_order_id) ON DELETE RESTRICT,
    CONSTRAINT cash_shop_order_item_line_check CHECK (line > 0),
    CONSTRAINT cash_shop_order_item_kind_check CHECK (
        (item_id IS NOT NULL AND premium_type IS NULL AND item_count > 0
            AND (use_count IS NULL OR use_count > 0)
            AND (duration_hours IS NULL OR duration_hours > 0)
            AND item_count IS NOT NULL)
        OR (item_id IS NULL AND premium_type BETWEEN 1 AND 255 AND duration_hours > 0
            AND premium_type IS NOT NULL AND duration_hours IS NOT NULL
            AND item_count IS NULL AND use_count IS NULL))
);
COMMENT ON TABLE game.cash_shop_order_item IS 'server: new; what a web shop order gives, as it was sold; append-only';
COMMENT ON COLUMN game.cash_shop_order_item.cash_shop_order_id IS 'server: new';
COMMENT ON COLUMN game.cash_shop_order_item.line IS 'server: new; from 1: the items by number, then the premiums by kind';
COMMENT ON COLUMN game.cash_shop_order_item.item_id IS 'server: new; an item; NULL = a premium';
COMMENT ON COLUMN game.cash_shop_order_item.premium_type IS 'server: new; enum: EPremiumType; NULL = an item';
COMMENT ON COLUMN game.cash_shop_order_item.item_count IS 'server: new; how many of the item';
COMMENT ON COLUMN game.cash_shop_order_item.use_count IS 'server: new; uses each item holds; NULL = the item''s own number';
COMMENT ON COLUMN game.cash_shop_order_item.duration_hours IS 'server: new; unit: hours; the time limit of the item (NULL = none) or the length of the premium';

-- The orders that wait today get what their product gives today. Each order gets its own (K256 (3),
-- game/0093 and 0094): a free piece its item alone, a premium its premiums alone (its items are its
-- pieces), any other order every item of its product. The same rule as `write_lines` in
-- crates/ro-db/src/repo/cash_shop.rs.
INSERT INTO game.cash_shop_order_item
    (cash_shop_order_id, line, item_id, premium_type, item_count, use_count, duration_hours)
SELECT g.cash_shop_order_id,
       row_number() OVER (PARTITION BY g.cash_shop_order_id
                          ORDER BY g.premium_type NULLS FIRST, g.item_id),
       g.item_id, g.premium_type, g.item_count, g.use_count, g.duration_hours
FROM (SELECT o.cash_shop_order_id, i.item_id, NULL::smallint AS premium_type, i.item_count,
             i.use_count, i.duration_hours
      FROM game.cash_shop_order o
      JOIN content.cash_shop_product_item i USING (cash_shop_product_id)
      WHERE o.delivered_at IS NULL
        AND (i.item_id = o.reward_item_id
             OR (o.reward_item_id IS NULL
                 AND NOT EXISTS (SELECT 1 FROM content.cash_shop_product_premium p
                                 WHERE p.cash_shop_product_id = o.cash_shop_product_id)))
      UNION ALL
      SELECT o.cash_shop_order_id, NULL, p.premium_type, NULL, NULL, p.duration_hours
      FROM game.cash_shop_order o
      JOIN content.cash_shop_product_premium p USING (cash_shop_product_id)
      WHERE o.delivered_at IS NULL AND o.reward_item_id IS NULL) g;

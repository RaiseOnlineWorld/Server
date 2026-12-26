-- K374 (2) (2026-12-26, approved, P8-WEB-1; G-P4-182, Phase 4 review m-4): an order keeps the rules of its items
-- as they were sold, beside how many, the uses and the hours (game/0441). The four columns of
-- content.cash_shop_product_item (content 0103, 0104, 0105; K249, K252, K255), with their types, nullability,
-- defaults and checks; the purchase copies them from the product's row of the item in its own transaction
-- (`write_lines` in crates/ro-db/src/repo/cash_shop.rs) and the delivery binds the piece by them, not by the
-- product as it is at the delivery. Table document: docs/data/tables/cash_shop_order_item.md.
-- A premium's line has no item: it carries the defaults (not bound, every limit open).
ALTER TABLE game.cash_shop_order_item
    ADD COLUMN bound_hours integer NOT NULL DEFAULT 0,
    ADD COLUMN is_tradable boolean NOT NULL DEFAULT true,
    ADD COLUMN is_sellable boolean NOT NULL DEFAULT true,
    ADD COLUMN is_bankable boolean NOT NULL DEFAULT true,
    ADD CONSTRAINT cash_shop_order_item_bound_hours_check CHECK (bound_hours >= 0),
    ADD CONSTRAINT cash_shop_order_item_limits_check CHECK (
        (is_sellable OR (NOT is_tradable AND bound_hours = 0))
        AND (is_bankable OR NOT is_sellable)
    ),
    ADD CONSTRAINT cash_shop_order_item_premium_rules_check CHECK (
        item_id IS NOT NULL OR (bound_hours = 0 AND is_tradable AND is_sellable AND is_bankable)
    );
COMMENT ON COLUMN game.cash_shop_order_item.bound_hours IS 'server: new; unit: hours; how long the delivered piece stays bound, from the delivery on; 0 = not bound';
COMMENT ON COLUMN game.cash_shop_order_item.is_tradable IS 'server: new; the piece may be traded between players once it is not bound';
COMMENT ON COLUMN game.cash_shop_order_item.is_sellable IS 'server: new; the piece may ever be sold, by a stall or to an NPC';
COMMENT ON COLUMN game.cash_shop_order_item.is_bankable IS 'server: new; the piece may lie in the account''s bank';

-- The orders that wait today get the rules their product's row of the item has today, like their lines got
-- their counts in game/0441. A line whose item the product no longer has, and every line of a delivered order,
-- keeps the defaults: the delivery never reads a delivered order's lines.
UPDATE game.cash_shop_order_item l
SET bound_hours = i.bound_hours, is_tradable = i.is_tradable, is_sellable = i.is_sellable,
    is_bankable = i.is_bankable
FROM game.cash_shop_order o
JOIN content.cash_shop_product_item i USING (cash_shop_product_id)
WHERE o.cash_shop_order_id = l.cash_shop_order_id
  AND o.delivered_at IS NULL
  AND i.item_id = l.item_id;

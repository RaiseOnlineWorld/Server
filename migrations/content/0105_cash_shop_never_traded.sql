-- Phase 4 Task 31 (K255 (1)): nine products whose official text forbids a trade for good
-- (content.cash_shop_product.description, read from the official pages of 2026-12-20), and the two further
-- limits those texts name. docs/data/tables/cash_shop_product_item.md section 2f.

-- The client has one flag for each step (not traded; nor sold; nor stored in the bank), so a later limit
-- needs the ones before it, and a piece that is never sold has no time after which it could be.
ALTER TABLE content.cash_shop_product_item
    ADD COLUMN is_sellable boolean NOT NULL DEFAULT true,
    ADD COLUMN is_bankable boolean NOT NULL DEFAULT true,
    ADD CONSTRAINT cash_shop_product_item_limits_check CHECK (
        (is_sellable OR (NOT is_tradable AND bound_hours = 0))
        AND (is_bankable OR NOT is_sellable)
    );
COMMENT ON COLUMN content.cash_shop_product_item.is_sellable IS 'server: new';
COMMENT ON COLUMN content.cash_shop_product_item.is_bankable IS 'server: new';

-- "Non-tradable." (Faction Change Scroll)
UPDATE content.cash_shop_product_item SET is_tradable = false
WHERE cash_shop_product_id IN (173, 503);

-- "Cannot be traded or sold." (Mega health and mana potion (Plus), Eternal Heritage)
UPDATE content.cash_shop_product_item SET is_tradable = false, is_sellable = false
WHERE cash_shop_product_id IN (309, 310, 489, 490, 312, 487);

-- "Cannot be traded or sold or stored in the bank." (Quiver of Eternity)
UPDATE content.cash_shop_product_item SET is_tradable = false, is_sellable = false, is_bankable = false
WHERE cash_shop_product_id = 287;

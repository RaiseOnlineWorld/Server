-- Phase 4 Task 31 (K252 (1)): the times the official shop's own texts name (content.cash_shop_product.description,
-- read from the official pages of 2026-12-20). docs/data/tables/cash_shop_product_item.md section 2e.

-- Whether the piece may ever be traded between two players. "Cannot be traded." of the Mega potions.
ALTER TABLE content.cash_shop_product_item
    ADD COLUMN is_tradable boolean NOT NULL DEFAULT true;
COMMENT ON COLUMN content.cash_shop_product_item.is_tradable IS 'server: new';

-- "Trade available after 48h."
UPDATE content.cash_shop_product_item SET bound_hours = 48
WHERE cash_shop_product_id IN (
    10, 12, 14, 21, 22, 23, 24, 25, 26, 28, 29, 30, 32, 37,
    41, 42, 44, 46, 47, 54, 161, 162, 165, 166, 169, 170, 182, 183,
    184, 205, 262, 275, 276, 277, 278, 279, 284, 290, 498, 501
);

-- "Trade available after 168h." (Magic Puppet)
UPDATE content.cash_shop_product_item SET bound_hours = 168
WHERE cash_shop_product_id IN (265, 509);

-- "Cannot be traded." and "Merchant available after 168h." (Mega health and mana potion)
UPDATE content.cash_shop_product_item SET bound_hours = 168, is_tradable = false
WHERE cash_shop_product_id IN (325, 326, 480, 481);

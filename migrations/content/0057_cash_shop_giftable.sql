-- Phase 4 Task 36 (K212): which products can be given as a gift. The shop's text of two products
-- says "this item cannot be given as a gift" (Skill Recovery Scroll, for Cash and for Action
-- Points). docs/data/tables/cash_shop_product.md.

ALTER TABLE content.cash_shop_product
    ADD COLUMN is_giftable boolean NOT NULL DEFAULT true;
COMMENT ON COLUMN content.cash_shop_product.is_giftable IS 'server: new';

UPDATE content.cash_shop_product SET is_giftable = false
WHERE cash_shop_product_id IN (315, 486);

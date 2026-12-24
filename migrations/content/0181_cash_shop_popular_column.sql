-- Phase 4 Task 28 (user, 2026-12-23: the popular products like the official page): the "Popüler Ürünler"
-- column beside every page of the official web shop shows the same ten products on every saved page of
-- 2026-12-19 and 2026-12-20, in descending product number. It is not the first ten of the page Popular.
-- Category 11 is `CashShopCategory::PopularColumn` (our number); `sort_order` is the place in the column.
-- Source of truth: data/cash-shop/products.json (key `popular_column`).
-- Design: docs/data/tables/cash_shop_product_category.md.
INSERT INTO content.cash_shop_product_category (cash_shop_product_id, category, sort_order) VALUES
    (385, 11, 0), -- Aerothorn Wings (Defense)
    (329, 11, 1), -- Craft Premium
    (315, 11, 2), -- Skill Recovery Scroll
    (307, 11, 3), -- Complete Premium(Farm/XP/Battle)
    (306, 11, 4), -- XP Premium
    (305, 11, 5), -- Battle Premium
    (304, 11, 6), -- Farm Premium
    (287, 11, 7), -- Quiver of Eternity
    (44, 11, 8), -- Otto
    (14, 11, 9) -- Tekir
ON CONFLICT (cash_shop_product_id, category) DO NOTHING;

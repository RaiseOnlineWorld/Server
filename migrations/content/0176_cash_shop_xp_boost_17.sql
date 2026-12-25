-- Phase 5 Task 1c (K272, user, 2026-12-23): the texts of the three XP Boost Scrolls of the web shop follow the item
-- data of client build 2026-12-17, which raised their effect: 810411500 50 % from level 1 to 70 (was 30 %),
-- 810411800 40 % from level 1 to 75 (was 20 %, and the shop said "Lv70+"), 810411900 30 % from level 1 to 85 (was
-- 15 %). The official shop copy of 2026-12-20 (content 0054, 0055) still shows the older values. Data only.
-- A product an operator changed since content 0055 keeps its text: each row is changed only while it holds the text
-- 0055 gave it.

UPDATE content.cash_shop_product
SET description = E'Increases XP gained by 50% between Lv1-70 for 1 hour.\nTrade available after 48h.\nRequired level: 1'
WHERE cash_shop_product_id = 184
  AND name = 'XP Boost Scroll (Lv1-70)'
  AND description = E'Increases XP gained by 30% between Lv1-70 for 1 hour.\nTrade available after 48h.\nRequired level: 1';

UPDATE content.cash_shop_product
SET name = 'XP Boost Scroll (Lv1-75)',
    description = E'Increases XP gained by 40% between Lv1-75 for 1 hour.\nTrade available after 48h.\nRequired level: 1',
    required_level = 1
WHERE cash_shop_product_id = 275
  AND name = 'XP Boost Scroll (Lv70-75)'
  AND description = E'Increases XP gained by 20% between Lv70+ for 1 hour.\nTrade available after 48h.\nRequired level: 70';

UPDATE content.cash_shop_product
SET description = E'Increases XP gained by 30% between Lv1-85 for 1 hour.\nTrade available after 48h.\nRequired level: 1'
WHERE cash_shop_product_id = 290
  AND name = 'XP Boost Scroll (Lv1-85)'
  AND description = E'Increases XP gained by 15% between Lv1-85 for 1 hour.\nTrade available after 48h.\nRequired level: 1';

UPDATE content.cash_shop_product_item AS i
SET row_basis = 'K200 (user): 1 use; K272 (user): the text follows the item data of client build 2026-12-17, ' || v.basis
FROM (VALUES
    (184, 810411500, '50 % from level 1 to 70'),
    (275, 810411800, '40 % from level 1 to 75'),
    (290, 810411900, '30 % from level 1 to 85')
) AS v (product, item, basis)
WHERE i.cash_shop_product_id = v.product AND i.item_id = v.item AND i.row_basis LIKE 'K200 (user): 1 use; %';

-- Every product an operator had changed is named, so nothing is left behind unseen.
DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT cash_shop_product_id FROM content.cash_shop_product AS p
             JOIN (VALUES (184, '50%'), (275, '40%'), (290, '30%')) AS v (product, percent)
               ON p.cash_shop_product_id = v.product
             WHERE position('XP gained by ' || v.percent || ' between Lv1-' IN p.description) = 0
    LOOP
        RAISE WARNING 'cash shop product %: an operator''s text, kept; K272 wants the 17.0.0 values', r.cash_shop_product_id;
    END LOOP;
END $$;

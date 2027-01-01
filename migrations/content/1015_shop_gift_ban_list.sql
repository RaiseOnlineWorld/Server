-- Phase 11 forum work package 4.5 (K411 (17): the Turkish list of 2023-01): the shop products the official shop
-- does not let a player give as a gift. Official guide F 16524 (2023-01-07, staff): premiums, Magic Puppet, Power
-- Up, goods bought with gold, Redemption Scroll. The goods bought with gold coins are refused by their currency
-- already (`ro_game::cash_shop::check_giftable`, K212), as are the premiums sold for action points (504-508); the
-- English copy's extras (F 17292: Mega potions, Arcana, Repair Hammer) are not taken (K411 (17)).
-- docs/data/tables/cash_shop_product.md, column `is_giftable`.

UPDATE content.cash_shop_product SET is_giftable = false
WHERE cash_shop_product_id IN (
    285, -- Elite Premium
    304, -- Farm Premium
    305, -- Battle Premium
    306, -- XP Premium
    307, -- Complete Premium (Farm/XP/Battle)
    329, -- Craft Premium
    265, -- Magic Puppet
    334, -- Power Up
    321  -- Redemption Scroll
);

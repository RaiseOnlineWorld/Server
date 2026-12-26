-- G-P8-71 (K258 (3)): the web shop's product 548 "Watcher" goes on sale with its item, the scroll one look of
-- `/playerinfo` uses up. Data only. docs/data/tables/cash_shop_product_item.md section 2d.
--
-- The item: client build 2026-12-17 (17.0.0), table dump_ram_ITEMEXT_22, row Num 508220001: strName "Watcher",
-- strDesc "Inspects the items of a player.", Kind 100, Slot 17, Countable 1, Duration 0. It is the one item of
-- that build with this name and the one with this text. The product's text is the item's text and "10x": ten
-- pieces of a countable item, none with a number of uses.
--
-- In migrations/content since the switch to client build 2026-12-17 (K272 (2), K335): build 2026-12-04 has no such
-- item (content/0054 left the product off sale for that reason, data/cash-shop/products.json `not_on_sale_reason`).
-- content/0054 is not changed (R-DATA-3).

INSERT INTO content.cash_shop_product_item
    (cash_shop_product_id, item_id, item_count, use_count, duration_hours, row_status, row_basis)
VALUES
    (548, 508220001, 10, NULL, NULL, 'verified',
     'client build 2026-12-17, dump_ram_ITEMEXT_22 row Num 508220001: name and text; 10x = 10 pieces (Countable 1)');

UPDATE content.cash_shop_product SET is_on_sale = true
WHERE cash_shop_product_id = 548;

-- Phase 4 Task 20: the column comments of game.cash_shop_order that game/0051 left out (rule N-24).

COMMENT ON COLUMN game.cash_shop_order.cash_shop_order_id IS 'server: new';
COMMENT ON COLUMN game.cash_shop_order.account_id IS 'server: new; the buyer';
COMMENT ON COLUMN game.cash_shop_order.character_id IS 'server: new; the character that bought';
COMMENT ON COLUMN game.cash_shop_order.cash_shop_product_id IS 'server: new; the product, whose present rows the send gives';
COMMENT ON COLUMN game.cash_shop_order.price IS 'server: new; what was paid, in the unit of currency';
COMMENT ON COLUMN game.cash_shop_order.ordered_at IS 'server: new';
COMMENT ON COLUMN game.cash_shop_order.delivered_character_id IS 'server: new; the character it was sent to; NULL = waiting in the orders box';

-- Phase 4 (K256 (3)): a premium order now delivers the premium only. One that waited since before gets
-- its free pieces as orders of their own, in the same box, so nothing that was paid is lost. A second
-- run changes nothing.

INSERT INTO game.cash_shop_order
    (account_id, character_id, cash_shop_product_id, price, currency, ordered_at,
     recipient_account_id, recipient_character_id, gifted_at, premium_order_id, reward_item_id)
SELECT o.account_id, o.character_id, o.cash_shop_product_id, 0, o.currency, o.ordered_at,
       o.recipient_account_id, o.recipient_character_id, o.gifted_at, o.cash_shop_order_id, i.item_id
FROM game.cash_shop_order o
JOIN content.cash_shop_product_item i ON i.cash_shop_product_id = o.cash_shop_product_id
WHERE o.delivered_at IS NULL AND o.premium_order_id IS NULL
  AND EXISTS (SELECT 1 FROM content.cash_shop_product_premium p
              WHERE p.cash_shop_product_id = o.cash_shop_product_id)
  AND NOT EXISTS (SELECT 1 FROM game.cash_shop_order piece
                  WHERE piece.premium_order_id = o.cash_shop_order_id);

-- Group 14e: economy (approved 2026-12-07, K55, K59; docs/data/tables/npc_shop_item.md 2d.4, 2d.5).
-- The developer test shop (selling list 1000) is imported and open (K55). The server answers
-- Server_GetFreeShop with this setting; `false` closes the shop without a new import, and every
-- test-shop request is then refused and recorded. Items it gives carry game.item_instance.is_test_shop_item
-- (group 14b, game 0003; K59). Group 14e has no game table of its own.
INSERT INTO game.server_settings (key, value, description)
VALUES ('test_shop_open', 'true', 'K55: the developer test shop (selling list 1000) is open; false refuses and records every test-shop request (npc_shop_item.md 2d.4)');

-- K412 (1) (2026-12-29, user): items the player throws away join the item recovery list (official forum F 31073,
-- 2026-10-29: the list shows the items deleted or sold to merchants; PN 6.1.0). Table document:
-- docs/data/tables/recoverable_item.md (decision 4, source 3). Only the source check is widened; every stored row
-- stays valid. The sale price check is restated unchanged: a deletion, like a loss, paid nothing.

ALTER TABLE game.recoverable_item
    DROP CONSTRAINT recoverable_item_source_check,
    ADD CONSTRAINT recoverable_item_source_check CHECK (source BETWEEN 1 AND 3),
    DROP CONSTRAINT recoverable_item_sale_price_check,
    ADD CONSTRAINT recoverable_item_sale_price_check CHECK (source = 1 OR sale_price = 0);

COMMENT ON COLUMN game.recoverable_item.source IS 'server: new; 1 sold to an NPC (the item-recovery window), 2 destroyed by a failed upgrade (the Gift of Reclamation window), 3 thrown away by the player (the item-recovery window, K412 (1))';
COMMENT ON COLUMN game.recoverable_item.sale_price IS 'server: new; the gold the sale paid for these pieces; 0 for a loss or a deletion';
COMMENT ON COLUMN game.recoverable_item.price IS 'server: new; the gold a claim costs, fixed when the item is kept (a thrown-away item 1,000,000, decided K412 (1); the other rules docs/phase-8/guessed-values.md)';

-- docs/data/tables/market_claim.md, decision 6. Approved 2026-12-22 (K240 (1)).
-- What an entry of gold was paid for, for the box window of the client (OfflineInventorySlot.Info:
-- ?PRC= ?CNT= ?ITN= ?BUY=). No row exists before Phase 6, so nothing is filled in.

ALTER TABLE game.market_claim
    ADD COLUMN sold_item_id integer,
    ADD COLUMN sold_amount  integer,
    ADD COLUMN partner_name text,
    -- What was sold: item and pieces together, with the buyer, and only for the gold of a sale. A name alone
    -- is allowed on every entry: the client's box has a form for an item with a name (ShopType 3).
    ADD CONSTRAINT market_claim_sold_check CHECK (
        (sold_item_id IS NULL AND sold_amount IS NULL)
        OR (sold_item_id IS NOT NULL AND sold_amount IS NOT NULL AND sold_amount > 0
            AND partner_name IS NOT NULL
            AND item_serial IS NULL));

COMMENT ON COLUMN game.market_claim.sold_item_id IS 'Rise: OfflineInventorySlot.IvnItem.ItemNum of a sold entry; NULL = no gold of a sale';
COMMENT ON COLUMN game.market_claim.sold_amount IS 'Rise: OfflineInventorySlot.Info CNT; the pieces sold';
COMMENT ON COLUMN game.market_claim.partner_name IS 'Rise: OfflineInventorySlot.Info BUY; the name of the other side when the entry was made';

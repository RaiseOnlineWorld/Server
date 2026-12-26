-- Phase 8 Task 12 (K223 (2), G-P4-97): the recipient refuses a waiting gift and the Cash goes back.
-- docs/data/tables/cash_shop_order.md. Approved 2026-12-22 (K240 (2)).

ALTER TABLE game.cash_shop_order
    ADD COLUMN refused_at timestamptz,
    ADD CONSTRAINT cash_shop_order_refused_check
        CHECK (refused_at IS NULL OR (recipient_account_id IS NOT NULL AND delivered_at IS NULL));
COMMENT ON COLUMN game.cash_shop_order.refused_at IS 'server: new; a gift: when its recipient refused it and the buyer got the Cash back; NULL = not refused';

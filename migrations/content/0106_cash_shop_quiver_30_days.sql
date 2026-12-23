-- Phase 4 Task 31 (K257 (1)): the Quiver of Eternity lasts 30 days from its delivery. The user bought one in
-- the official web shop; the recording of 2026-12-22 shows its end exactly 720 hours after the delivery.
-- docs/data/tables/cash_shop_product_item.md section 2f.

UPDATE content.cash_shop_product_item
SET duration_hours = 720, row_status = 'observed',
    row_basis = 'K257 (user): 30 days, bought in the official shop and recorded on 2026-12-22; name and text'
WHERE cash_shop_product_id = 287;

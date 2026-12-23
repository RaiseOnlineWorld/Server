-- Phase 4 Task 31 (K249): how long a piece the web shop delivers stays bound to its character.
-- 0 = not bound. Recorded on the official server on 2026-12-22: four pieces of the XP Premium's package
-- carried the flag BOUND and an end exactly seven days (168 hours) after their delivery; the package is the
-- same for Cash (306) and for Action Points (506). docs/data/tables/cash_shop_product_item.md section 2e.

ALTER TABLE content.cash_shop_product_item
    ADD COLUMN bound_hours integer NOT NULL DEFAULT 0,
    ADD CONSTRAINT cash_shop_product_item_bound_hours_check CHECK (bound_hours >= 0);
COMMENT ON COLUMN content.cash_shop_product_item.bound_hours IS 'server: new; unit: hours';

UPDATE content.cash_shop_product_item SET bound_hours = 168
WHERE cash_shop_product_id IN (306, 506)
  AND item_id IN (810410700, 810410800, 810413000, 810417000);

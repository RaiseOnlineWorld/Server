-- Phase 6 Task 3, on its own because it is the one change that is not purely additive: two more places an
-- item can lie in, both owned by a character and never shown as a bag. Table document:
-- docs/data/tables/inventory_slot.md section 7. Approved 2026-12-22 (K231).
--   100 MarketEscrow  slots 0..127  goods on sale
--   101 MarketClaim   slots 0..255  the "My Orders" box
-- Only the slot check is replaced. It accepts everything it accepted before, so every stored row stays
-- valid; the owner check already fits. (102 is Phase 7's, 103 the Clan Bank's: not here.)

ALTER TABLE game.inventory_slot
    DROP CONSTRAINT inventory_slot_slot_number_check,
    ADD CONSTRAINT inventory_slot_slot_number_check CHECK (slot_number >= 0 AND (
        (container = 2 AND slot_number < 32)
        OR (container = 3 AND slot_number < 40)
        OR (container = 4 AND slot_number < 100)
        OR (container = 5 AND slot_number < 160)
        OR (container = 100 AND slot_number < 128)
        OR (container = 101 AND slot_number < 256)));
-- The column's comment stays as its mapping writes it (docs/data/mapping/inventory_slot.toml); the server's
-- own containers from 100 on are named in the mapping's note (enum ServerContainer).

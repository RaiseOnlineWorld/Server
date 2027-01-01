-- P11 follow-ups (sweep A, P11-055; checked again 2026-12-29): the official room servers replicate GameShopTax 3.0
-- (Land of Despair 15000 on 2026-12-26, the Snowball War 18501 on 2026-12-25), every other zone server 2.0
-- (MarketMerchantTaxPercent). A room's setup replicates this one. docs/data/tables/mechanic_setting.md section 2.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('MarketRoomMerchantTaxPercent', 3, 'percent', 'observed', 'GameShopTax 3.0 on the official room servers of Land of Despair (zone 15000, recording of 2026-12-26) and the Snowball War (zone 18501, recording of 2026-12-25); 2.0 on every other zone server', 'the hired-merchant tax a room''s server replicates as GameShopTax, in percent; the tax a sale at a hired merchant pays stays MarketMerchantTaxPercent');

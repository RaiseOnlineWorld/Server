-- K351 (2026-12-26, user: "Ayar olsun" for P9-403 and P9-404): the numbers of the clans and of the market become
-- mechanic settings, loaded at start (ClanRules and MarketRules read them), with the values the code held until now.
-- docs/data/tables/mechanic_setting.md section 2.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('ClanBuildingCostVersion', 1, 'count', 'guessed', 'user decision K227 (3): the buildings follow the Aarvad price list', 'which official price list the clan buildings follow: 1 Aarvad, 2 Galantis; it counts for what is started from then on'),
    ('ClanPremiumCash', 10000, 'count', 'observed', 'PN 17.0.0 picture 72 and official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop', 'the Rise Cash one Clan Premium takes out of the clan''s balance'),
    ('ClanPremiumHours', 720, 'count', 'observed', 'official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop: 30 days', 'how long one purchase of Clan Premium lasts, in hours'),
    ('ClanPremiumExperiencePercent', 20, 'percent', 'observed', 'official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop', 'the experience a member gains from a kill while the clan has Clan Premium, in percent'),
    ('ClanPremiumGoldPercent', 5, 'percent', 'observed', 'official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop', 'the gold of a box a member gains while the clan has Clan Premium, in percent'),
    ('ClanPremiumBattlePoints', 5, 'count', 'observed', 'official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop', 'the battle points a member gains for a rewarded kill while the clan has Clan Premium'),
    ('ClanRefundPercent', 50, 'percent', 'guessed', 'user decision K227 (1)', 'the share of its donations a removed member gets back, in percent'),
    ('ClanBankGrade', 3, 'count', 'guessed', 'user decision K227 (2)', 'the lowest grade of a clan that may put items into the Clan Bank'),
    ('ClanBankSlots', 160, 'count', 'observed', 'PN 17.0.0 picture 71: 5 pages of 32', 'the slots of the Clan Bank; never more than the 256 its container holds'),
    ('MarketTaxPercent', 3, 'percent', 'observed', 'PN 9.5.0; GameAHTax 3.0 in the official recording of 2026-12-22', 'what the seller does not get of a sale in the marketplace, in percent of the price'),
    ('MarketMerchantTaxPercent', 2, 'percent', 'observed', 'GameShopTax 2.0 in the official recording of 2026-12-22 (build 2026-12-17)', 'what the seller does not get of a sale at a hired merchant, in percent of the price'),
    ('MarketTotalMax', 2100000000, 'gold', 'observed', 'the client''s text C9 (docs/phase-6/client-texts.md)', 'the most gold the open orders of one kind of a character ask for together'),
    ('MarketSellerLevelMin', 40, 'count', 'observed', 'PN 3.1.1 (old)', 'the level from which a player may offer goods in the marketplace'),
    ('MarketOrderHours', 24, 'count', 'observed', 'PN 4.3.0', 'how long an order of the marketplace stands, in hours'),
    ('MarketOrderLongHours', 48, 'count', 'observed', 'the official shop: 48 hours with the Craft premium or a Complete one', 'how long an order stands with the Craft premium or a Complete one, in hours'),
    ('MarketZone', 7000, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026): purchases in Dorion only', 'the zone where the marketplace buys and sells (Dorion)'),
    ('MarketClosedChannel', 10, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026): not on channel 10', 'the channel of the marketplace''s zone without a marketplace; 0 = none'),
    ('MarketSalesLimitNone', 8, 'count', 'guessed', 'a guide''s value (docs/research/web/2026-12-22-open-rules.md section 6)', 'the open sales of a player without a premium'),
    ('MarketSalesLimitElite', 8, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026)', 'the open sales of a player with the Elite premium'),
    ('MarketSalesLimitRoyal', 12, 'count', 'guessed', 'ours: between Elite and Farm', 'the open sales of a player with the Royal premium'),
    ('MarketSalesLimitFarm', 16, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026): Farm, XP and Battle', 'the open sales of a player with the Farm, XP or Battle premium'),
    ('MarketSalesLimitCraft', 20, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026)', 'the open sales of a player with the Craft premium'),
    ('MarketSalesLimitComplete', 15, 'count', 'observed', 'the official shop: Complete premium', 'the open sales of a player with a Complete premium'),
    ('MarketBuyLimitNone', 0, 'count', 'guessed', 'ours: the public rules name none', 'the open buy orders of a player without a premium'),
    ('MarketBuyLimitElite', 0, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026): none with Elite', 'the open buy orders of a player with the Elite premium'),
    ('MarketBuyLimitRoyal', 12, 'count', 'guessed', 'ours: as its sales', 'the open buy orders of a player with the Royal premium'),
    ('MarketBuyLimitFarm', 16, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026): Farm, XP and Battle', 'the open buy orders of a player with the Farm, XP or Battle premium'),
    ('MarketBuyLimitCraft', 16, 'count', 'observed', 'official forum post F 31075 (30 Oct 2026)', 'the open buy orders of a player with the Craft premium'),
    ('MarketBuyLimitComplete', 15, 'count', 'guessed', 'ours: as its sales', 'the open buy orders of a player with a Complete premium');

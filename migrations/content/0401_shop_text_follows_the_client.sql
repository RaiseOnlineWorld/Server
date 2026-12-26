-- Phase 8 Task 29 (G-P4-78): the shop's own text follows the client's data. The server already keeps the
-- client's values; here the descriptions of the 32 costumes (XP bonus 3 %), the 19 Defense wings (no battle
-- points) and Regalia of Spirit (weight 200) change, with the basis of their item rows. Rows printed by
-- `python -I tools/cash-shop/generate.py --later <the 53 products>` from data/cash-shop/products.json (docs/phase-8/zones.md section 5).

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Researcher Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 1, 2, 1, 82)
    WHERE cash_shop_product_id = 337;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Researcher Armor (Female) (HP Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 1, 2, 1, 83)
    WHERE cash_shop_product_id = 260;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Researcher Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 1, 1, 1, 84)
    WHERE cash_shop_product_id = 338;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Researcher Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 1, 1, 1, 85)
    WHERE cash_shop_product_id = 259;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Piel Roja Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 3, 2, 1, 86)
    WHERE cash_shop_product_id = 339;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Piel Roja Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 3, 2, 1, 87)
    WHERE cash_shop_product_id = 258;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Piel Roja Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 3, 1, 1, 88)
    WHERE cash_shop_product_id = 340;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Piel Roja Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 3, 1, 1, 89)
    WHERE cash_shop_product_id = 257;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Malicious Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 4, 2, 1, 90)
    WHERE cash_shop_product_id = 341;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Malicious Armor (Female) (HP Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 4, 2, 1, 91)
    WHERE cash_shop_product_id = 256;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Malicious Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 4, 1, 1, 92)
    WHERE cash_shop_product_id = 342;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Malicious Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 4, 1, 1, 93)
    WHERE cash_shop_product_id = 255;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Banishment Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 2, 2, 1, 94)
    WHERE cash_shop_product_id = 343;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Banishment Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 2, 2, 1, 95)
    WHERE cash_shop_product_id = 254;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Banishment Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 2, 1, 1, 96)
    WHERE cash_shop_product_id = 346;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Banishment Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 1, 2, 1, 1, 97)
    WHERE cash_shop_product_id = 253;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Manifestation Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 1, 2, 1, 98)
    WHERE cash_shop_product_id = 347;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Manifestation Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 1, 2, 1, 99)
    WHERE cash_shop_product_id = 252;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Manifestation Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 1, 1, 1, 100)
    WHERE cash_shop_product_id = 348;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Manifestation Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 1, 1, 1, 101)
    WHERE cash_shop_product_id = 251;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Flame Wizard Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 3, 2, 1, 102)
    WHERE cash_shop_product_id = 349;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Flame Wizard Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 3, 2, 1, 103)
    WHERE cash_shop_product_id = 250;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Flame Wizard Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 3, 1, 1, 104)
    WHERE cash_shop_product_id = 350;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Flame Wizard Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 3, 1, 1, 105)
    WHERE cash_shop_product_id = 249;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('High Priest Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 4, 2, 1, 106)
    WHERE cash_shop_product_id = 351;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('High Priest Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 4, 2, 1, 107)
    WHERE cash_shop_product_id = 248;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('High Priest Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 4, 1, 1, 108)
    WHERE cash_shop_product_id = 352;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('High Priest Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 4, 1, 1, 109)
    WHERE cash_shop_product_id = 247;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Monarch Armor (Female) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 2, 2, 1, 110)
    WHERE cash_shop_product_id = 353;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Monarch Armor (Female) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 2, 2, 1, 111)
    WHERE cash_shop_product_id = 246;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Monarch Armor (Male) (Defense)', E'Defense : 50\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 2, 1, 1, 112)
    WHERE cash_shop_product_id = 354;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Monarch Armor (Male) (Hp Bonus)', E'HP Bonus 300\nXP Bonus 3%\nDefense Bonus against all monsters 2%\nAttack Bonus against all monsters 1%\nChange your outfit to look different.\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, 2, 2, 1, 1, 113)
    WHERE cash_shop_product_id = 245;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Midnight Sapphire Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 208)
    WHERE cash_shop_product_id = 372;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Moonlit Fuchsia Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 210)
    WHERE cash_shop_product_id = 373;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Flameborn Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 212)
    WHERE cash_shop_product_id = 374;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Azure Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 214)
    WHERE cash_shop_product_id = 375;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Violet Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 216)
    WHERE cash_shop_product_id = 376;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Blaze Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 218)
    WHERE cash_shop_product_id = 377;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Forestflare Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 220)
    WHERE cash_shop_product_id = 378;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Inferno Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 222)
    WHERE cash_shop_product_id = 379;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Midnight Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 224)
    WHERE cash_shop_product_id = 380;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Silvershade Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 226)
    WHERE cash_shop_product_id = 381;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Jadeflare Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 228)
    WHERE cash_shop_product_id = 384;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Aerothorn Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 230)
    WHERE cash_shop_product_id = 385;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Stormtail Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 232)
    WHERE cash_shop_product_id = 388;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Faenight Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 234)
    WHERE cash_shop_product_id = 392;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Aetherion Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 236)
    WHERE cash_shop_product_id = 398;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Virelith Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 238)
    WHERE cash_shop_product_id = 393;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Fallen Angel Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 240)
    WHERE cash_shop_product_id = 395;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Angelic Wings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 242)
    WHERE cash_shop_product_id = 396;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Nyxwings (Defense)', E'Defense : 50\nRight click on it to equip.\ncannot be traded.\nRequired level: 1\nLasts 30 days.', 1, 30, NULL, NULL, NULL, 1, 244)
    WHERE cash_shop_product_id = 397;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Regalia of Spirit (Left Item Slot)', E'[30 Days]\nHP Bonus : 150\nMax Weight Bonus : 200\nMagic Bonus : 24\nDefense Bonus : 30\nAttack Bonus against All Monsters : %1\nDefense Bonus against All Monsters : %1', 2, 30, NULL, NULL, NULL, NULL, 351)
    WHERE cash_shop_product_id = 496;

UPDATE content.cash_shop_product SET (name, description, currency, duration_days, nation, class, gender, required_level, sort_order) =
    ROW('Regalia of Spirit (Left Item Slot)', E'[30 Days]\nHP Bonus : 150\nMax Weight Bonus : 200\nMagic Bonus : 24\nDefense Bonus : 30\nAttack Bonus against All Monsters : %1\nDefense Bonus against All Monsters : %1', 3, 30, NULL, NULL, NULL, NULL, 365)
    WHERE cash_shop_product_id = 299;

DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id IN (245, 246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 299, 337, 338, 339, 340, 341, 342, 343, 346, 347, 348, 349, 350, 351, 352, 353, 354, 372, 373, 374, 375, 376, 377, 378, 379, 380, 381, 384, 385, 388, 392, 393, 395, 396, 397, 398, 496);

DELETE FROM content.cash_shop_product_premium WHERE cash_shop_product_id IN (245, 246, 247, 248, 249, 250, 251, 252, 253, 254, 255, 256, 257, 258, 259, 260, 299, 337, 338, 339, 340, 341, 342, 343, 346, 347, 348, 349, 350, 351, 352, 353, 354, 372, 373, 374, 375, 376, 377, 378, 379, 380, 381, 384, 385, 388, 392, 393, 395, 396, 397, 398, 496);

INSERT INTO content.cash_shop_product_item (cash_shop_product_id, item_id, item_count, use_count, duration_hours, row_status, row_basis) VALUES
    (337, 803270001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (337, 803280001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (260, 803270000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (260, 803280000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (338, 803130001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (338, 803140001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (259, 803130000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (259, 803140000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (339, 803190001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (339, 803200001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (258, 803190000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (258, 803200000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (340, 803290001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (340, 803300001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (257, 803290000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (257, 803300000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (341, 803210001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (341, 803220001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (256, 803210000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (256, 803220000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (342, 803230001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (342, 803240001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (255, 803230000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (255, 803240000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (343, 803250001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (343, 803260001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (254, 803250000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (254, 803260000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (346, 803150001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (346, 803160001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (253, 803150000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (253, 803160000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (347, 802990001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (347, 803000001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (252, 802990000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (252, 803000000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (348, 803170001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (348, 803180001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (251, 803170000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (251, 803180000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (349, 803050001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (349, 803060001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (250, 803050000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (250, 803060000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (350, 803070001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (350, 803080001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (249, 803070000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (249, 803080000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (351, 803090001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (351, 803100001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (248, 803090000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (248, 803100000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (352, 803110001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (352, 803120001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (247, 803110000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (247, 803120000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (353, 803010001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (353, 803020001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (246, 803010000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (246, 803020000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (354, 803030001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (354, 803040001, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (245, 803030000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (245, 803040000, 1, NULL, 720, 'observed', 'shop name, price (1600 Rise Cash = the client''s exchange group), race and variant: helmet and body; differs: XP percent: shop 2, client 3; the description follows the client (G-P4-78)'),
    (372, 810638361, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (373, 810638351, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (374, 810638341, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (375, 810638331, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (376, 810638321, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (377, 810638311, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (378, 810638301, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (379, 810638291, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (380, 810638281, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (381, 810638271, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (384, 810638231, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (385, 810638211, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (388, 810638141, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (392, 810638081, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (398, 810638071, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (393, 810638061, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (395, 810638031, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (396, 810638021, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (397, 810638011, 1, NULL, 720, 'observed', 'name and variant in the client''s exchange group WingExchange; differs: battle points: shop 2, client 0; the description follows the client (G-P4-78)'),
    (496, 810414400, 1, NULL, 720, 'observed', 'name; Left Item Slot is the client''s slot code 121 (its twin of code 120 is the other slot); differs: weight: shop 150, client 200; the description follows the client (G-P4-78)'),
    (299, 810414400, 1, NULL, 720, 'observed', 'name; Left Item Slot is the client''s slot code 121 (its twin of code 120 is the other slot); differs: weight: shop 150, client 200; the description follows the client (G-P4-78)');



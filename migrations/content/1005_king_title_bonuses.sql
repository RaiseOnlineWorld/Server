-- Phase 11 forum work packages, group 2, WP-2.1: what the titles of the king give and who may hold them, from the
-- official king guide F 18550 (2023-09-26, the roles page of its infographics; read 2026-12-29,
-- docs/research/guide/forum-2026-12-29.md, King and kingdom G9). Migration 0361 seeded the titles without a bonus and
-- without a condition because no source was known then. Table documents: docs/data/tables/king_title.md,
-- king_title_bonus.md. Kinds: EExternalBonusTypes; classes: ClassType (1 Warrior, 2 Rogue, 3 Mage, 4 Priest); gender:
-- ECharacterGender (2 Female). Every value lies inside the client's BONUS_CLAMPLIMIT.
--
-- The guide in our words: Queen (women only) all stats +5; Prince HP +150; General attack and physical defence +3 %
-- against every class; Warlord (Warriors only), Archmage (Mages only) and Guard Captain physical defence +30; Healer
-- (Priests only) heals 5 % more; Bounty Hunter (Rogues only) battle points +3; Gatherer gathering XP +10 %; Crafter
-- crafting XP +10 %; Gambler a free second Lucky Draw ticket for every ticket bought; Trader no tax at the Auction House
-- and at the offline merchant; Greedy gold +5 %; Scholar XP +5 %; Foolish attack and physical defence -5 % against
-- monsters. The King's own title gives nothing (the King's Cape has no bonus).
-- A database whose operator has written its own conditions or bonuses keeps them: only the empty seed is filled.

UPDATE content.king_title AS t SET
    required_class = c.required_class,
    required_gender = c.required_gender
FROM (VALUES
    (2::smallint, NULL::smallint, 2::smallint),
    (5, 1, NULL),
    (6, 3, NULL),
    (7, 4, NULL),
    (9, 2, NULL)
) AS c (title_id, required_class, required_gender)
WHERE t.title_id = c.title_id AND t.required_class IS NULL AND t.required_gender IS NULL;

INSERT INTO content.king_title_bonus (title_id, bonus_type, value, is_percent)
SELECT b.title_id, b.bonus_type, b.value, b.is_percent
FROM (VALUES
    (2::smallint, 1, 5, false),     -- Queen: AllStat
    (3, 7, 150, false),             -- Prince: MaxHpBonus
    (4, 26, 3, true),               -- General: PhysicalAttackAgainstWarrior
    (4, 27, 3, true),               --          PhysicalAttackAgainstRogue
    (4, 28, 3, true),               --          PhysicalAttackAgainstMage
    (4, 29, 3, true),               --          PhysicalAttackAgainstPriest
    (4, 31, 3, true),               --          PhysicalDefenseAgainstWarrior
    (4, 32, 3, true),               --          PhysicalDefenseAgainstRogue
    (4, 33, 3, true),               --          PhysicalDefenseAgainstMage
    (4, 34, 3, true),               --          PhysicalDefenseAgainstPriest
    (5, 9, 30, false),              -- Warlord: PhysicalDef
    (6, 9, 30, false),              -- Archmage: PhysicalDef
    (7, 20, 5, true),               -- Healer: HealBooster
    (8, 9, 30, false),              -- Guard Captain: PhysicalDef
    (9, 21, 3, false),              -- Bounty Hunter: BattlePoint
    (10, 24, 10, true),             -- Gatherer: GatheringXp
    (11, 25, 10, true),             -- Crafter: CraftingXp
    (12, 45, 1, false),             -- Gambler: LuckyTicketBonus (a privilege)
    (13, 36, 1, false),             -- Trader: FreeAHTax (a privilege)
    (13, 37, 1, false),             --         FreeMerchantTax (a privilege)
    (14, 22, 5, true),              -- Greedy: EarnedDropGold
    (15, 23, 5, true),              -- Scholar: MonsterXp
    (16, 30, -5, true),             -- Foolish: PhysicalAttackAgainstMonster
    (16, 35, -5, true)              --          PhysicalDefenseAgainstMonster
) AS b (title_id, bonus_type, value, is_percent)
WHERE NOT EXISTS (SELECT 1 FROM content.king_title_bonus);

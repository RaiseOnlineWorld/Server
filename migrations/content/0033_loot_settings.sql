-- Phase 3 Task 30: the constants of drop and loot, as named mechanic constants of
-- content.mechanic_setting (D-7; docs/data/tables/mechanic_setting.md section 2).
--
-- LootOwnershipMs and LootBoxLifeMs are ours: the DropBox_C Blueprint that holds the owner's right
-- and the box life is not in the executable (docs/phase-3/formulas-progression-loot.md 5.5, O6). The
-- user approved both in the first batch of Task 37a (K146): LootOwnershipMs 30000 guessed (no
-- two-character capture, K140 U-2), LootBoxLifeMs 30000 observed (official session 2026-12-12: 16
-- unlooted boxes closed 29.8-30.5 s after they opened, official-session-mining.md section 12).
--
-- The other twelve keys are the compiled tunables and runtime globals the ported loot bodies read
-- (the owner selection 0x145787800, the box drop type 0x145798030, the drop generator 0x1457921B0;
-- fpl 0.4, 5.1-5.3): the values of the analysed client image, status guessed, source their address
-- (K141 porting rule 6). K151 approved the compiled tunables of the ported bodies at those values.
-- Each key has a row in docs/phase-3/guessed-values.md (R-PROTO-10).
--
-- LootRangeCm (K159, the user's decision of 2026-12-14): the loot range, 1100 cm guessed, the same as
-- NpcInteractionRangeCm; the 38 official TryToLootBox calls of 2026-12-12 reached 41 / 182 / 774 cm.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('LootOwnershipMs', 30000, 'ms', 'guessed',
     'K146 (Task 37a): ours, the DropBox_C Blueprint is not in the executable (fpl 5.5, O6); no two-character capture (K140 U-2)',
     'how long the loot owner and its list alone may take from a box after it appears; then anyone may'),
    ('LootBoxLifeMs', 30000, 'ms', 'observed',
     'K146 (Task 37a): official session 2026-12-12, 16 unlooted boxes closed 29.8-30.5 s after they opened (official-session-mining.md 12)',
     'the life of a loot box whose monster template has no box_life; it restarts at the owner''s first open of a box with content'),
    ('LootSoloGroupKeyBase', 255, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB510 (fpl 0.4, 5.1), K151',
     'the base of the group key of a solo damager in the owner modes 1, 2 and 8: base + 100 + its id'),
    ('LootPartyCoinFactor', 0.3, 'factor', 'guessed',
     'compiled value of the client''s settings float 0x14BEEB57C (fpl 0.4, 5.3), K151',
     'the party gold factor of gold mode 1 and of GetPartyCoinDrop'),
    ('LootDropRateBonusOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB698 (fpl 0.4, 5.3), K151',
     'non-zero: the looter''s m_IncreaseDropRateItem raises the drop chance'),
    ('LootGoldMode', 3, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB6B8 (fpl 0.4, 5.3), K151',
     'the gold mode of the drop generator: 1, 2 or 3'),
    ('LootBoxTypeLowRollMax', 2000, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB7EC (fpl 0.4, 5.2), K151',
     'the box drop type roll of title 3: a roll of 1..10000 at most this gives type 0'),
    ('LootBoxTypeMiddleRollSpan', 4000, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB7F0 (fpl 0.4, 5.2), K151',
     'the box drop type roll of title 3: a roll above LootBoxTypeLowRollMax + this gives type 2, else type 1'),
    ('LootPremiumOnlyGateOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB7FD (fpl 0.4, 5.3), K151',
     'non-zero: a monster with a premium list drops only for a looter with one of its premium types'),
    ('LootPlayerCounterGate', 36000, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEC41C (fpl 0.4, 5.3 gate 3), K151',
     'the per-player drop gate of the generator over two looter fields without a reflected name'),
    ('LootBoxDropTypeOn', 0, 'count', 'guessed',
     'runtime global 0x14C48DF4C, 0 in the analysed client image (fpl 5.1, 5.2), K151',
     'non-zero: the box drop type is rolled from the title at the spawn and the owner modes other than 0 run'),
    ('LootPartyDropAverageOn', 0, 'count', 'guessed',
     'runtime global 0x14C48DFDA, 0 in the analysed client image (fpl 5.3 gate 6), K151',
     'non-zero: the drop percent of a looter in a party is its party''s average'),
    ('LootDropEventPercent', 0, 'percent', 'guessed',
     'runtime global 0x14C48DEF1, 0 in the analysed client image (fpl 5.3), K151',
     'the global drop event percent added to every slot''s chance'),
    ('LootStopFlags', 0, 'count', 'guessed',
     'runtime global 0x14C48DF38, 0 in the analysed client image (fpl 5.3), K151',
     'the flag word of the drop generator: bit 18 stops every drop, bit 29 the gold, bit 30 the items'),
    ('LootRangeCm', 1100, 'cm', 'guessed',
     'K159: the same as NpcInteractionRangeCm; the 38 official TryToLootBox calls of 2026-12-12 reached 41 / 182 / 774 cm (min / median / max, player to box)',
     'the farthest a player may be from a loot box, or from the NPC a chest request names, for the request to be served');

-- Phase 3 Task 29: the constants of HP and MP regeneration, as named mechanic constants of
-- content.mechanic_setting (D-7; docs/data/tables/mechanic_setting.md section 2).
--
-- One regeneration tick of a player is the port of the client's HPTimeChange (thunk 0x14553F480,
-- body 0x145794D80; docs/phase-3/formulas-progression-loot.md section 4.1, K141). The body has no
-- native caller and its last-tick stamp is never read, so the interval of the driver is server code
-- (fpl section 4.4): RegenIntervalMs is the observed interval Task 37a approved (K146).
--
-- The six switches and chances are compiled tunables the body reads from the client's settings
-- block (fpl section 0.4): K151 approved each at its compiled value, status guessed, source its
-- address. The switch that stops the whole tick (0x14BEEB934) is Task 24's SpecialDamageMode: one
-- key per address (K141 porting rule 6).
--
-- A monster's regeneration has no client body. The official session of 2026-12-12 shows it
-- (docs/phase-3/official-session-mining.md section 2): every one of the 33 gains between two hits
-- is trunc(5 % of the maximum HP), also in combat (observed), and two monsters bound the period to
-- 8.35 .. 9.55 s. MonsterRegenIntervalMs is a value inside that bound (guessed; HDKO's 15 s of
-- magst F14 lies outside it). The user approved both monster rows (K160, 2026-12-14). Which
-- monsters regenerate: every living one; the client's IsHPRegeneration (families 180, 181, 251, 252)
-- does not gate it, the regenerating monsters observed are families 20, 25, 26 and 28.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('RegenIntervalMs', 5000, 'ms', 'observed',
     'observation-offline.md 7.3 (median 5.10 s / 5.08 s); official session 2026-12-12 (official-session-mining.md 7: 311 standing ticks, median 5.081 s); approved K146',
     'how often a player''s regeneration tick (HPTimeChange, fpl 4.1) runs; the driver is server code (fpl 4.4)'),
    ('HpRegenProcOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB69D (fpl 0.4, 4.1), K151',
     'non-zero: the item HP-regeneration proc of the tick runs (a roll of 1 ..= 10000 at most m_IncreaseHPRegenSuccessRate)'),
    ('MpRegenProcOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB69E (fpl 0.4, 4.1), K151',
     'non-zero: the item MP-regeneration proc of the tick runs (a roll of 1 ..= 10000 at most m_IncreaseMPRegenSuccessRate)'),
    ('LowHp10TriggerOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB6A3 (fpl 0.4, 4.3), K151',
     'non-zero: the 10 % low-HP set-item trigger of the tick runs'),
    ('LowHp20TriggerOn', 1, 'count', 'guessed',
     'compiled value of the client''s settings byte 0x14BEEB6A5 (fpl 0.4, 4.3), K151',
     'non-zero: the 20 % low-HP set-item trigger of the tick runs'),
    ('LowHp20TriggerChance', 5000, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB6A8 (fpl 0.4, 4.3), K151',
     'the chance of the 20 % low-HP trigger, of 10000: 10000 fires without a roll, else a roll of 0 ..= 10000 below it'),
    ('LowHp10TriggerChance', 10000, 'count', 'guessed',
     'compiled value of the client''s settings word 0x14BEEB6AC (fpl 0.4, 4.3), K151',
     'the chance of the 10 % low-HP trigger, of 10000: 10000 fires without a roll, else a roll of 0 ..= 10000 at most it'),
    ('MonsterRegenIntervalMs', 9000, 'ms', 'guessed',
     'official session 2026-12-12 (official-session-mining.md 2): two monsters bound the period to 8.35 .. 9.55 s; 9000 lies inside the bound; no client body (fpl 4.4); K160',
     'how often a living monster regenerates, also in combat'),
    ('MonsterRegenPercent', 5, 'percent', 'observed',
     'official session 2026-12-12 (official-session-mining.md 2): 33 of 33 gains between two hits are trunc(5 % x maximum HP), also in combat (Bandit Mage 164, Stalker 144, Treant 172, Mountain Harpie 824, Cunning Harpie 1397, Flame Rock 819, Poisonous Rock 568); K160',
     'the share of its maximum HP a living monster regains per tick, truncated');

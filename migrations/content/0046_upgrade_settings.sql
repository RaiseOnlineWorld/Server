-- Phase 4 Task 11a (K188; user, 2026-12-20): two switches of the client's rewindable upgrade executor
-- (0x1457BA9D0) at their compiled values, guessed as the tunables of K151: the official server may run
-- others. Read by Task 11b.

INSERT INTO content.mechanic_setting (setting_key, value, unit, status, source, note) VALUES
    ('RewindableUpgradeRateBonusOn', 1, 'count', 'guessed', 'compiled value of the client''s settings byte 0x14BEEB696 (executor 0x1457BA9D0), K188', 'non-zero: the equipment bonus m_IncreaseRewindableUpgradeRate raises the chance of a relic or Nyra upgrade'),
    ('RewindablePassCouponOn', 1, 'count', 'guessed', 'compiled value of the client''s settings byte 0x14BEEB7BE (executor 0x1457BA9D0), K188', 'non-zero: the guaranteed relic scroll 810421000 is accepted');

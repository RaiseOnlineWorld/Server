-- P9-170 (G-P3-131): a monster's regeneration interval is measured. The official recordings of 2026-12-25 and
-- 2026-12-26 (docs/phase-9/k357-data/k357-monsters-seen.csv, K357) show 5 % of the maximum HP per tick every
-- 8.94 to 9.13 s on four monsters (Black Mummy 9.04, Graveguard 9.02, Soul 9.13, Wumbat 8.94), inside the bound
-- 8.35 .. 9.55 s of the 2026-12-12 session. The value 9000 ms stays; its status moves from guessed to observed.
-- Which families regenerate (the client's IsHPRegeneration, families 180, 181, 251 and 252) is still open.

UPDATE content.mechanic_setting SET status = 'observed', source = 'official recordings of 2026-12-25 and 2026-12-26 (docs/phase-9/k357-data/k357-monsters-seen.csv, K357): 5 % per tick every 8.94 to 9.13 s on four monsters (Black Mummy 9.04, Graveguard 9.02, Soul 9.13, Wumbat 8.94); inside the bound 8.35 .. 9.55 s of the 2026-12-12 session; K160'
WHERE setting_key = 'MonsterRegenIntervalMs' AND value = 9000;

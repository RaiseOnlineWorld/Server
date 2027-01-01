-- Forum work package WP-1.2 (K411, user 2026-12-29): the upgrade chances the official guides state replace the
-- guessed start values of content 0045, each row with its source; the rest stays guessed.
-- - Anvil (F 11848 / F 11847 chart, redone for patch 4.0.0 on 2022-12-28): to +2 and +3 Certain for every quality;
--   with the Arcana Scroll to +2..+5 Certain for every quality and to +6 for Common. The other cells keep the HDKO
--   numbers in the official order of the chart (K411 (4), guessed): a cell below Certain is never 100 %, a lower
--   category of the same step is never above a higher one. Common +4, +5, +6 take the HDKO value of Rare at the same
--   step; Unique +6 (Low) is held at the Epic +6 (Medium) value. Gathering tools (item_type 4) are not in the chart
--   and keep their rows.
-- - The Refinement Scroll always succeeds (F 20468).
-- - Refined Item Upgrade Scroll 25 % per step, 50 % with the Lucky Charm (F 20468 / F 20484, 2024-07-19, edited
--   2026-10-05).
-- - Every enchant succeeds (F 11847 chart, 2022-12-28: adding stat points to armour always works).
-- - Accessory degrade only for Epic (class 3) and Unique (class 34) at +4 and +5 (F 21292 / F 21293, 2025-06-05):
--   the other degrade chances go, so the server refuses those degrades (no chance stored).
-- A row an operator changed (its status is no longer 'guessed') is left as it is. Design and table:
-- docs/data/tables/upgrade_rate.md section 7. The statements were written from the rows of content 0045.

-- Certain (100 %) to +2 and +3 for every quality of weapons and armour, with or without a booster (72 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 10000, boosted_rate_basis_points = 0, row_status = 'observed', row_basis = 'official: Certain (100 %) to +2 and +3 for every quality, F 11848 chart (patch 4.0.0, 2022-12-28) (K411)'
    WHERE item_type IN (1, 2) AND item_class IN (1, 2, 3, 33) AND item_grade IN (1, 2) AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Very High to +4, class 1; Certain with the Arcana Scroll (12 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 9500, boosted_rate_basis_points = 500, row_status = 'guessed', row_basis = 'rate: Very High to +4, the HDKO value of Rare at the same step (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 1 AND item_grade = 3 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Very High to +4, class 2; Certain with the Arcana Scroll (10 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 9500, boosted_rate_basis_points = 500, row_status = 'guessed', row_basis = 'rate: Very High to +4, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 2 AND item_grade = 3 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- High to +4, class 3; Certain with the Arcana Scroll (8 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 5280, boosted_rate_basis_points = 4720, row_status = 'guessed', row_basis = 'rate: High to +4, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 3 AND item_grade = 3 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- High to +4, class 33; Certain with the Arcana Scroll (6 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 7000, boosted_rate_basis_points = 3000, row_status = 'guessed', row_basis = 'rate: High to +4, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 33 AND item_grade = 3 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- High to +5, class 1; Certain with the Arcana Scroll (12 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 9500, boosted_rate_basis_points = 500, row_status = 'guessed', row_basis = 'rate: High to +5, the HDKO value of Rare at the same step (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 1 AND item_grade = 4 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- High to +5, class 2; Certain with the Arcana Scroll (10 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 9500, boosted_rate_basis_points = 500, row_status = 'guessed', row_basis = 'rate: High to +5, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 2 AND item_grade = 4 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Medium to +5, class 3; Certain with the Arcana Scroll (8 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 3960, boosted_rate_basis_points = 6040, row_status = 'guessed', row_basis = 'rate: Medium to +5, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 3 AND item_grade = 4 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Medium to +5, class 33; Certain with the Arcana Scroll (6 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 7000, boosted_rate_basis_points = 3000, row_status = 'guessed', row_basis = 'rate: Medium to +5, HDKO (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 33 AND item_grade = 4 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Medium to +6, Common: no longer Certain; Certain with the Arcana Scroll (12 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 8000, boosted_rate_basis_points = 2000, row_status = 'guessed', row_basis = 'rate: Medium to +6, the HDKO value of Rare at the same step (HDKO in the official order (K411 (4), guessed)); with the Arcana Scroll Certain (official, F 11848 chart (patch 4.0.0, 2022-12-28))'
    WHERE item_type IN (1, 2) AND item_class = 1 AND item_grade = 5 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Low to +6, Unique: not above the Epic Medium of the same step; Medium with the Arcana Scroll (6 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 3960, boosted_rate_basis_points = 1000, row_status = 'guessed', row_basis = 'rate: Low to +6, not above the Epic Medium of the same step (HDKO in the official order (K411 (4), guessed)); Arcana +10 points, Medium (HDKO, guessed)'
    WHERE item_type IN (1, 2) AND item_class = 33 AND item_grade = 5 AND required_item_id IN (379016000, 379021000, 379023000, 379024000, 379205000, 379221000) AND row_status = 'guessed';

-- Refined Item Upgrade Scroll 25 % per step, 50 % with the Lucky Charm (80 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 2500, boosted_rate_basis_points = 2500, row_status = 'observed', row_basis = 'official: each refined step 25 %, 50 % with the Lucky Charm; F 20468 / F 20484 (2024-07-19, edited 2026-10-05) (K411)'
    WHERE required_item_id = 379257000 AND row_status = 'guessed';

-- The Refinement Scroll always succeeds (16 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 10000, boosted_rate_basis_points = 0, row_status = 'observed', row_basis = 'official: the refinement of Epic and Unique +7..+9 succeeds 100 %; F 20468 (2024-07 text, edited 2026-10-05) (K411)'
    WHERE required_item_id = 379256000 AND row_status = 'guessed';

-- Every enchant (stat points on armour) always succeeds (244 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 10000, boosted_rate_basis_points = 0, row_status = 'observed', row_basis = 'official: adding stat points to armour always works; F 11847 chart (patch 4.0.0, 2022-12-28) (K411)'
    WHERE item_type = 1 AND required_item_id IN (379022000, 379030000, 379031000, 379033000, 379041000, 379042000, 379043000, 379045000, 379206000, 379208000, 379209000, 379211000, 379222000, 379223000, 379224000, 379226000) AND row_status = 'guessed';

-- Accessory degrade only for Epic (3) and Unique (34) at +4 and +5: the Rare rows and the rows of +2 and +3 go (6 rows).

DELETE FROM content.upgrade_rate WHERE item_type = 3 AND required_item_id IN (379167000, 379168000, 379169000) AND item_grade IN (2, 3) AND row_status = 'guessed';

-- The degrade rows that stay: Epic and Unique +5 to +4 and +4 to +3 (4 rows).

UPDATE content.upgrade_rate SET rate_basis_points = 10000, boosted_rate_basis_points = 0, row_status = 'guessed', row_basis = 'official scope: only Epic and Unique +4 and +5 degrade, F 21292 / F 21293 (2025-06-05); the chance: no source, the fee is the only cost (K188)'
    WHERE item_type = 3 AND required_item_id IN (379168000, 379169000) AND item_grade IN (4, 5) AND row_status = 'guessed';


-- Phase 11 forum work packages, group 2 (clan and king): official forum values for the clan and the event rooms, for a
-- database seeded before (docs/research/guide/forum-2026-12-29.md, Part 2; K411, last sentence: the values the forum
-- states and the user did not overturn are applied with their source). A value the operator changed is kept.

-- (1) WP-2.8: Tavern level 1 on the Galantis price list takes 0.2 minutes = 12 s, as every other first level and twice the
-- Aarvad 6 s. The official tables print it "0,2 (1 sn)" (F 31129, 2026-11-12, and its twin F 30894); migration 0260
-- copied the 1 s of the parenthesis (docs/research/web/tables/01-clan-buildings.md). The research CSV keeps the print.
UPDATE content.clan_building_level SET upgrade_seconds = 12
WHERE cost_version = 2 AND building_id = 14 AND level = 1 AND upgrade_seconds = 1;

-- (2) WP-2.5: no surrender vote in the first 5 minutes after entering the event: official (F 30904, 2026-07-17, the
-- same rule as PN 14.0.0); the value 300000 was ours until now.
UPDATE content.mechanic_setting SET
    status = 'observed',
    source = 'official forum F 30904 (2026-07-17, read 2026-12-29): no surrender vote in the first 5 minutes after entering the event (docs/research/guide/forum-2026-12-29.md, Surrender U1)'
WHERE setting_key = 'EventSurrenderEarliestMs' AND value = 300000;

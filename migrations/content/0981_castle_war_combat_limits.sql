-- PN 10.0.6 item 11 (17 May 2025): on the Castle Defence War's map the Stealth Potion is not used, and Bloodlust, Curse
-- and Great Cause are not cast on the royal gates and the central monument (docs/research/guide/events-2026-12-29.md
-- section 6, WP-E 4). The skills are the 17.0.1 client's MAGIC rows of those names. Swap inside the castle (PN 11.0.0
-- item 18) is already the level's own skill area (content.map_region_skill_rule). A database whose events were seeded
-- before gets the lists here; a new database gets the same from the seed (`ro-import level-spawner`:
-- level_spawner/settings.rs CASTLE_WAR_COMBAT_LIMITS, the same text). Lists the operator has set already are kept.

UPDATE content.event_definition SET
    configuration = '{"refused_skills": [30075636], "refused_on_war_objects": [30155870, 30156890, 30156982, 30159965, 30161077, 30321662, 30322646, 30322682, 30325757, 30326741]}'::jsonb || configuration,
    row_basis = row_basis || '; combat limits of PN 10.0.6 item 11 (17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes): the Stealth Potion is not used on the map (its skill 30075636); Bloodlust (30159965, 30161077, 30325757, 30326741), Curse (30155870, 30156982, 30321662, 30322646) and Great Cause (30156890, 30322682) are not cast on the royal gates and the central monument (the skill ids of the 17.0.1 client''s MAGIC rows of those names; the item-only Curse row 29951764 is left out); the refusal''s answer is guessed'
WHERE code = 'castle_defence_war' AND NOT configuration ? 'refused_skills';

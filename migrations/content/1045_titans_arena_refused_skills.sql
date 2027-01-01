-- Phase 11 BATCH24-Q (P11-101): Titan's Arena's own combat limits (docs/research/guide/events-2026-12-29.md section 7,
-- WP-F 4). While the fight runs, Bloodlust is not cast (official forum thread 20957, edited 27 Mar 2025) and the Stealth
-- Potion is not used (PN 10.0.6, 17 May 2025). The skills are the 17.0.1 client's MAGIC rows of those names, the same
-- ids the castle war's limits use (content 0981): the Stealth Potion's skill 30075636 and Bloodlust's 30159965,
-- 30161077, 30325757, 30326741. The server refuses them on the arena while the fight runs
-- (`ro_game::event::titan_combat`, `ro_game::magic::gates::titan_arena_rule`); the refusal's answer, and that the limit
-- holds on the whole arena, are guessed. Event -105 comes from content 0912 alone (no seed), so this migration is its
-- only source. A list the operator has set already is kept. Data only.

UPDATE content.event_definition SET
    configuration = '{"refused_skills": [30075636, 30159965, 30161077, 30325757, 30326741]}'::jsonb || configuration,
    row_basis = row_basis || '; combat limits (content 1045): Bloodlust is not cast in the fight (official forum thread 20957, edited 27 Mar 2025; skills 30159965, 30161077, 30325757, 30326741) and the Stealth Potion is not used (PN 10.0.6, 17 May 2025, https://www.riseonlineworld.com/en/patch-notes/patch-notes10-0-6-patch-notes; skill 30075636), the 17.0.1 client''s MAGIC rows of those names; the refusal''s answer and the whole arena as its place are guessed'
WHERE code = 'five_clan_crystal' AND NOT configuration ? 'refused_skills';

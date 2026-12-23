-- Phase 4, decision K280 (the user, 2026-12-23): the 43 proposed monster swing skills of content 0131 are
-- switched on beside the three of K241 (3). Design: docs/data/tables/npc_swing_skill.md section 4; evidence and
-- rules: docs/phase-4/monster-skills.md.
--
-- Every one stays guessed: the skill is matched by the monster's kind and level, the 20 percent is the share the
-- two harpies of the official session show, and no recording shows these monsters cast. A recording that shows a
-- different skill for a monster corrects its row; each stays on the Phase 9 list until measured (K280).

UPDATE content.npc_swing_skill
SET is_enabled = true,
    row_basis = 'switched on by the user unmeasured (K280); ' || row_basis
WHERE NOT is_enabled
  AND row_status = 'guessed'
  AND row_basis LIKE 'proposal, %';

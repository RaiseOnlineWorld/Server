-- Phase 4 (K238, K239, 2026-12-22): the day a drop chance was measured, and 0 as a drop chance.
-- Design: docs/data/tables/monster_drop_slot.md, exchange_reward.md.
--
-- verified_on is the day of the recording a chance was measured in. It is NULL for every row at first; a
-- later measurement writes its own day. A chance from patch notes or research is no recording: it keeps
-- NULL, and its source stands in data/official-values/.
--
-- 0 = "drops nothing" (K238). Content 0022 refused it: only NULL was off. The loader reads 0 and NULL alike:
-- the slot is skipped without a draw. NULL stays "nobody entered a chance".

ALTER TABLE content.monster_drop_slot ADD COLUMN verified_on date;
ALTER TABLE content.exchange_reward ADD COLUMN verified_on date;
COMMENT ON COLUMN content.monster_drop_slot.verified_on IS 'server: new; the day of the recording the chance was measured in; NULL = not measured by a recording (K239)';
COMMENT ON COLUMN content.exchange_reward.verified_on IS 'server: new; the day of the recording the chance was measured in; NULL = not measured by a recording (K239)';

ALTER TABLE content.monster_drop_slot
    DROP CONSTRAINT monster_drop_slot_drop_rate_check,
    ADD CONSTRAINT monster_drop_slot_drop_rate_check CHECK (drop_rate BETWEEN 0 AND 10000);
COMMENT ON CONSTRAINT monster_drop_slot_drop_rate_check ON content.monster_drop_slot IS 'generator 0x1457921B0: a roll 1..10000 fires the slot when it is at most the chance, so 10000 always fires; 0 never does (K238)';

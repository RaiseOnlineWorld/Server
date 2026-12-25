-- Phase 5 Task 15b (K239 (1), (4), 2026-12-22): the day an operator's gathering chance was measured.
-- Design: docs/data/tables/gathering_item_group.md. The same column as in content 0160 (monster drops).
-- NULL for every row at first; a later measurement writes its own day.

ALTER TABLE content.gathering_item_group ADD COLUMN verified_on date;
COMMENT ON COLUMN content.gathering_item_group.verified_on IS 'server: new; the day of the recording the chance was measured in; NULL = not measured by a recording (K239)';

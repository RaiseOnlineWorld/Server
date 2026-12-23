-- Phase 4 (K266 (1), 2026-12-23): the evidence of a measured drop chance, and the day a group weight was measured.
-- Design: docs/data/tables/monster_drop_slot.md, monster_drop_group_item.md.
--
-- A chance measured from recordings (tools/drop-list-chances) carries its sample beside verified_on: the kills of
-- the monster, the looted boxes it was measured on (pooled over the monsters that share one chance, K238) and the
-- finds among them. NULL = not measured from looted boxes (a placeholder, a decision, an official table). Only the
-- generated migrations write them; the loader does not read them.
--
-- A group member's weight measured from the recordings gets the day of that recording, as a slot's chance does
-- (K239 (1)). NULL = not measured by a recording (the copy's placeholder, or an operator's value).

ALTER TABLE content.monster_drop_slot
    ADD COLUMN measured_kills integer,
    ADD COLUMN measured_boxes integer,
    ADD COLUMN measured_finds integer;
COMMENT ON COLUMN content.monster_drop_slot.measured_kills IS 'server: new; kills of this monster in the recordings the chance was measured from; NULL = not measured from looted boxes (K266)';
COMMENT ON COLUMN content.monster_drop_slot.measured_boxes IS 'server: new; looted boxes the chance was measured on, pooled over the monsters that share it; NULL = not measured from looted boxes (K266)';
COMMENT ON COLUMN content.monster_drop_slot.measured_finds IS 'server: new; boxes among measured_boxes that held what the slot gives; NULL = not measured from looted boxes (K266)';

ALTER TABLE content.monster_drop_group_item ADD COLUMN verified_on date;
COMMENT ON COLUMN content.monster_drop_group_item.verified_on IS 'server: new; the day of the recording the weight was measured in; NULL = not measured by a recording (K239, K266)';

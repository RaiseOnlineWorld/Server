-- Phase 3 Task 13b (K141, K143, K144; user, 2026-12-12, via AskUserQuestion): the monster drop
-- tables follow the client's own drop generator (`GiveNpcHaveItem` thunk 0x14553E2C0, body
-- 0x1457921B0; rune slots 0x14579D730; docs/phase-3/formulas-progression-loot.md = fpl 5.3, 5.4).
-- Its native row has 12 slots, reads a slot value up to 1,000,000 as a group and anything above as an
-- item, rolls 1..10000 against a u16 chance, and tests per group member the conditions added below.
-- Design: docs/data/tables/monster_drop_{table,slot,group,group_item}.md, sections 2 and 3. Operator
-- tables (K61): the import never writes them; `ro-import copy-drops` names its columns, so the
-- defaults fill the new ones. The copied rows of build 2026-12-04 pass every check (at most 10 slots
-- per table, groups 1..98,001, direct items from 110,020,048, amounts 1..50, weights 1).
-- N-19 exception (K144): the rune layout code is checked against the client's closed list.
-- N-15 exception (K144): `drop_rate` keeps its name; its unit (basis points) is in its comment.

-- monster_drop_table: the client finds a monster's drop table by the monster number (m_sSid);
-- NpcTable.m_iItem, the recorded origin, is the box mode (fpl 5.1). The loader refuses at boot a row
-- whose drop_table_id differs from npc_id (K143), so no check here.
COMMENT ON TABLE content.monster_drop_table IS 'Rise: drop table of a monster; the client finds KMONSTERITEMTABLE by NpcTable.m_sSid (fpl 5.3); operator table (K61), never written by the import';
COMMENT ON COLUMN content.monster_drop_table.drop_table_id IS 'Rise: KMONSTERITEMTABLE.sIndex; equals npc_id (K143)';

-- monster_drop_group: a group above 1,000,000 could never be named by a slot.
ALTER TABLE content.monster_drop_group
    DROP CONSTRAINT monster_drop_group_drop_group_id_check,
    ADD CONSTRAINT monster_drop_group_drop_group_id_check CHECK (drop_group_id BETWEEN 1 AND 1000000);
COMMENT ON CONSTRAINT monster_drop_group_drop_group_id_check ON content.monster_drop_group IS 'generator 0x1457921B0: a slot value up to 1,000,000 names a group (fpl 5.3)';

-- monster_drop_slot: the native row KMONSTERITEMTABLE (iItem[12], sPercent[12] u16, RuinType[12]).
ALTER TABLE content.monster_drop_slot
    DROP CONSTRAINT monster_drop_slot_slot_number_check,
    ADD CONSTRAINT monster_drop_slot_slot_number_check CHECK (slot_number BETWEEN 1 AND 12),
    ADD CONSTRAINT monster_drop_slot_item_id_check CHECK (item_id > 1000000),
    ADD CONSTRAINT monster_drop_slot_drop_group_id_check CHECK (drop_group_id BETWEEN 1 AND 1000000),
    DROP CONSTRAINT monster_drop_slot_drop_rate_check,
    ADD CONSTRAINT monster_drop_slot_drop_rate_check CHECK (drop_rate BETWEEN 1 AND 10000),
    ADD CONSTRAINT monster_drop_slot_rune_type_check CHECK (rune_type IN (0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53));
COMMENT ON CONSTRAINT monster_drop_slot_slot_number_check ON content.monster_drop_slot IS 'generator 0x1457921B0: the native row holds 12 slots (fpl 5.3); with the primary key at most 12 slots per table';
COMMENT ON CONSTRAINT monster_drop_slot_item_id_check ON content.monster_drop_slot IS 'generator 0x1457921B0: a slot value above 1,000,000 is a direct item (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_slot_drop_group_id_check ON content.monster_drop_slot IS 'generator 0x1457921B0: a slot value up to 1,000,000 names a group (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_slot_drop_rate_check ON content.monster_drop_slot IS 'generator 0x1457921B0: a roll 1..10000 fires the slot when it is at most the chance, so 10000 always fires; 0 is the client''s off, which NULL expresses (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_slot_rune_type_check ON content.monster_drop_slot IS 'rune slots 0x14579D730: the layout codes of the client (fpl 5.4); another code gives no rune slot (N-19 exception, K144)';
COMMENT ON COLUMN content.monster_drop_slot.drop_rate IS 'Rise: sPercent; unit: basis points';
COMMENT ON COLUMN content.monster_drop_slot.rune_type IS 'Rise: RuinType; rune layout code (fpl 5.4)';

-- monster_drop_group_item: the native 80-byte group member the generator's lottery reads. The new
-- columns are server-owned (no client data holds a value); their default is the client's "no
-- condition" (each condition is tested only when non-zero) and their values are guessed until the
-- operator sets them (Task 36). Nation and item flag have no check (N-19): the loader refuses a value
-- outside the catalog enum, and a zone that content.zone_definition does not hold.
ALTER TABLE content.monster_drop_group_item
    ADD COLUMN zone_id integer NOT NULL DEFAULT 0,
    ADD COLUMN nation integer NOT NULL DEFAULT 0,
    ADD COLUMN level_minimum smallint NOT NULL DEFAULT 0,
    ADD COLUMN level_maximum smallint NOT NULL DEFAULT 0,
    ADD COLUMN minimum_party_size smallint NOT NULL DEFAULT 0,
    ADD COLUMN minimum_gear_score integer NOT NULL DEFAULT 0,
    ADD COLUMN minimum_action_points integer NOT NULL DEFAULT 0,
    ADD COLUMN item_flag smallint NOT NULL DEFAULT 0,
    ADD COLUMN rune_type integer NOT NULL DEFAULT 0,
    ADD COLUMN is_active boolean NOT NULL DEFAULT true,
    DROP CONSTRAINT monster_drop_group_item_amount_check,
    ADD CONSTRAINT monster_drop_group_item_amount_check CHECK (amount BETWEEN 1 AND 9999),
    DROP CONSTRAINT monster_drop_group_item_weight_check,
    ADD CONSTRAINT monster_drop_group_item_weight_check CHECK (weight BETWEEN 1 AND 10000),
    ADD CONSTRAINT monster_drop_group_item_zone_id_check CHECK (zone_id >= 0),
    ADD CONSTRAINT monster_drop_group_item_level_minimum_check CHECK (level_minimum BETWEEN 0 AND 255),
    ADD CONSTRAINT monster_drop_group_item_level_maximum_check CHECK (level_maximum BETWEEN 0 AND 255 AND (level_maximum = 0 OR level_maximum >= level_minimum)),
    ADD CONSTRAINT monster_drop_group_item_minimum_party_size_check CHECK (minimum_party_size BETWEEN 0 AND 255),
    ADD CONSTRAINT monster_drop_group_item_minimum_gear_score_check CHECK (minimum_gear_score >= 0),
    ADD CONSTRAINT monster_drop_group_item_minimum_action_points_check CHECK (minimum_action_points >= 0),
    ADD CONSTRAINT monster_drop_group_item_rune_type_check CHECK (rune_type IN (0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53));
COMMENT ON COLUMN content.monster_drop_group_item.zone_id IS 'Rise: unnamed group member field +0x18 (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.nation IS 'Rise: unnamed group member field +0x1C (generator 0x1457921B0, fpl 5.3); 0 = no condition; enum: Nation';
COMMENT ON COLUMN content.monster_drop_group_item.level_minimum IS 'Rise: unnamed group member field +0x1D (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.level_maximum IS 'Rise: unnamed group member field +0x1E (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.minimum_party_size IS 'Rise: unnamed group member fields +0x1F, +0x20 (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.minimum_gear_score IS 'Rise: unnamed group member field +0x48 (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.minimum_action_points IS 'Rise: unnamed group member field +0x4C (generator 0x1457921B0, fpl 5.3); 0 = no condition';
COMMENT ON COLUMN content.monster_drop_group_item.item_flag IS 'Rise: unnamed group member field +0x34 (generator 0x1457921B0, fpl 5.3); 0 = no flag; enum: ItemFlag';
COMMENT ON COLUMN content.monster_drop_group_item.rune_type IS 'Rise: unnamed group member field +0x30 (generator 0x1457921B0, fpl 5.3); rune layout code (fpl 5.4); 0 = no rune slot';
COMMENT ON COLUMN content.monster_drop_group_item.is_active IS 'Rise: unnamed group member field +0x44 (generator 0x1457921B0, fpl 5.3); false = never drops';
COMMENT ON CONSTRAINT monster_drop_group_item_amount_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: a member outside 1..9999 pieces is skipped (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_weight_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: a weight is a number of cells of the 10,000-cell lottery; 0 is skipped (switch a member off with is_active), above 10000 is clamped to the free cells (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_zone_id_check ON content.monster_drop_group_item IS '0 = any zone; another value must be a content.zone_definition row (checked by the loader)';
COMMENT ON CONSTRAINT monster_drop_group_item_level_minimum_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: the member field is a byte (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_level_maximum_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: the member field is a byte, 0 = no upper bound; an inverted range never matches (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_minimum_party_size_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: the member field is a byte (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_minimum_gear_score_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: compared unsigned with m_TotalGearScore (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_minimum_action_points_check ON content.monster_drop_group_item IS 'generator 0x1457921B0: compared unsigned with m_iActionPoints (fpl 5.3)';
COMMENT ON CONSTRAINT monster_drop_group_item_rune_type_check ON content.monster_drop_group_item IS 'rune slots 0x14579D730: the layout codes of the client (fpl 5.4); another code gives no rune slot (N-19 exception, K144)';

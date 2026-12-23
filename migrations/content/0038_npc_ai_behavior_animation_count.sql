-- Phase 3 final review, G-P3-70 follow-up (2026-12-15): the length of each behaviour configuration's
-- montage list.
--
-- The s2c 0x26 index of a monster's basic swing selects into the AttackMelee configuration's
-- `Animations` list (MonsterInfoDb, `ai.AttackSetting.Melee.AttackMeleeBehaviorConfig.Animations`):
-- the server draws it uniformly below the list's length and sends nothing for a type whose list is
-- empty (docs/phase-3/npc-attack-montage-count.md, task-g-p3-70-montage.md). The extractor
-- `monster_info` (part npc_ai_behavior) now outputs every configuration's list length as
-- `Animations.Num`; the montage assets themselves stay client presentation and are not imported
-- (docs/data/tables/npc_ai_behavior.md).
--
-- Imported column, NOT NULL like every column of the table.
--
-- RE-IMPORT REQUIRED AFTER THIS MIGRATION. A database imported before it holds rows without the value:
-- they take the placeholder -1, which no list length can be, and the content loader refuses to boot
-- on it ("imported before content migration 0038 ...; import the content again") until the next
-- import writes the real lengths. A 0 here would read as an empty montage list and silently send no
-- s2c 0x26 for every monster. The default is dropped again, so the import must always name the column.
ALTER TABLE content.npc_ai_behavior ADD COLUMN animation_count smallint NOT NULL DEFAULT -1;
ALTER TABLE content.npc_ai_behavior ALTER COLUMN animation_count DROP DEFAULT;
COMMENT ON COLUMN content.npc_ai_behavior.animation_count IS 'Rise: Animations.Num';

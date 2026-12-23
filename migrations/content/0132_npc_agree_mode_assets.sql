-- Phase 4 Task 38c: the montage of a turn and the marks of its area. The official server names the montage to
-- the client with every scripted skill (MultiCastAgreeAlanSkill, MultiCastAgreModePlayAnim; official recording
-- of 2026-12-22, docs/phase-4/monster-skills.md section 2).
-- Imported columns: the content must be imported once more. Until then they are NULL and the skills play no
-- montage. The import mark is taken so that the boot names the table (docs/data/mapping/_format.md section 1).

ALTER TABLE content.npc_agree_mode
    ADD COLUMN trigger_animation_path text,
    ADD COLUMN trigger_effect_path text,
    ADD COLUMN trigger_niagara_path text;
COMMENT ON COLUMN content.npc_agree_mode.trigger_animation_path IS 'Rise: TringerAnim';
COMMENT ON COLUMN content.npc_agree_mode.trigger_effect_path IS 'Rise: TringerNotityfFx';
COMMENT ON COLUMN content.npc_agree_mode.trigger_niagara_path IS 'Rise: TringerNotityfNiagra';

DELETE FROM content.import_meta WHERE table_name = 'content.npc_agree_mode';

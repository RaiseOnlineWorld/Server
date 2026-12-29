-- K390 (3), export v10: the five crystals of Titan's Arena (L_ClanBoss_5v5, ATeam_Kristal_C_1/2/3/5/7, named by the
-- bases' PlayerTown_C.FiveClanCrystal) carry SSid = SpawnSSid = 4317, an NPC of no client template. Like the other
-- event crystals of the server (4311 to 4323, content baseline), it is a server template, so the level spawner can
-- seed the crystals' points.

INSERT INTO content.npc_server_template (npc_id, actor_class_path, name, row_status, row_basis) VALUES
    (4317, '/Game/MMO/AI/ATeam_Kristal.ATeam_Kristal_C', NULL, 'observed',
     'level export v10 of build 2026-12-23: SSid and SpawnSSid 4317 on the five ATeam_Kristal_C of L_ClanBoss_5v5 (docs/tools/ro-uexport.md, Export v10)')
ON CONFLICT (npc_id) DO NOTHING;

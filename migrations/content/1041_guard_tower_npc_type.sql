-- Phase 11 BATCH21-M follow-up (RE 924a958e6 and cbcca1b50, 2026-12-31): the client's `isGuardTower()` is true when
-- the NPC's `+0xF14` is 62 or 63, and only `InitNpcClinet` writes `+0xF14`: its third parameter `NpcType`
-- (`npc_stat.npc_type`, `m_tNpcType`). The guard tower 100000 takes 62 (guessed: 62 and 63 are two tower kinds, which
-- kind the official towers are is not known); the server sends it in the `InitNpcClinet` a tower's body gets after its
-- open (`ro_game::zone::udp_join::tower`). Every other NPC's `npc_type` stays as it was. A value the operator set is
-- kept. Data only.

UPDATE content.npc_stat SET npc_type = 62 WHERE npc_id = 100000 AND npc_type IS NULL;

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT 100000, 'npc_type', 'guessed', 'guessed: 62, one of the two values the client''s isGuardTower() accepts (62 or 63, MMO_Native_Player +0xF14, written by InitNpcClinet.NpcType: RE 924a958e6, cbcca1b50); which tower kind each value is, is not known (content 1041)', '2026-12-31 00:00:00+00'
WHERE EXISTS (SELECT 1 FROM content.npc_stat WHERE npc_id = 100000 AND npc_type = 62)
ON CONFLICT (npc_id, column_name) DO NOTHING;

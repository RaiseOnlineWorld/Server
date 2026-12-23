-- Phase 4 Task 24 (2026-12-19; approved 2026-12-20, K187): the init seeds of the placed town NPCs of
-- every level.
-- Table and evidence: docs/data/tables/npc_init_seed.md section 7.
--
-- Until now only the 31 Dorion NPCs had an init seed (content 0014). An NPC without one gets no s2c
-- 0x03/0x05 entry, and the client never shows an NPC it got no entry for: 33 of the 38 placed NPCs
-- of L_LunaskarKingdom, 36 of the 40 of L_ProteanKingdom and 7 of the 8 of L_IsleOfConquest_Revize
-- were invisible.
--
-- 72 rows, so that no placed NPC of any level stays without a seed (K187): 27 of Lunaskar, 5 of
-- Death Valley and 5 of Haddar Lighlands hold the values of the official InitNpcClinet replies (a
-- parameter whose send bit is 0 is stored as its zero value, as in 0014); the 29 of Protean and 6 of
-- other levels were never captured and are guessed from the NPC's template and its captured
-- counterparts. maximum_health and maximum_mana are observed where an NPC_C open and a TCP entry of
-- the NPC were captured, else guessed. The second part replaces the guessed maximum_health (10000,
-- K106) of five NPCs of 0014 whose open has been captured since; the other 22 keep it (K187).

INSERT INTO content.npc_stat (npc_id, name, npc_type, selling_group, level, title, box_drop_type, maximum_health, maximum_mana) VALUES
    -- L_LunaskarKingdom
    (8045, '[Weapon Merchant] Bargo', 22, 201, 70, 0, 0, 100000, 2000),
    (8046, '[Armor Merchant] Margus', 22, 202, 70, 0, 0, 100000, 2000),
    (8048, '[Supply Merchant] Mortagar', 22, 255, 70, 0, 0, 50000000, 2000),
    (8049, '[Potion Merchant] Shera', 21, 253, 70, 0, 0, 50000000, 2000),
    (81001, '[Quest] Dura', 0, 0, 70, 0, 0, 100000, 2000),
    (81002, '[Quest] Garag', 0, 0, 70, 0, 0, 100000, 2000),
    (81003, '[Quest] Razguhl', 0, 0, 70, 0, 0, 100000, 2000),
    (81004, '[Quest] Zurock', 0, 0, 70, 0, 0, 100000, 2000),
    (81005, '[Quest] Nix', 0, 0, 70, 0, 0, 100000, 2000),
    (81006, '[Quest] Neoka', 0, 0, 70, 0, 0, 100000, 2000),
    (81007, '[Quest] Theron', 0, 0, 70, 0, 0, 100000, 2000),
    (81008, 'Zaos', 0, 0, 70, 0, 0, 100000, 2000),
    (81009, '[Quest] Ryug', 0, 0, 70, 0, 0, 100000, 2000),
    (81010, '[Quest] Khal', 0, 0, 70, 0, 0, 100000, 2000),
    (81011, '[Quest] Vartan', 0, 0, 70, 0, 0, 100000, 2000),
    (81012, '[Quest] Makhul', 0, 0, 70, 0, 0, 100000, 2000),
    (81013, '[Quest] Nakhaz', 0, 0, 70, 0, 0, 100000, 2000),
    (81014, '[Quest] Chaka', 0, 0, 70, 0, 0, 100000, 2000),
    (81015, '[Quest] Atah', 0, 0, 70, 0, 0, 100000, 2000),
    (81016, '[Quest] Ulreg', 0, 0, 70, 0, 0, 100000, 2000),
    (81017, '[Quest] Grasha', 0, 0, 70, 0, 0, 100000, 2000),
    (81018, '[Quest] Nambra', 0, 0, 70, 0, 0, 100000, 2000),
    (81019, '[Quest] Uzara', 0, 0, 70, 0, 0, 100000, 2000),
    (81020, '[Quest] Ramas', 0, 0, 70, 0, 0, 100000, 2000),
    (81021, '[Quest] Argas', 0, 0, 70, 0, 0, 100000, 2000),
    (81023, '[Quest] Gurak', 0, 0, 70, 0, 0, 100000, 2000),
    (81024, '[Quest] Nugbu', 0, 0, 70, 0, 0, 100000, 2000),
    -- L_IsleOfConquest_Revize (8047, 8048 and 8049 are placed there too)
    (9029, '[Storage Keeper] Gordo', 31, 201, 70, 0, 0, 100000, 2000),
    (9030, '[Supply Merchant] Tarron', 22, 255, 70, 0, 0, 50000000, 2000),
    (9031, '[Potion Merchant] Sybel', 21, 253, 70, 0, 0, 50000000, 2000),
    (60501, '[Quest] Dua', 0, 0, 70, 0, 0, 100000, 2000),
    (60502, '[Quest] Gurang', 0, 0, 70, 0, 0, 100000, 2000),
    -- L_ProteanKingdom (8029 is seeded by 0014)
    (8027, '[Weapon Merchant] Jonas', 22, 201, 70, 0, 0, 100000, 2000),
    (8028, '[Armor Merchant] Thalia', 22, 202, 70, 0, 0, 100000, 2000),
    (8030, '[Supply Merchant] Tarron', 22, 255, 70, 0, 0, 50000000, 2000),
    (8031, '[Potion Merchant] Sybel', 21, 253, 70, 0, 0, 50000000, 2000),
    (80001, '[Quest] Alexia', 0, 0, 70, 0, 0, 100000, 2000),
    (80002, '[Quest] Elia', 0, 0, 70, 0, 0, 100000, 2000),
    (80003, '[Quest] Sasha', 0, 0, 70, 0, 0, 100000, 2000),
    (80004, '[Quest] Rosa', 0, 0, 70, 0, 0, 100000, 2000),
    (80005, '[Quest] Feanor', 0, 0, 70, 0, 0, 100000, 2000),
    (80006, '[Quest] Ozra', 0, 0, 70, 0, 0, 100000, 2000),
    (80007, '[Quest] Merith', 0, 0, 70, 0, 0, 100000, 2000),
    (80008, '[Quest] Dementia', 0, 0, 70, 0, 0, 100000, 2000),
    (80009, '[Quest] Captain Leonar', 0, 0, 70, 0, 0, 100000, 2000),
    (80010, '[Quest] Sjurd', 0, 0, 70, 0, 0, 100000, 2000),
    (80011, '[Quest] Gillen', 0, 0, 70, 0, 0, 100000, 2000),
    (80012, '[Quest] Adamar', 0, 0, 70, 0, 0, 100000, 2000),
    (80013, '[Quest] Darmus', 0, 0, 70, 0, 0, 100000, 2000),
    (80014, '[Quest] Aleister', 0, 0, 70, 0, 0, 100000, 2000),
    (80015, '[Quest] Lexia', 0, 0, 70, 0, 0, 100000, 2000),
    (80017, '[Quest] Alec', 0, 0, 70, 0, 0, 100000, 2000),
    (80018, '[Quest] Iceheart Harok', 0, 0, 70, 0, 0, 100000, 2000),
    (80019, '[Quest] Shael', 0, 0, 70, 0, 0, 100000, 2000),
    (80020, '[Quest] Arcaena', 0, 0, 70, 0, 0, 100000, 2000),
    (80021, '[Quest] Cameron', 0, 0, 70, 0, 0, 100000, 2000),
    (80022, '[Quest] Morison', 0, 0, 70, 0, 0, 100000, 2000),
    (80023, '[Quest] Ned', 0, 0, 70, 0, 0, 100000, 2000),
    (80025, '[Quest] Lorelei', 0, 0, 70, 0, 0, 100000, 2000),
    (80026, '[Quest] Jassin', 0, 0, 70, 0, 0, 100000, 2000),
    (80027, '[Quest] Duarte', 0, 0, 70, 0, 0, 100000, 2000),
    -- L_HaddarLighlands (8047, 8048 and 8049 are placed there too)
    (8321, '[Quest] Bogar', 0, 0, 70, 0, 0, 100000, 2000),
    (8322, '[Quest] Vanessa', 0, 0, 70, 0, 0, 100000, 2000),
    (8323, '[Quest] Magnid', 0, 0, 70, 0, 0, 100000, 2000),
    (8324, '[Quest] Milla', 0, 0, 70, 0, 0, 100000, 2000),
    (80108, '[Quest] Baelkar', 0, 0, 70, 0, 0, 100000, 2000),
    -- L_CastleDefenceWar (7175), L_SevenFold (62021), L_HagardCastle and L_HagardCastleNew (80107), L_NarunTower (80110, 80111, 80112)
    (7175, '[Quest] Sasha', 0, 0, 70, 0, 0, 100000, 2000),
    (62021, 'Ayaz Ata', 0, 0, 70, 0, 0, 100000, 2000),
    (80107, '[Quest] Lilith', 0, 0, 70, 0, 0, 100000, 2000),
    (80110, '[Quest] Nia', 0, 0, 70, 0, 0, 100000, 2000),
    (80111, '[Quest] Ari', 0, 0, 70, 0, 0, 100000, 2000),
    (80112, '[Quest] Kai', 0, 0, 70, 0, 0, 100000, 2000);

-- The evidence of every value (R-PROTO-10). One row per NPC: the basis of its six InitNpcClinet
-- values, of its maximum_health and of its maximum_mana.
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT e.npc_id, c.column_name, c.value_status, c.value_basis, TIMESTAMPTZ '2026-12-19 00:00:00+00'
FROM (VALUES
    (8045, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of LuferWeapon frame 5065', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of LuferWeapon frame 4958', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 24961'),
    (8046, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of LuferArmor frame 5065', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of LuferArmor frame 4958', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 24961'),
    (8048, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of AsgaSundriest frame 5064', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of DodoSundriest frame 6598', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 15587'),
    (8049, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of AsgaPotion frame 5064', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of LuferPotion frame 4953', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 15546'),
    (81001, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Dura frame 5064', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81002, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Garag frame 5064', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81003, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Razguhl frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81004, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Zurock frame 5066', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Zurock frame 4957', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 24961'),
    (81005, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Nix frame 5066', 'observed', 'capture proxy-20261210-220526, NPC_C open of Nix frame 1957', 'observed', 'capture proxy-20261210-220526, TCP 0x03/0x05 entry frame 2240'),
    (81006, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Neoka frame 5066', 'observed', 'capture proxy-20261210-220526, NPC_C open of Neoka frame 1963', 'observed', 'capture proxy-20261210-220526, TCP 0x03/0x05 entry frame 2240'),
    (81007, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Theron frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81008, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Zaos frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81009, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Ryug frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81010, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Khal frame 5065', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81011, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Vartan frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81012, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Makhul frame 5065', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81013, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Nakhaz frame 5065', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81014, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Chaka frame 5064', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81015, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Atah frame 5064', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Atah frame 20213', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 34142'),
    (81016, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Ulreg frame 5066', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Ulreg frame 21038', 'observed', 'capture phase3-official-20261212-173003, TCP 0x03/0x05 entry frame 21046'),
    (81017, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Grasha frame 5064', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Grasha frame 48135', 'observed', 'capture phase3-official-20261212-173003, TCP 0x03/0x05 entry frame 48149'),
    (81018, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Nambra frame 5065', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81019, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Uzara frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81020, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Ramas frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81021, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Argas frame 5064', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81023, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Gurak frame 5065', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (81024, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Nugbu frame 5066', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (9029, 'observed', 'capture full-proxy-20261206-190608, InitNpcClinet of ProteanBanka2 frame 15186', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (9030, 'observed', 'capture full-proxy-20261206-190608, InitNpcClinet of ProteanSundriest2 frame 15186', 'guessed', 'no open captured: the value of the kingdom potion and supply merchants 8049 and 8048', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (9031, 'observed', 'capture full-proxy-20261206-190608, InitNpcClinet of ProteanPotion2 frame 15186', 'guessed', 'no open captured: the value of the kingdom potion and supply merchants 8049 and 8048', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (60501, 'observed', 'capture full-proxy-20261206-190608, InitNpcClinet of QuestDua2 frame 15186', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (60502, 'observed', 'capture full-proxy-20261206-190608, InitNpcClinet of QuestGurang2 frame 15186', 'observed', 'capture full-proxy-20261206-190608, NPC_C open of QuestGurang2 frame 15129', 'observed', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 15587'),
    (8321, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Bogar frame 29726', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Bogar frame 86289', 'observed', 'capture phase3-official-20261212-173003, TCP 0x03/0x05 entry frame 86302'),
    (8322, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Vanessa frame 29726', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (8323, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Magnid frame 29726', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (8324, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Vanessa2 frame 29726', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80108, 'observed', 'capture phase3-official-20261212-173003, InitNpcClinet of Lilith frame 29726', 'observed', 'capture phase3-official-20261212-173003, NPC_C open of Lilith frame 29634', 'observed', 'capture phase3-official-20261212-173003, TCP 0x03/0x05 entry frame 29852'),
    (8027, 'guessed', 'no capture of Protean: the name of npc_template; the values of its Lunaskar counterpart 8045 (and of Dorion 7109, 7208)', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (8028, 'guessed', 'no capture of Protean: the name of npc_template; the values of its Lunaskar counterpart 8046 (and of Dorion 7110, 7209)', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (8030, 'guessed', 'no capture of Protean: the values of its captured Death Valley twin 9030 and of its Lunaskar counterpart 8048', 'guessed', 'no open captured: the value of the kingdom potion and supply merchants 8049 and 8048', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (8031, 'guessed', 'no capture of Protean: the values of its captured Death Valley twin 9031 and of its Lunaskar counterpart 8049', 'guessed', 'no open captured: the value of the kingdom potion and supply merchants 8049 and 8048', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80001, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80002, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80003, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80004, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80005, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80006, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80007, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80008, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80009, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80010, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80011, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80012, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80013, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80014, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80015, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80017, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80018, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80019, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80020, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80021, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80022, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80023, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80025, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80026, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80027, 'guessed', 'no capture of Protean: the name of npc_template; type, shop list, level and title as every captured [Quest] NPC', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (7175, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (62021, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80107, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80110, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80111, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC'),
    (80112, 'guessed', 'not captured: the name of npc_template; type, shop list, level and title as every captured NPC without a trade', 'guessed', 'no open captured: the value of every captured town NPC but the kingdom potion and supply merchants', 'guessed', 'no TCP entry captured: the value of every captured town NPC')
) AS e (npc_id, init_status, init_basis, health_status, health_basis, mana_status, mana_basis)
CROSS JOIN LATERAL (VALUES
    ('name', e.init_status, e.init_basis),
    ('npc_type', e.init_status, e.init_basis),
    ('selling_group', e.init_status, e.init_basis),
    ('level', e.init_status, e.init_basis),
    ('title', e.init_status, e.init_basis),
    ('box_drop_type', e.init_status, e.init_basis),
    ('maximum_health', e.health_status, e.health_basis),
    ('maximum_mana', e.mana_status, e.mana_basis)
) AS c (column_name, value_status, value_basis);

-- The five NPCs of 0014 whose open and TCP entry have been captured since: 100000 replaces the
-- guessed 10000, 2000 the unknown maximum MP.
UPDATE content.npc_stat SET maximum_health = 100000, maximum_mana = 2000 WHERE npc_id IN (7108, 7109, 7110, 8003, 8047);

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT v.npc_id, v.column_name, 'observed', v.value_basis, TIMESTAMPTZ '2026-12-19 00:00:00+00'
FROM (VALUES
    (7108, 'maximum_health', 'capture proxy-20261210-220526, NPC_C open of AkashathePeacemaker frame 358506'),
    (7108, 'maximum_mana', 'capture proxy-20261210-220526, TCP 0x03/0x05 entry frame 358526'),
    (7109, 'maximum_health', 'capture phase3-anvil-20261212-203244, NPC_C open of MarcusArmorMerchant2 frame 10640'),
    (7109, 'maximum_mana', 'capture phase3-anvil-20261212-203244, TCP 0x03/0x05 entry frame 10655'),
    (7110, 'maximum_health', 'capture phase3-anvil-20261212-203244, NPC_C open of AdrianWeaponMerchant2 frame 10612'),
    (7110, 'maximum_mana', 'capture phase3-anvil-20261212-203244, TCP 0x03/0x05 entry frame 10626'),
    (8003, 'maximum_health', 'capture phase3-anvil-20261212-203244, NPC_C open of AltheaPotionMerchant2 frame 11592'),
    (8003, 'maximum_mana', 'capture phase3-anvil-20261212-203244, TCP 0x03/0x05 entry frame 11608'),
    (8047, 'maximum_health', 'capture phase3-official-20261212-173003, NPC_C open of DodoPotion2 frame 6601'),
    (8047, 'maximum_mana', 'capture full-proxy-20261206-190608, TCP 0x03/0x05 entry frame 15590')
) AS v (npc_id, column_name, value_basis)
ON CONFLICT (npc_id, column_name) DO UPDATE
SET value_status = EXCLUDED.value_status, value_basis = EXCLUDED.value_basis, recorded_at = EXCLUDED.recorded_at;

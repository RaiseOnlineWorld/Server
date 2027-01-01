-- P11-054, P11-039 / P11-063 (G-P8-19): the levels and the s2c 0x35 zone values the official recordings of 2026-12-25 and
-- 2026-12-26 (client 17.0.1, build 2026-12-23) show. Source: docs/phase-11/re-p11-b-official-zone-levels.md.
-- Levels: the LevelName of the s2c NMT_Welcome at the start of each zone UDP session (tools/drop-tables `zone_udp`).
-- Values: the s2c 0x35/0x01 zone_info of the zone TCP stream, read field by field with the catalog layout.
-- Data only: no new table and no new column.

-- 1. Land of Despair (15000) runs on L_SoloDungeon on the official server: K316's guess (content 0550) holds.
UPDATE content.zone_map
SET row_status = 'observed',
    row_basis = 'observed 2026-12-26: NMT_Welcome LevelName /Game/Maps/L_SoloDungeon on the zone 15000 server (UDP '
        '15000) of the official recording of 2026-12-26 (client 17.0.1); K316 had guessed it (content 0550, P9-340)'
WHERE zone_id = 15000 AND level_path = '/Game/Maps/L_SoloDungeon';

-- 2. The Snowball War room (18501) runs on L_SnowBall.
UPDATE content.zone_map
SET row_status = 'observed',
    row_basis = row_basis || '; observed 2026-12-25: NMT_Welcome LevelName /Game/Maps/Deathmatch/MAP/L_SnowBall on the '
        'zone 18501 server (UDP 18501) of the official recording of 2026-12-25 (client 17.0.1)'
WHERE zone_id = 18501 AND level_path = '/Game/Maps/Deathmatch/MAP/L_SnowBall';

-- 3. The renewed Lunaskar and Haddar levels (content 0171, client data: verified) and Death Valley's level are on the
--    wire too; the status stays, the basis names the recording.
UPDATE content.zone_map
SET row_basis = row_basis || '; the official recordings of 2026-12-25 and 2026-12-26 (client 17.0.1) load it: '
        'NMT_Welcome LevelName on the zone''s server'
WHERE (zone_id, level_path) IN (
    (2000, '/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew'),
    (3000, '/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew'),
    (6000, '/Game/Maps/DeathValley/L_IsleOfConquest_Revize'));

-- 4. Land of Despair's rules from its official 0x35 (2026-12-26). The baseline row took the class default of
--    ChatArea_Base_C (no level found); the wire differs in six fields. Not on the wire and so unchanged: the room
--    and network columns.
UPDATE content.zone_definition
SET maximum_level = 85,
    is_trade_same_nation = false,
    trade_player_merchant = 0,
    is_talk_same_nation = true,
    is_war_zone = true,
    is_player_kill_zone = true,
    row_status = 'observed',
    row_basis = 'observed 2026-12-26: TCP 0x35 ZONE_INFO of the zone 15000 server (TCP 35000, "LandOfDespair-15000") '
        'of the official recording of 2026-12-26 (client 17.0.1): levels 1 to 85, chat ids 0, loyalty 0, trade with '
        'the own nation off, no player merchant, talk with the own nation on, war zone, PK zone; number: DungeonsInfoDT. '
        'Room and network values (inferred, not on the wire): DungeonsInfoDT row (solo players 1)'
WHERE zone_id = 15000;

-- 5. Protean Kingdom's rules from the 0x35 of its channel 3 (zone 1002, 2026-12-25). The row came from the old level
--    L_ProteanKingdom's Zone Info; the wire differs in three fields: levels up to 85, no attack on the other nation,
--    no PK zone. A channel's 0x35 is its zone's but for the number and the name (Dorion 7001, official session 2).
UPDATE content.zone_definition
SET maximum_level = 85,
    is_attack_other_nation = false,
    is_player_kill_zone = false,
    row_status = 'observed',
    row_basis = 'observed 2026-12-25: TCP 0x35 ZONE_INFO of channel 3 (zone 1002, TCP 21002, "Protean Kingdom 3") of '
        'the official recording of 2026-12-25 (client 17.0.1): levels 1 to 85, loyalty 50 / -50, monthly loyalty, '
        'trade with the own nation and player merchants, no attack on the other nation, blink, no PK zone; gate '
        'table; level. Network values (inferred, not on the wire): level L_ProteanKingdom ChatArea ZoneNetwork'
WHERE zone_id = 1000;

-- K316 (content 0550): Land of Despair (15000) runs on L_SoloDungeon, which zone 16000 loaded until then, and Dragon's
-- Lair (15500) on L_ClanDungeon. A server whose rows served 16000 would boot a zone without a level (the boot refuses
-- it), so those rows follow the level: the zone 16000 becomes 15000 and its UDP port 16000 becomes 15000 (the ZonePort
-- rule; guessed, never recorded). Such a server also gets Dragon's Lair on endpoint 33 (UDP 15500, TCP 35500), with
-- the addresses and limits of that endpoint. A server without those rows (a new one: the seed writes them) is left
-- as it is. docs/tools/game-servers.md.

UPDATE game.game_server_zone_endpoint AS e
SET udp_port = 15000, updated_at = now()
WHERE e.udp_port = 16000
  AND EXISTS (SELECT 1 FROM game.game_server_endpoint_zone AS z
              WHERE z.game_server_id = e.game_server_id AND z.endpoint_id = e.endpoint_id AND z.zone_id = 16000);
UPDATE game.game_server_endpoint_zone SET zone_id = 15000 WHERE zone_id = 16000;

INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT e.game_server_id, 33, e.listen_ip, e.advertised_ip, 15500, e.max_connections, e.enabled
FROM game.game_server_zone_endpoint AS e
JOIN game.game_server_endpoint_zone AS z
    ON z.game_server_id = e.game_server_id AND z.endpoint_id = e.endpoint_id AND z.zone_id = 15000
WHERE NOT EXISTS (SELECT 1 FROM game.game_server_endpoint_zone AS d
                  WHERE d.game_server_id = e.game_server_id AND d.zone_id = 15500)
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
SELECT e.game_server_id, 33, 15500, 1
FROM game.game_server_zone_endpoint AS e
WHERE e.endpoint_id = 33 AND e.udp_port = 15500
ON CONFLICT DO NOTHING;

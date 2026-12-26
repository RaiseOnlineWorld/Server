-- K349 (content 0553): the Snowball War runs in zone 18501, whose endpoint row is channel 6 as the official recording
-- tells the client (RE 76f35af1e: ZoneID 18501, ZoneKanalID 6). A server that serves zone 18000 (the Death Match)
-- also gets zone 18501 on endpoint 34 (UDP 18501, TCP 38501; the ZonePort rule, guessed), with the addresses and
-- limits of 18000's endpoint. A server without 18000 (a new one: the seed writes the row) is left as it is.
-- docs/tools/game-servers.md.

INSERT INTO game.game_server_zone_endpoint
    (game_server_id, endpoint_id, listen_ip, advertised_ip, udp_port, max_connections, enabled)
SELECT e.game_server_id, 34, e.listen_ip, e.advertised_ip, 18501, e.max_connections, e.enabled
FROM game.game_server_zone_endpoint AS e
JOIN game.game_server_endpoint_zone AS z
    ON z.game_server_id = e.game_server_id AND z.endpoint_id = e.endpoint_id AND z.zone_id = 18000
WHERE NOT EXISTS (SELECT 1 FROM game.game_server_endpoint_zone AS d
                  WHERE d.game_server_id = e.game_server_id AND d.zone_id = 18501)
ON CONFLICT (game_server_id, endpoint_id) DO NOTHING;
INSERT INTO game.game_server_endpoint_zone (game_server_id, endpoint_id, zone_id, channel)
SELECT e.game_server_id, 34, 18501, 6
FROM game.game_server_zone_endpoint AS e
WHERE e.endpoint_id = 34 AND e.udp_port = 18501
ON CONFLICT DO NOTHING;

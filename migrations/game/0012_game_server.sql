-- Decision K116 (2026-12-10): the server list and every network address and port live in these
-- tables, not in config (HDKO's GAMESERVER_LIST as inspiration only, K9). One `game_server` row per
-- server; the config key `server_id` selects the row a process runs. Its listeners and zone
-- endpoints are child rows. The data is read once at boot (crates/ro-server/src/network.rs) and
-- changed through the loopback admin API or SQL; a change applies at the next start.
-- Server-owned tables: never written by the content import (R-DATA-4). The development row set is
-- written by `ro-import import` only when the table is empty (tools/ro-import/src/seed.rs);
-- production has no seed. Rows hold no secret (R-SEC-1).
-- Every foreign key has a covering index (K109): an index or a primary key that leads with the
-- foreign key's columns.

CREATE TABLE game.game_server (
    game_server_id integer NOT NULL,
    name text NOT NULL,
    shard_name text NOT NULL,
    state text NOT NULL DEFAULT 'open',
    sort_order integer NOT NULL DEFAULT 0,
    lan_public_ip inet,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT game_server_pkey PRIMARY KEY (game_server_id),
    -- the id is the int32 `ID` of the /servers entries (1..=2147483647)
    CONSTRAINT game_server_game_server_id_check CHECK (game_server_id > 0),
    CONSTRAINT game_server_name_check CHECK (length(name) BETWEEN 1 AND 64),
    CONSTRAINT game_server_shard_name_check CHECK (length(shard_name) BETWEEN 1 AND 64),
    CONSTRAINT game_server_state_check CHECK (state IN ('open', 'closed')),
    -- one address, not a network
    CONSTRAINT game_server_lan_public_ip_check CHECK (lan_public_ip IS NULL
        OR masklen(lan_public_ip) = CASE family(lan_public_ip) WHEN 4 THEN 32 ELSE 128 END)
);

COMMENT ON TABLE game.game_server IS 'HDKO: GAMESERVER_LIST (inspiration); K116: the server list';
COMMENT ON COLUMN game.game_server.game_server_id IS 'Rise: ServerListEntry.ID; also the serverId of POST /characters';
COMMENT ON COLUMN game.game_server.name IS 'Rise: ServerListEntry.Name';
COMMENT ON COLUMN game.game_server.shard_name IS 'Rise: the clan get-server reply server (ours, guessed)';
COMMENT ON COLUMN game.game_server.state IS 'server: new; open = listed by /servers, closed = not listed';
COMMENT ON COLUMN game.game_server.sort_order IS 'server: new; order of the /servers entries (then the id)';
COMMENT ON COLUMN game.game_server.lan_public_ip IS 'server: new (Task 42, guessed); the pre-login ticket ip claim of a peer inside the LAN (private, loopback, link-local); NULL = the peer address';
COMMENT ON COLUMN game.game_server.created_at IS 'server: new';
COMMENT ON COLUMN game.game_server.updated_at IS 'server: new';

-- One row per listening socket of a service. A service may have several rows (several ports, each
-- a listener serving the whole service); the first enabled row of chat_auction and clan in
-- (sort_order, port) order is the port announced in s2c 0x35.
CREATE TABLE game.game_server_listener (
    listener_id bigint GENERATED ALWAYS AS IDENTITY,
    game_server_id integer NOT NULL,
    service text NOT NULL,
    listen_ip inet NOT NULL,
    port integer NOT NULL,
    advertised_host text,
    tls boolean NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    sort_order integer NOT NULL DEFAULT 0,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    CONSTRAINT game_server_listener_pkey PRIMARY KEY (listener_id),
    CONSTRAINT game_server_listener_game_server_id_fkey FOREIGN KEY (game_server_id)
        REFERENCES game.game_server (game_server_id),
    CONSTRAINT game_server_listener_service_check CHECK (service IN (
        'login_tls', 'login_dev', 'chat_auction', 'clan', 'clan_http', 'subevent', 'game_events')),
    -- one address, not a network
    CONSTRAINT game_server_listener_listen_ip_check
        CHECK (masklen(listen_ip) = CASE family(listen_ip) WHEN 4 THEN 32 ELSE 128 END),
    -- 0 lets the operating system choose (tests); the announced port is then the bound one
    CONSTRAINT game_server_listener_port_check CHECK (port BETWEEN 0 AND 65535),
    CONSTRAINT game_server_listener_advertised_host_check
        CHECK (advertised_host IS NULL OR length(advertised_host) BETWEEN 1 AND 253)
);

-- covers game_server_listener_game_server_id_fkey (K109)
CREATE INDEX game_server_listener_game_server_id_fk_idx ON game.game_server_listener (game_server_id);

-- One listener per port and address of a server; port 0 (the system chooses, tests) may repeat.
CREATE UNIQUE INDEX game_server_listener_server_port_key
    ON game.game_server_listener (game_server_id, port, listen_ip) WHERE port <> 0;

COMMENT ON TABLE game.game_server_listener IS 'server: new (K116); the listeners of the login API and the side services';
COMMENT ON COLUMN game.game_server_listener.listener_id IS 'server: new; the id the admin command names';
COMMENT ON COLUMN game.game_server_listener.service IS 'server: new; login_tls, login_dev (plain HTTP, development, loopback), chat_auction, clan, clan_http, subevent, game_events';
COMMENT ON COLUMN game.game_server_listener.listen_ip IS 'server: new; the local address the socket binds';
COMMENT ON COLUMN game.game_server_listener.port IS 'server: new; catalog socketio.*.port for the side services, spec 7.2 for the login API';
COMMENT ON COLUMN game.game_server_listener.advertised_host IS 'server: new; the host the client is given; NULL = the catalog host (socketio.*.host) or the client''s built-in login URL';
COMMENT ON COLUMN game.game_server_listener.tls IS 'server: new; must match the service (game_events and login_dev are plain)';
COMMENT ON COLUMN game.game_server_listener.enabled IS 'server: new; a disabled row is not bound';
COMMENT ON COLUMN game.game_server_listener.sort_order IS 'server: new; bind order within the service (then the port)';
COMMENT ON COLUMN game.game_server_listener.created_at IS 'server: new';
COMMENT ON COLUMN game.game_server_listener.updated_at IS 'server: new';

-- A zone endpoint: one UDP socket and one TCP listener on `udp_port + tcp.port_offset` (the client
-- adds the catalog offset to the ZonePort itself, so the TCP port is never stored). Phase 2
-- channels (K113 Q2): channel n of zone M has its own UDP/TCP pair, so a channel is one more
-- endpoint row plus its (zone, channel) row below.
CREATE TABLE game.game_server_zone_endpoint (
    game_server_id integer NOT NULL,
    endpoint_id integer NOT NULL,
    listen_ip inet NOT NULL,
    advertised_ip inet NOT NULL,
    udp_port integer NOT NULL,
    max_connections integer NOT NULL,
    enabled boolean NOT NULL DEFAULT true,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    -- covers game_server_zone_endpoint_game_server_id_fkey (K109)
    CONSTRAINT game_server_zone_endpoint_pkey PRIMARY KEY (game_server_id, endpoint_id),
    CONSTRAINT game_server_zone_endpoint_game_server_id_fkey FOREIGN KEY (game_server_id)
        REFERENCES game.game_server (game_server_id),
    CONSTRAINT game_server_zone_endpoint_endpoint_id_check CHECK (endpoint_id > 0),
    CONSTRAINT game_server_zone_endpoint_listen_ip_check
        CHECK (masklen(listen_ip) = CASE family(listen_ip) WHEN 4 THEN 32 ELSE 128 END),
    -- the login API's ZoneIP is an IPv4 address (catalog http SelectCharacterResponse.ZoneIP)
    CONSTRAINT game_server_zone_endpoint_advertised_ip_check
        CHECK (family(advertised_ip) = 4 AND masklen(advertised_ip) = 32),
    CONSTRAINT game_server_zone_endpoint_udp_port_check CHECK (udp_port BETWEEN 1 AND 65535),
    CONSTRAINT game_server_zone_endpoint_max_connections_check CHECK (max_connections > 0)
);

COMMENT ON TABLE game.game_server_zone_endpoint IS 'server: new (K116); a zone endpoint (ZonePort pair)';
COMMENT ON COLUMN game.game_server_zone_endpoint.endpoint_id IS 'server: new; the endpoint id World registers the instances with';
COMMENT ON COLUMN game.game_server_zone_endpoint.listen_ip IS 'server: new; the local address both sockets bind';
COMMENT ON COLUMN game.game_server_zone_endpoint.advertised_ip IS 'Rise: SelectCharacterResponse.ZoneIP';
COMMENT ON COLUMN game.game_server_zone_endpoint.udp_port IS 'Rise: SelectCharacterResponse.ZonePort; TCP = udp_port + catalog tcp.port_offset';
COMMENT ON COLUMN game.game_server_zone_endpoint.max_connections IS 'server: new; most open TCP connections of the endpoint (guessed)';
COMMENT ON COLUMN game.game_server_zone_endpoint.enabled IS 'server: new; a disabled endpoint is not bound and hosts nothing';
COMMENT ON COLUMN game.game_server_zone_endpoint.created_at IS 'server: new';
COMMENT ON COLUMN game.game_server_zone_endpoint.updated_at IS 'server: new';

-- The channels an endpoint serves, one row each; an instance is started per row (K113 Q2, K116).
-- `zone_id` is the zone of the content (content.zone_definition.zone_id, M); `channel` is n, from 1.
-- The zone number the client is sent for channel n of zone M is M + n - 1 (K113 Q2,
-- docs/phase-2/re/R-06-07-channels.md: Dorion 1..5 = 7000..7004). The number of channels of a
-- zone is the number of its rows (K116 puts every endpoint in the database; it supersedes the
-- "fixed count from config" of K113 Q3 for the endpoint list). Each channel of a zone is served by
-- one endpoint (the unique key); the boot refuses a gap among the enabled channels (channel 2
-- without channel 1), so a disabled endpoint never renumbers the others.
-- No foreign key to content.zone_definition: this server-owned table must not block the content
-- import; the boot refuses a zone the content does not have (ZoneSetup::from_content).
CREATE TABLE game.game_server_endpoint_zone (
    game_server_id integer NOT NULL,
    endpoint_id integer NOT NULL,
    zone_id integer NOT NULL,
    channel smallint NOT NULL,
    -- covers game_server_endpoint_zone_endpoint_fkey (K109)
    CONSTRAINT game_server_endpoint_zone_pkey
        PRIMARY KEY (game_server_id, endpoint_id, zone_id, channel),
    CONSTRAINT game_server_endpoint_zone_channel_key UNIQUE (game_server_id, zone_id, channel),
    CONSTRAINT game_server_endpoint_zone_endpoint_fkey FOREIGN KEY (game_server_id, endpoint_id)
        REFERENCES game.game_server_zone_endpoint (game_server_id, endpoint_id),
    CONSTRAINT game_server_endpoint_zone_zone_id_check CHECK (zone_id > 0),
    CONSTRAINT game_server_endpoint_zone_channel_check CHECK (channel >= 1)
);

COMMENT ON TABLE game.game_server_endpoint_zone IS 'server: new (K116); the channels (zone, channel) a zone endpoint serves';
COMMENT ON COLUMN game.game_server_endpoint_zone.zone_id IS 'Rise: zone (content.zone_definition.zone_id); the wire zone number of the channel is zone_id + channel - 1 (K113 Q2)';
COMMENT ON COLUMN game.game_server_endpoint_zone.channel IS 'Rise: channel number n from 1 (the 0x35 name "<Zone> n", K113 Q2)';

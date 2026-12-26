-- Phase 8 Task 12: the listener of the account web panel (K116: every address and port is a row).
-- docs/tools/game-servers.md. Approved 2026-12-22 (P4, K240 (2)): it replaces a check by a
-- wider one; no row changes.

ALTER TABLE game.game_server_listener
    DROP CONSTRAINT game_server_listener_service_check,
    ADD CONSTRAINT game_server_listener_service_check CHECK (service IN (
        'login_tls', 'login_dev', 'chat_auction', 'clan', 'clan_http', 'subevent', 'game_events',
        'account_panel'));
COMMENT ON COLUMN game.game_server_listener.service IS 'server: new; login_tls, login_dev (plain HTTP, development, loopback), chat_auction, clan, clan_http, subevent, game_events, account_panel (the account web panel)';
COMMENT ON COLUMN game.game_server_listener.tls IS 'server: new; must match the service (game_events and login_dev are plain; account_panel may be plain on loopback)';

-- K300 (3) (2026-12-24, user decision): the account's history shows each login with a shortened address
-- (its first two parts, kept in `detail`), and the rows of the logins (kind 12 GameLogin, 13 PanelLogin) are
-- kept 90 days. game.account_event stays append-only for the server role (scripts/db/grants.sql): it removes
-- old logins only through this function, which touches no other kind, removes at most `batch` rows older
-- than `keep_days` days and refuses a period under one day. The server calls it once a day outside the tick
-- (ro-server economy_purge.rs).

CREATE FUNCTION game.purge_login_events(keep_days integer, batch integer) RETURNS bigint
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = pg_catalog, game
AS $purge$
DECLARE
    removed bigint;
BEGIN
    IF keep_days IS NULL OR keep_days < 1 THEN
        RAISE EXCEPTION 'keep_days must be at least 1, got %', keep_days;
    END IF;
    IF batch IS NULL OR batch < 1 OR batch > 100000 THEN
        RAISE EXCEPTION 'batch must be 1 to 100000, got %', batch;
    END IF;
    DELETE FROM game.account_event
    WHERE account_event_id IN (
        SELECT account_event_id FROM game.account_event
        WHERE kind IN (12, 13) AND occurred_at < now() - make_interval(days => keep_days)
        ORDER BY account_event_id
        LIMIT batch
    );
    GET DIAGNOSTICS removed = ROW_COUNT;
    RETURN removed;
END
$purge$;

REVOKE ALL ON FUNCTION game.purge_login_events(integer, integer) FROM PUBLIC;

COMMENT ON COLUMN game.account_event.detail IS 'server: new; at most 200 characters, never a secret; of a login (kind 12, 13) the first two parts of its address (K300 (3))';

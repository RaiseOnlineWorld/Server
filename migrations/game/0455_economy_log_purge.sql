-- K276 (3) (2026-12-23, user decision): the economy log keeps its rows 30 days, the period a setting of
-- the server (`db.economy_log_keep_days`). The table stays append-only for the server role
-- (scripts/db/grants.sql): it may not delete a row itself, only call this function, which removes at most
-- `batch` rows older than `keep_days` days and refuses a period under one day. The server calls it once a
-- day outside the tick (ro-server economy_purge.rs), batch after batch.

CREATE FUNCTION game.purge_economy_log(keep_days integer, batch integer) RETURNS bigint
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
    -- The oldest rows first: the row numbers grow with the time, so the scan stops at the first young row.
    DELETE FROM game.economy_log
    WHERE log_id IN (
        SELECT log_id FROM game.economy_log
        WHERE occurred_at < now() - make_interval(days => keep_days)
        ORDER BY log_id
        LIMIT batch
    );
    GET DIAGNOSTICS removed = ROW_COUNT;
    RETURN removed;
END
$purge$;

REVOKE ALL ON FUNCTION game.purge_economy_log(integer, integer) FROM PUBLIC;

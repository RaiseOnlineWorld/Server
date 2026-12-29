-- K388 (2026-12-27, user decision; P9-356): the quests a character accepted and abandoned, the two events the
-- client logs with `Quest.QuestCancelAndAddLog` (types 1 and 2, docs/phase-5/re-quests.md R10 (b)). Table
-- document: docs/data/tables/quest_log.md. Append-only for the server role (scripts/db/grants.sql): it inserts
-- and reads, and removes rows only through game.purge_quest_log below. The rows are kept
-- `db.quest_log_keep_days` days (default 90).

CREATE TABLE game.quest_log (
    quest_log_id bigint GENERATED ALWAYS AS IDENTITY,
    occurred_at timestamptz NOT NULL,
    character_id bigint NOT NULL,
    quest_id integer NOT NULL,
    event smallint NOT NULL,
    npc_id integer,
    zone_id integer NOT NULL,
    CONSTRAINT quest_log_pkey PRIMARY KEY (quest_log_id),
    CONSTRAINT quest_log_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT quest_log_event_check CHECK (event IN (1, 2)),
    CONSTRAINT quest_log_npc_check CHECK (event = 1 OR npc_id IS NULL)
);
CREATE INDEX quest_log_character_id_occurred_at_idx ON game.quest_log (character_id, occurred_at);
CREATE INDEX quest_log_occurred_at_idx ON game.quest_log (occurred_at);

COMMENT ON TABLE game.quest_log IS 'server: new; the quests a character accepted and abandoned; append-only (K388)';
COMMENT ON COLUMN game.quest_log.quest_log_id IS 'server: new; row number, in write order';
COMMENT ON COLUMN game.quest_log.occurred_at IS 'server: new; server time of the event';
COMMENT ON COLUMN game.quest_log.character_id IS 'server: new; the character that accepted or abandoned';
COMMENT ON COLUMN game.quest_log.quest_id IS 'server: new; content.quest.quest_id; no foreign key: a patch may remove a quest';
COMMENT ON COLUMN game.quest_log.event IS 'server: new; enum: QuestLogEvent (1 accepted, 2 abandoned); QuestCancelAndAddLog type';
COMMENT ON COLUMN game.quest_log.npc_id IS 'server: new; the NPC that gave the quest, for an accept; NULL for an abandon';
COMMENT ON COLUMN game.quest_log.zone_id IS 'server: new; the zone where it happened';

-- The only way the server role removes rows: at most `batch` rows older than `keep_days` days, oldest first;
-- a period under one day is refused. Called once a day outside the tick (ro-server economy_purge.rs).
CREATE FUNCTION game.purge_quest_log(keep_days integer, batch integer) RETURNS bigint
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
    DELETE FROM game.quest_log
    WHERE quest_log_id IN (
        SELECT quest_log_id FROM game.quest_log
        WHERE occurred_at < now() - make_interval(days => keep_days)
        ORDER BY quest_log_id
        LIMIT batch
    );
    GET DIAGNOSTICS removed = ROW_COUNT;
    RETURN removed;
END
$purge$;

REVOKE ALL ON FUNCTION game.purge_quest_log(integer, integer) FROM PUBLIC;

-- Who may do what in the game database (Phase 8 Task 5; gap G-P3-26).
--
-- Not a migration: a migration that ran before the roles existed would be recorded as done and the rights
-- would never come. This script gives the whole state each time and may run any number of times.
-- `ro-server migrate` runs it after the migrations (the same file, built into the binary). By hand:
--
--   sudo -u postgres psql -X -v ON_ERROR_STOP=1 --single-transaction -d rizeonline -f scripts/db/grants.sql
--
-- Where a role is missing (development, tests) it warns and changes nothing. The first run on a database
-- that somebody else created must be made by an administrator, because it hands the tables over.
--
-- A task that adds a table to `game` that is only ever appended to, or a table to `content` that the
-- running server writes, adds ONE line to the lists below. Everything else follows by itself.
DO $rights$
DECLARE
    -- The names can be replaced for a test: set_config('rizeonline.owner_role', ...).
    owner_role  CONSTANT text := coalesce(nullif(current_setting('rizeonline.owner_role', true), ''), 'rizeonline_owner');
    server_role CONSTANT text := coalesce(nullif(current_setting('rizeonline.server_role', true), ''), 'rizeonline_server');
    backup_role CONSTANT text := coalesce(nullif(current_setting('rizeonline.backup_role', true), ''), 'rizeonline_backup');

    -- Append-only tables: the server may add rows and read them, never change or delete one.
    append_only CONSTANT text[] := ARRAY[
        'game.economy_log',
        'game.account_event',          -- what happened to an account (Phase 8 Tasks 12 and 19)
        'game.cash_shop_order_item',   -- what an order was sold with (Phase 8 Task 12)
        'game.content_edit',           -- the history of GM edits (Phase 8 Task 22c)
        'game.support_ticket_message', -- the messages of a support ticket (K308 (6))
        'game.quest_log'               -- the quests accepted and abandoned (K388)
    ];
    -- Tables of `content` the running server writes: table, right.
    content_writes CONSTANT text[] := ARRAY[
        ['content.cash_shop_product', 'UPDATE (stock)'],  -- a purchase of a limited product
        ['content.imported_value_override', 'INSERT, UPDATE'],  -- values a GM changed (Phase 8 Task 22c)
        -- the operator's own drop tables, whose rows a GM edits, adds and removes themselves (K51, Phase 8
        -- Task 22b, P9-289); a changed chance or weight empties its measurement (K239, K266)
        ['content.monster_drop_slot',
         'INSERT, DELETE, UPDATE (drop_rate, rune_type, verified_on, measured_kills, measured_boxes, measured_finds)'],
        ['content.monster_drop_group_item',
         'INSERT, DELETE, UPDATE (amount, weight, rune_type, verified_on)']
    ];
    -- Functions the server role may call (owned by the owner, run with its rights): the only way the server
    -- removes rows of an append-only table, each with its own bounds.
    server_calls CONSTANT text[] := ARRAY[
        'game.purge_economy_log(integer, integer)',  -- the economy log's period (K276 (3))
        'game.purge_login_events(integer, integer)',  -- the logins' period in the history (K300 (3))
        'game.purge_quest_log(integer, integer)'      -- the quest log's period (K388)
    ];
    -- The records of the migrations: only the owner writes them.
    tracking CONSTANT text[] := ARRAY['content._sqlx_migrations', 'game._sqlx_migrations'];

    missing text;
    owner_oid oid;
    thing record;
    entry text;
    pair text[];
BEGIN
    SELECT string_agg(name, ', ' ORDER BY name) INTO missing
    FROM unnest(ARRAY[owner_role, server_role, backup_role]) AS name
    WHERE NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = name);
    IF missing IS NOT NULL THEN
        RAISE WARNING 'no rights given, these roles do not exist: % (scripts/db/roles.sql creates them)', missing;
        RETURN;
    END IF;
    IF to_regnamespace('content') IS NULL OR to_regnamespace('game') IS NULL THEN
        RAISE EXCEPTION 'the schemas content and game do not exist: run the migrations first';
    END IF;
    SELECT oid INTO STRICT owner_oid FROM pg_roles WHERE rolname = owner_role;

    -- 1. The owner. Tables made before the roles existed belong to whoever made them, and the default
    -- rights below only cover what the owner role makes itself. The sequence of an identity column
    -- follows its table and is left out.
    FOR thing IN
        SELECT 'SCHEMA' AS kind, format('%I', n.nspname) AS name
        FROM pg_namespace n
        WHERE n.nspname IN ('content', 'game') AND n.nspowner <> owner_oid
        UNION ALL
        SELECT CASE c.relkind WHEN 'S' THEN 'SEQUENCE' WHEN 'v' THEN 'VIEW'
                              WHEN 'm' THEN 'MATERIALIZED VIEW' ELSE 'TABLE' END,
               format('%I.%I', n.nspname, c.relname)
        FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname IN ('content', 'game') AND c.relowner <> owner_oid
          AND c.relkind IN ('r', 'p', 'S', 'v', 'm')
          AND NOT (c.relkind = 'S' AND EXISTS (
                SELECT 1 FROM pg_depend d
                WHERE d.classid = 'pg_class'::regclass AND d.objid = c.oid
                  AND d.refclassid = 'pg_class'::regclass AND d.deptype IN ('a', 'i')))
    LOOP
        EXECUTE format('ALTER %s %s OWNER TO %I', thing.kind, thing.name, owner_role);
    END LOOP;

    -- 2. Everything away, then what each role needs. One transaction: nobody sees the state between.
    EXECUTE format('REVOKE ALL ON SCHEMA content, game FROM PUBLIC, %I, %I', server_role, backup_role);
    EXECUTE format('REVOKE ALL ON ALL TABLES IN SCHEMA content, game FROM PUBLIC, %I, %I', server_role, backup_role);
    EXECUTE format('REVOKE ALL ON ALL SEQUENCES IN SCHEMA content, game FROM PUBLIC, %I, %I', server_role, backup_role);

    EXECUTE format('GRANT USAGE ON SCHEMA content, game TO %I, %I', server_role, backup_role);
    EXECUTE format('GRANT SELECT ON ALL TABLES IN SCHEMA content, game TO %I, %I', server_role, backup_role);
    EXECUTE format('GRANT SELECT ON ALL SEQUENCES IN SCHEMA content, game TO %I', backup_role);
    EXECUTE format('GRANT INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA game TO %I', server_role);
    EXECUTE format('GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA game TO %I', server_role);

    -- 3. The same for tables a later migration makes.
    EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE %I IN SCHEMA content, game GRANT SELECT ON TABLES TO %I, %I',
                   owner_role, server_role, backup_role);
    EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE %I IN SCHEMA content, game GRANT SELECT ON SEQUENCES TO %I',
                   owner_role, backup_role);
    EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE %I IN SCHEMA game GRANT INSERT, UPDATE, DELETE ON TABLES TO %I',
                   owner_role, server_role);
    EXECUTE format('ALTER DEFAULT PRIVILEGES FOR ROLE %I IN SCHEMA game GRANT USAGE, SELECT ON SEQUENCES TO %I',
                   owner_role, server_role);

    -- 4. The exceptions. A name that is no table is an error: a typing mistake must not leave a table open.
    FOREACH entry IN ARRAY append_only LOOP
        IF to_regclass(entry) IS NULL THEN
            RAISE EXCEPTION 'grants.sql lists the append-only table %, which does not exist', entry;
        END IF;
        EXECUTE format('REVOKE UPDATE, DELETE ON %s FROM %I', to_regclass(entry), server_role);
    END LOOP;
    FOREACH entry IN ARRAY tracking LOOP
        IF to_regclass(entry) IS NULL THEN
            RAISE EXCEPTION 'grants.sql lists the migration table %, which does not exist', entry;
        END IF;
        EXECUTE format('REVOKE INSERT, UPDATE, DELETE ON %s FROM %I', to_regclass(entry), server_role);
    END LOOP;
    FOREACH entry IN ARRAY server_calls LOOP
        IF to_regprocedure(entry) IS NULL THEN
            RAISE EXCEPTION 'grants.sql lists the function %, which does not exist', entry;
        END IF;
        EXECUTE format('ALTER FUNCTION %s OWNER TO %I', to_regprocedure(entry), owner_role);
        EXECUTE format('REVOKE ALL ON FUNCTION %s FROM PUBLIC', to_regprocedure(entry));
        EXECUTE format('GRANT EXECUTE ON FUNCTION %s TO %I', to_regprocedure(entry), server_role);
    END LOOP;
    FOREACH pair SLICE 1 IN ARRAY content_writes LOOP
        IF to_regclass(pair[1]) IS NULL THEN
            RAISE EXCEPTION 'grants.sql lists the content table %, which does not exist', pair[1];
        END IF;
        EXECUTE format('GRANT %s ON %s TO %I', pair[2], to_regclass(pair[1]), server_role);
    END LOOP;
END
$rights$;

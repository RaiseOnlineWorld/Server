-- The three database roles of a production machine, and who may connect to the database (Phase 8 Task 5).
--
-- Roles belong to the whole PostgreSQL cluster and only an administrator may create them, so this is a
-- script a person runs, never a migration. It may run any number of times:
--
--   sudo -u postgres psql -X -d rizeonline -f scripts/db/roles.sql
--
-- It works on the database it is connected to. Run it again after a restore or after a database was
-- copied: the rights on the database itself do not travel with a copy (`deploy.sh` does it by itself).
--
--   rizeonline_owner    owns every table; runs the migrations and the import
--   rizeonline_server   the game: what scripts/db/grants.sql gives it, nothing else
--   rizeonline_backup   reads and copies; writes nowhere
--
-- No password stands here. The recommended setup needs none: each role is used by the operating system
-- user of the same name over the local socket (`peer` in pg_hba.conf). docs/tools/database-operations.md
-- says how to set a password where one is needed.
\set ON_ERROR_STOP on

DO $guard$
BEGIN
    IF current_database() IN ('postgres', 'template0', 'template1') THEN
        RAISE EXCEPTION 'connected to "%": name the game database with -d', current_database();
    END IF;
END
$guard$;

BEGIN;

DO $roles$
DECLARE
    role_name text;
BEGIN
    FOREACH role_name IN ARRAY ARRAY['rizeonline_owner', 'rizeonline_server', 'rizeonline_backup'] LOOP
        IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = role_name) THEN
            EXECUTE format('CREATE ROLE %I', role_name);
        END IF;
        EXECUTE format('ALTER ROLE %I LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOBYPASSRLS', role_name);
    END LOOP;
END
$roles$;

ALTER ROLE rizeonline_owner NOREPLICATION;
ALTER ROLE rizeonline_server NOREPLICATION;
-- pg_basebackup needs this attribute; SELECT alone cannot copy a cluster.
ALTER ROLE rizeonline_backup REPLICATION;

-- The database itself. Its owner may create the two schemas and temporary tables (the import uses them).
SELECT format('ALTER DATABASE %I OWNER TO rizeonline_owner', current_database()) \gexec
SELECT format('REVOKE ALL ON DATABASE %I FROM PUBLIC', current_database()) \gexec
SELECT format('GRANT CONNECT ON DATABASE %I TO rizeonline_server, rizeonline_backup', current_database()) \gexec

COMMIT;

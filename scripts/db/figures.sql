-- What players own, in figures that two copies of a database can be compared by (Phase 8 Task 5):
-- one line `name=value`. Read by scripts/ops/lib.sh `figures`; reads only, one snapshot.
-- A figure over many rows adds up a hash per row, so neither the order nor the memory matters. The
-- hash is PostgreSQL's own: compare figures of the same major version only.
\set ON_ERROR_STOP on
\pset format unaligned
\pset tuples_only on
\pset fieldsep '='
\pset null ''
BEGIN TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY;

SELECT 'accounts', count(*) FROM game.account;
SELECT 'gold in banks', coalesce(sum(bank_money), 0) FROM game.account;
SELECT 'cash', coalesce(sum(cash), 0) FROM game.account;
SELECT 'bank gold and cash per account',
       coalesce(sum(hashtextextended(concat_ws(':', account_id, bank_money, cash), 0)::numeric), 0) FROM game.account;
SELECT 'characters', count(*) || ', living ' || count(*) FILTER (WHERE deleted_at IS NULL) FROM game.character;
SELECT 'gold of characters', coalesce(sum(gold), 0) FROM game.character;
SELECT 'level, experience, gold and points per character',
       coalesce(sum(hashtextextended(concat_ws(':', character_id, level, experience, awake_level, gold,
                                               action_points, loyalty, loyalty_monthly), 0)::numeric), 0)
FROM game.character;
SELECT 'item serials', count(*) FROM game.item_instance;
SELECT 'items by serial, kind and amount',
       coalesce(sum(hashtextextended(concat_ws(':', item_serial, item_id, amount), 0)::numeric), 0) FROM game.item_instance;
SELECT 'places of items',
       coalesce(sum(hashtextextended(concat_ws(':', item_serial, container, coalesce(character_id, 0),
                                               coalesce(account_id, 0), slot_number), 0)::numeric), 0)
FROM game.inventory_slot;
SELECT 'economy log', count(*) || ', last ' || coalesce(max(log_id), 0) FROM game.economy_log;
SELECT format('SELECT %L, count(*) FROM %I.%I', 'rows ' || schemaname || '.' || tablename, schemaname, tablename)
FROM pg_tables WHERE schemaname = 'game' AND tablename <> '_sqlx_migrations' ORDER BY tablename \gexec
SELECT 'end', 'complete';

COMMIT;

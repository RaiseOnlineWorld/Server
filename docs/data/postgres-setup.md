# Local PostgreSQL 19

Status as of 2026-12-07:
- The binaries are installed under `C:\Program Files\PostgreSQL\19`.
- The installer left no database cluster in its own `data` folder and registered no service; it appears to have stopped partway through the cluster creation step.
- Therefore a separate cluster was set up, and on 2026-12-07 it was registered as a Windows service:

| Setting | Value |
|---|---|
| Cluster (data) | `C:\pgdata19` (outside the repo) |
| User / password | `postgres` / password in `.env` (git-ignored; `RO_DB_URL`, `RO_TEST_DB_URL`), scram-sha-256 |
| Address | `127.0.0.1:5432` |
| Encoding | UTF8, `--no-locale` |
| Log | `C:\pgdata19\log\` (logging collector) |
| Windows service | `postgresql-x64-19`, start type **Automatic**, runs as `NT AUTHORITY\NetworkService` (registered 2026-12-07) |

The service account was granted full control of `C:\pgdata19`. The server starts automatically when the computer boots; no manual start is needed.

## Commands (PowerShell)

```powershell
Get-Service postgresql-x64-19                      # status
Start-Service postgresql-x64-19                    # start   (elevated)
Stop-Service postgresql-x64-19                     # stop    (elevated)
Restart-Service postgresql-x64-19                  # restart (elevated, e.g. after a postgresql.conf change)
$pg = 'C:\Program Files\PostgreSQL\19\bin'
$env:PGPASSWORD = '<password from .env>'; & "$pg\psql.exe" -U postgres -h 127.0.0.1 -d hdko_ref
```

Do not start the cluster with `pg_ctl start` while the service is running. To remove the service (elevated): `& "$pg\pg_ctl.exe" unregister -N postgresql-x64-19`.

## Databases

| DB | Purpose | Status |
|---|---|---|
| `hdko_ref` | The HDKO dump; only an **inspiration source** (K40, R-DATA-6), for read-only use and analysis | Loaded: 237 tables, with data (e.g. `items` 527,275, `item_upgrade_recipes` 1,328,041, `npc_positions` 13,556, `monster_drop_items` 2,215 rows). Source: `C:\ko\hdko\Server\DatabaseBackup\05.10.2026-clean.sql`, `pg_restore --no-owner --no-privileges`, without errors |
| `rizeonline_dev` | The development server's DB | Created 2026-12-07 (Phase 0 Task 11) |
| `rizeonline_test` | DB tests (`RO_TEST_DB_URL`); each test creates and drops its own `rizeonline_test_<secs>_<pid>_<n>` database from here | Created 2026-12-07 (Phase 0 Task 11) |

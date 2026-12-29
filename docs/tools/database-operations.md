# Database operations: roles, backup, restore, upgrade

For the production machine (K29, K30). Nothing here has run on a real machine yet: the scripts are written
and reviewed, the drills at the end are open. The order of a deployment is in [deployment.md](deployment.md),
what to do when something breaks in [runbooks.md](runbooks.md).

## Roles

| Role | System user | May |
|---|---|---|
| `rizeonline_owner` | `rizeonline_owner` | owns every table; migrations and imports. Never used by the running game |
| `rizeonline_server` | `rizeonline_server` | read everything; write `game`; nothing in `content` but the stock of a limited shop product; only add to `game.economy_log`; never touch the migration records |
| `rizeonline_backup` | `rizeonline_backup` | read everything and copy the cluster (attribute `REPLICATION`); write nothing |

- Each role logs in over the local socket as the system user of the same name (`peer` in `pg_hba.conf`,
  the default of Debian and Ubuntu). **No password exists, so none can leak.** If one is ever needed (a
  database on another machine), set it by hand with `\password <role>` in psql and put the address into the
  role's file under `/etc/rizeonline`; never into the repository or a command line.
- `scripts/db/roles.sql` creates the roles, once per cluster, as an administrator. It also gives the rights
  on the database itself; those do not travel with a copied or restored database, so run it again then.
- `scripts/db/grants.sql` gives the rights on the tables. `ro-server migrate` runs it after every
  migration. It is no migration on purpose: one that ran before the roles existed would never come back.
- **A task that adds a table** changes nothing here, except: a table that is only ever added to gets a line
  in the list `append_only`, and a `content` table the running server writes gets one in `content_writes`.
  The test `ro-db::roles` walks every table of the database and fails when a table of `game` has rights
  nobody decided.

## Commands of the binary

| Command | Role | Does |
|---|---|---|
| `ro-server --config … migrate` | owner | pending migrations, then the rights. In production it fails when a role is missing |
| `ro-server --config … schema-status` | any | one word: `up-to-date`, `behind` (this binary brings migrations), `ahead` (the database is newer: this binary cannot run), `dirty`, `checksum-mismatch`. Writes nothing |
| `ro-import import --build … --skip-game-server-seed` | owner | the imported tables |
| `ro-import report --build …` | owner | compares them with their source; exit code 1 when they differ |

The production server never migrates by itself. It refuses a schema that is not exactly its own, and content
that was not imported from the very snapshot and mapping files it was built with: `ro-import` writes their
stamp into `content.import_meta.source_sha256`, the binary carries it. So every release needs the import,
even when the client build is the same.

## Backup

Decided in K237: an incremental backup every hour, on the same machine for now.

| Part | When | Where |
|---|---|---|
| Full copy of the cluster, and the files a new machine needs (`/etc/rizeonline` with its secrets and certificates, the shop's folder) | every night, 04:30 UTC (`rizeonline-backup-full.timer`) | `/var/backups/rizeonline/full/<time>/` |
| Incremental copy: only the blocks that changed since the last full copy | every hour (`rizeonline-backup-hourly.timer`) and at every deployment, while nobody plays | `hourly/<time>/` |

**What can be lost, plainly:**

| What breaks | Lost |
|---|---|
| the server program crashes | what was played since the last save, about one minute |
| the database is damaged or somebody deletes something in it | **up to about one hour**: everything since the last hourly backup |
| **the disk or the machine is lost** | **everything, the backups too: they lie on the same disk.** Only a second target ends this. With one it is up to about one hour |

- A backup gives back the moment it was made. There is no way to a moment between two of them: the continuous
  archive that would allow it was decided against.
- **Every backup is proven before it counts.** `backup.sh` builds a database from it (`pg_combinebackup`), compares
  every file with its checksum (`pg_verifybackup`), starts it closed to everybody and reads what the players own; at
  night it reads every row. Only then the backup gets the file `COMPLETE`. A backup that fails is renamed to
  `<time>.failed`, never used, and the timer reports an error. So the machine practises the restore every hour.
- Every hourly copy builds on the last full one, not on the hour before: a restore needs two folders, and one broken
  hour does not spoil the next. Without a usable full copy it makes a full one by itself.
- PostgreSQL must keep the list of changed blocks for that: `summarize_wal = on` (`ops/postgresql/rizeonline.conf`).
- The proof needs room for one more copy of the database and reads it once an hour, with the lowest priority for
  the disk. How much the players feel of it is measured in the load run (Phase 8 Task 31).
- **The economy log** keeps its rows `db.economy_log_keep_days` days (default 30, K276). Once a day the server
  removes the older ones in batches of 10,000 through `game.purge_economy_log` (the server role may call it,
  never delete a row itself) and logs how many went.
- **The quest log** keeps its rows `db.quest_log_keep_days` days (default 90, K388), removed the same way through
  `game.purge_quest_log`.
- **How long they are kept** (K276; `deploy.conf`): full copies 7 days, hourly ones 1 day, and always the two newest
  full ones. Room: about 8 times the size of the database.
- The backups are not encrypted, like the database beside them; only root and postgres can read them.
- `/opt/rizeonline/releases` is not in the backup: keep each release's archive where it was built.
- `sudo backup.sh status` says how old they are; it also writes `/var/lib/rizeonline/metrics/backup.prom` for the
  monitoring (Phase 8 Task 6).

**A second target (S3, later)** is plugged in at one place: the function `second_target` in `scripts/db/backup.sh`,
called with every proven backup. What it has to do stands there: encrypt first, and fail when the target was not
reached.

## Restore

`scripts/db/restore.sh` builds a second database cluster from a backup in an **empty** folder, proves it and stops it
again. It never touches a running database. Always first with `--dry-run`.

```bash
ls /var/backups/rizeonline/hourly /var/backups/rizeonline/full      # only folders with the file COMPLETE
sudo scripts/db/restore.sh --backup /var/backups/rizeonline/hourly/<time> --into /srv/restored --dry-run
sudo scripts/db/restore.sh --backup /var/backups/rizeonline/hourly/<time> --into /srv/restored
```

`--keep-running` leaves it running beside the real one, to look something up. How it becomes the real database:
[runbooks.md](runbooks.md), "The database is damaged".

## Comparing two databases

`scripts/db/verify-backup.sh figures <database> <file>` writes what players own in about 50 figures: gold,
Cash, points, levels, items by serial number with their places, the economy log, the rows of every table.
`compare <A> <B>` must say "equal". `deploy.sh` uses it for the copy, after the migration and on the way back.

## Drills

A backup that was never restored is a hope. Each drill is written down here with its date and duration.

| Drill | How often | Last | Minutes |
|---|---|---|---|
| Copy `full/<time>` and `hourly/<time>` to another machine with the same PostgreSQL and restore there | monthly | never | – |
| The restored database becomes the real one ([runbooks.md](runbooks.md), "The database is damaged"), server started, a login | before the opening | never | – |
| A deployment with a migration that fails after step 4 returns to the old state | before the opening | never | – |
| A deployment without a migration that fails after step 4 returns to the old state | before the opening | never | – |
| A deployment stops when a save is missing (stop the database, then the server) | before the opening | never | – |
| A deployment with an approved change; the same with a wrong one goes back | before the first such release | never | – |
| Upgrade of a restored production copy by the next release (G-P8-07) | before each release with a migration | never | – |
| The migration order at a join (P9-343): a database that ran one branch gets the other branch's lower-numbered migrations after its own and must equal a fresh one. CI runs it for the Phase 5 join (`ro-db` `migrate::a_branch_joined_late_gives_the_database_of_a_fresh_build`, scope `db`); before a shared database is upgraded at a join, restore a copy of it, migrate the copy with the joined set and `compare` it with a fresh database built in version order | at each join of branches, before a shared database is upgraded | – | – |

After the monthly drill: `sudo touch /var/backups/rizeonline/DRILL`, so the monitoring knows.

## Rules for migrations (K213 (2))

- A migration only adds. A removal comes one release later, when nothing reads the old form any more.
- A migration never depends on a migration of a branch that has not joined yet (P9-343): at the join the lower-numbered
  migrations of the other branch run after it on a database that already ran its own branch.
- A migration changes nobody's gold, Cash, points, levels or items: `deploy.sh` compares and goes back when it
  does. The exception (K237 (4)): the change was written down in `ops/expected-changes/` and approved by the user
  beforehand; then exactly that change is accepted, per account, character and item, and anything else goes back.
- An applied migration file is never edited (`checksum-mismatch`).

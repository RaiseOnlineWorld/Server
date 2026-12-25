# CI scopes and test categories

Decision K72: CI is split into test categories so that not everyone runs every test.
`scripts/ci.ps1` (Windows PowerShell 5.1) and `scripts/ci.sh` (bash) implement the same scopes.

```text
./scripts/ci.ps1 [-Scope <name>[,<name>...]] [-Base <git ref>] [-NoDependents] [-DryRun]
./scripts/ci.sh  [--scope <name>[,<name>...]] [--base <git ref>] [--no-dependents] [--dry-run]
```

The default scope is `all`, so a call without arguments is the full gate it always was. Several
scopes can be combined with commas (`-Scope affected,codegen`); shared steps run once. Every run
prints its steps, which categories ran and a summary line
`CI OK|FAILED: scope=… categories=… steps=… tests=… time=…`, and stops with a non-zero exit code at
the first failing step.

## Rule of use

- A worktree task runs `affected`, plus any category its change needs that `affected` does not
  select by itself (for example `codegen` after a catalog change made by hand in a crate).
- The rounds of a phase run `affected` with `-NoDependents` / `--no-dependents` (K315, below): the
  tests of the changed crates only. `heavy` is added only when the round changes a migration, the
  import or a mapping. The phase close runs `all`, `heavy`, `full`, `deny` and `uexport` on the joined
  tree (K314), which tests every dependent crate.
- The controller runs `all` before every merge into the integration branch (`phase-1-enter-world` in Phase 1).
- `full` is run by the Phase 0 acceptance script (R-TEST-2) and by anyone who changes the catalog
  import or the full-data tests.
- `parity` is run at a phase acceptance (Phase 3: Task 42) and by anyone who changes a parity test
  of that category; never by `all`, `affected` or `full` (ruling on Phase 3 Task 34).

## Scopes

| Scope | Steps | Needs |
|---|---|---|
| `quick` | `cargo fmt --check`, `cargo clippy --workspace --all-targets -D warnings`, category guard, nextest profile `quick` | nothing external |
| `db` | nextest profile `db` | `RO_TEST_DB_URL` (environment or `.env`); unset fails before any test runs |
| `heavy` | nextest profile `heavy`: the DB tests that import the real build snapshot (K109) | `RO_TEST_DB_URL`, as `db` |
| `golden` | nextest profile `golden` | the committed fixtures only |
| `codegen` | sqlx offline check (`cargo clean -p ro-db` + `cargo check -p ro-db --all-targets` with `SQLX_OFFLINE=true`, in its own build directory `<target>/sqlx-check` so that the other steps keep their builds; a changed `.sqlx/` also cleans the three crates with `query!` macros in the main one), `ro-codegen validate`, `ro-codegen check`, `ro-import check-mappings` | nothing external |
| `deny` | `cargo deny check` | the advisory database (network or cache) |
| `uexport` | `tools/ro-uexport` (.NET): `dotnet restore --locked-mode`, `dotnet build`, `dotnet test` — `ci.ps1` only (Windows; `ci.sh` has no .NET step) | the .NET SDK; nuget.org for the restore |
| `full` | `cargo nextest run --workspace --run-ignored only` (all `#[ignore]` tests outside the `parity` binary, which the default filter leaves out); in `ci.ps1` also the ro-uexport full tests (`tools/ro-uexport/tests/RoUexport.FullTests`: restore, build, `dotnet test`; the committed ground heights against the installed client, Phase 4 Task 4a). `ci.sh` cannot run those (.NET, Windows client) and prints that it does not | the Node prototype checkout: `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc` (G-P8-04); missing fails before any test runs. The ro-uexport full tests also need `RO_CLIENT_PAKS_DIR`, `RO_PAK_AES_KEY`, `RO_USMAP_PATH` (environment or `.env`) and the snapshot `data/builds/2026-12-04`; they fail without them. The ro-gamedb full test needs `RO_GAMEDB_KEY` and `RO_CLIENT_PAKS_DIR` (environment or `.env`) and fails without them |
| `parity` | nextest profile `parity`: the pre-registered parity tests that wait for a registered sample (Phase 3 Task 34; `docs/phase-3/parity.md`) | `RO_TEST_DB_URL`, as `db` |
| `ciscripts` | `scripts/tests/test_ci_affected.py`: the tests of the `affected` mapping. Each test builds a throwaway git repository with a fake workspace and copies of the CI scripts and reads the plan of `-DryRun`; a fake `cargo` answers `cargo metadata` and fails on anything else, so nothing is built (K315). `ci.ps1` runs both halves (ci.ps1 and ci.sh), `ci.sh` only the ci.sh half (`ShAffected`) | Python 3; for `ci.ps1` also Windows PowerShell (or `pwsh`) and the bash of Git for Windows. A missing shell fails, never skips (R-TEST-2) |
| `all` | fmt, sqlx offline check, clippy, category guard, `cargo nextest run --workspace`, `cargo deny check`, `ro-codegen validate`, `ro-codegen check`, `ro-import check-mappings`, `ciscripts`, and in `ci.ps1` the `uexport` steps | `RO_TEST_DB_URL` |
| `affected` | fmt and clippy for the whole workspace; `quick`/`db`/`golden` only for the affected crates (never `heavy`, K109); whatever the changed files outside the crates map to (below) | depends on the change |

`all` is the gate that existed before K72, step for step (same commands, same order), with the
category guard added. It runs every non-ignored test with the default nextest profile, whose filter
leaves out only the `parity` category, so it does not depend on the other category lists being right;
`heavy` is part of it. It does not run `full`, as before; `-Scope all,full` runs both.

`parity` (ruling on Phase 3 Task 34, 2026-12-15) holds the pre-registered parity tests of the
observation protocol §8 whose registered sample is not recorded yet (`ro-game::parity_acceptance`), and the upgrade parity tests of Phase 4 (`ro-game::upgrade_parity`).
Such a test fails at its vacuum guard until its sample exists (R-TEST-3): it is not ignored and never
skips, so it cannot sit in `full` (which would be red on every full CI) or in any category a routine
gate runs. The default nextest profile leaves the binary out (`[profile.default] default-filter`), so
`all`, `full` and a plain `cargo nextest run` never select it; `affected` never runs the category;
only `-Scope parity` (or `cargo nextest run --profile parity`) does, at the phase acceptance. Combined
with `all` (the acceptance command `-Scope all,full,parity`, or `affected` when it maps to `all`) it runs
after `all` and `full`: a requested category is never dropped (R-TEST-2). The binary holds no
`#[ignore]` test: the default filter leaves it out of `full` too, so an ignored test there would run
nowhere. P-DROP has its own time limit in the `parity` profile, 2 hours instead of the db tests'
40 minutes (`[[profile.parity.overrides]]`): its B = 10,000 replicates draw 3,000,000 kills from the
production generator in a debug build (`docs/phase-3/parity.md` section 7). The parity tests that pass on today's recordings stay in `db` (`ro-game::parity`).

`heavy` (decision K109, 2026-12-09) holds the DB test binaries that import the real build snapshot
`data/builds/<build>` into a test database: minutes per binary, and they repeated in every
`affected` run of a task that touched ro-db, ro-import or ro-content. They run only in `all` (the
controller's full CI after each merge) and in `-Scope heavy`; `affected` never runs them, also when
it maps a change to the `db` category. Fast DB tests stay in `db`. Since K130 (2026-12-11) the
content consumers among them (`ro-content::load`, `::creation_db`, `::phase2_zones`, `::phase5_zones`,
`::phase3_items_real`,
`::phase3_npc_magic_real`, `ro-game::level_actors_content`, `::zone_setup_db`, `::npc_spawn_real`,
`::professions_real`) import once per test binary build into a template
database and give every test its own clone (`ro_import::test_support::imported`, built on
`TestDb::from_template`; the template key is the test binary, the mappings and the build snapshot);
the `ro-import` group tests, `drop_copy` and `level_spawner` check their own import and parity reports
and still import for real. For `heavy` and `all`, `ci.ps1`/`ci.sh` first run the test
`the_snapshot_template_is_built` of each content-consumer binary on its own (one template build per
binary, in parallel), then the category: no test thread waits for another test's template build. A
task runs `-Scope affected,heavy` when it changes anything the heavy binaries pin down:

- the import (`tools/ro-import/src`) or a mapping (`docs/data/mapping/`);
- `migrations/` (the group schema tests list the exact constraints and indexes of their tables);
- the key, constraint or index section of a table document (`docs/data/tables/*.md`, section 3);
- the content loader or creation content (`crates/ro-content/src`), tested on the imported snapshot
  only in `ro-content::load` / `creation_db` / `phase2_zones` / `phase5_zones` / `phase3_items_real` /
  `phase3_npc_magic_real`;
- the test-database helper (`crates/ro-db/src/test_support.rs`).

`ro-import check-mappings --build 2026-12-04` checks every mapping file against
`docs/data/mapping/_format.md` and every source file it names against the committed manifest of the
snapshot (files of the asset exporter, Task 14E, are listed as pending).

## Mechanism

The categories `quick`, `db`, `heavy`, `golden` and `parity` are nextest profiles in
[`.config/nextest.toml`](../../.config/nextest.toml). Each profile's `default-filter` names its
test binaries explicitly (`binary_id(...)`); `cargo nextest run --profile db --workspace` runs the
DB tests. `full` is not a profile: it is every ignored test (`--run-ignored only`), independent of
the binary.

**Category guard** (in `quick`, `all` and `affected` when it runs tests): lists the workspace ONCE
with the default profile without its default-filter (`cargo nextest list --ignore-default-filter`,
which executes every test binary with `--list`, so one listing per profile cost 3.5-4.5 minutes) and
evaluates the `default-filter` of `quick`, `db`, `heavy`, `golden` and `parity` itself. It fails when a test binary is in no category ("test binary in no category:
<binary id>") or in two ("in two categories (a, b): <binary id>"). A new test binary is therefore red
until it is added to exactly one list in `.config/nextest.toml` and to the table below.

The guard understands only this subset of the nextest filterset language: `binary_id(<name>)`
(exact name; letters, digits, `_`, `:`, `/`, `.`, `-`) and one regex form
`binary_id(/^<literal characters or [a-z] ranges>$/)`, joined by `|`, in one multi-line `"""`
string without comments. Any other syntax (`package(...)`, `test(...)`, `&`, `not`, a `#` comment,
a single-line filter, ...) stops CI with a non-zero exit code and the message `unsupported
filterset ...`; extend both `ci.ps1` and `ci.sh` before using it. `ci.ps1` and `ci.sh` implement
the same rules.

**Test databases (K100).** No DB test creates or drops a database: every `DROP DATABASE` makes
PostgreSQL run an immediate checkpoint of the whole cluster (`pg_stat_checkpointer.num_requested`
+1 per drop), which was the main load of the test runs. `ro_db::test_support::TestDb` has two kinds
(the rules in full are in the module documentation of `crates/ro-db/src/test_support.rs`):

- `TestDb::tx()`, rollback mode as in Laravel's `RefreshDatabase`: one persistent database
  `rizeonline_tx_<fingerprint>` migrated once, shared by all such tests; the test's pool has one
  connection whose transaction is opened before the test gets it (code under test that calls
  `pool.begin()` gets savepoints) and rolled back when the `TestDb` is dropped. Only for tests whose
  code needs no real commit and no other session: no `migrate_all`, no import, no advisory or table
  locks, no `SET TRANSACTION`, no URL. Never a raw `COMMIT`/`END`/`ROLLBACK` (for example a
  `"BEGIN; ...; COMMIT;"` batch): it would commit into the shared database; `Drop` detects it, fails
  the test and marks the database invalid, and the next `TestDb::tx()` rebuilds it. A statement that
  is expected to fail aborts the outer transaction, so it may only be the test's last database
  statement or run inside a `pool.begin()` of the code under test. Sequences are not rolled back:
  rollback-mode tests never assert absolute ids.
- `TestDb::pooled()` / `pooled_empty()` (and `_with` variants): a leased database of a pool of
  `POOL_SIZE` (4, K109) databases `rizeonline_pool_<fingerprint>_<n>` that are never dropped; the lease is
  a session advisory lock on the admin database, taken by polling all of them. At the start of a
  lease the database goes back to the baseline state: tables that hold rows are truncated and the
  migrations' rows and sequence values restored from a snapshot; after DDL (recorded by event
  triggers) the schemas are dropped and migrated again. `pooled_empty` just drops `content` and
  `game` for tests of the migrations and the boot (the next lease rebuilds).

Prefer `TestDb::tx()` wherever the test needs no commit (K109): the pool is small, so a pooled test
waits for a free database when several runs of the same migration set are busy. Waiting leases are
served in order: a lease first takes the set's lease queue (a blocking advisory lock, which Postgres
grants in request order), polls the pool databases every 50-200 ms while it holds it and leaves the
queue once it has one, so a newcomer never overtakes a test that waits longer. `pooled_slot` (one
fixed database, `ro-db::test_support` only) does not queue. A test that holds several leases at
once can wait for another test that does the same; only `concurrent_leases_get_different_databases`
does, with two.

Building or dropping the schema holds about 2,000 / 4,000 locks in one transaction, and Postgres has
one lock table for all sessions (`max_locks_per_transaction` 128 x connections), so such work and
every `pooled_empty` lease take one of `HEAVY_SLOTS` (2) server-wide slots. A process holding a slot
for a `pooled_empty` lease that asks for another one would wait for itself and panics instead: take
`tx()`/`pooled()` before `pooled_empty()`, one `pooled_empty()` at a time. The `db-tests` override in
`.config/nextest.toml` has a `slow-timeout` (120 s x 20 = 40 min), so a DB test that hangs anyway
is killed instead of blocking a queue slot. It is longer than the 30-minute limit of the lease and
heavy-slot waits (`POLL_LIMIT_SECS`), so a long wait for a database ends with that limit's message
rather than as a kill.

The fingerprint (a hash of the embedded migration set) keys both, so branches with different
migrations never share a database. The role in `RO_TEST_DB_URL` must be a superuser (event
triggers, `session_replication_role`); otherwise a pool database is rebuilt at every lease (a
warning says so once per process). The first `TestDb` of a process sweeps once: databases of the
per-test scheme used before K100 older than 24 hours, and every rollback and pool database of
another migration set that was not used for 30 minutes (`OTHER_SET_GRACE_SECS`, K109 as amended:
a set's last use is the newest `COMMENT ON DATABASE` mark of its databases, written on every
`tx()` and every lease), the template databases of K130 not used for 2 hours (current migration
set) or 30 minutes (another set), and template clones a killed test left behind once they are 2 hours
old. Each is dropped only while the sweep holds its lock (the lease of a pool
database; the creation lock of a rollback database, which is dropped only when no session is
connected to it and never with `FORCE`: a rollback `TestDb` connects while it holds that lock, so
a database another branch's test is using stays). Two branches with different migration sets that
run at the same time therefore keep each other's databases; at rest the server holds the current
set plus sets used in the last half hour.

**DB connection budget.** Several CI runs share one PostgreSQL server (`max_connections = 100`;
the test queue runs three slots in parallel on a 12-core machine). A pooled `TestDb` holds its lease
session plus a pool of 4 connections (`TEST_POOL_MAX_CONNECTIONS`; the production default stays 10):
5 while the test runs. Around that it briefly needs one more: while a lease prepares its database
(lease session + one setup connection, + one migrating connection during a rebuild, before the
test's pool exists) and while `Drop` ends the sessions (an admin connection while the pool's
connections are still open), so the peak is about 6 per test. A rollback-mode `TestDb` uses one
connection (+1 while it is created or dropped). A test that really needs more passes explicit
options to `TestDb::pooled_with` / `pooled_empty_with` (`concurrent_migrate_all_is_safe` does). The
nextest test group `db-tests` (`[test-groups]` in `.config/nextest.toml`, `max-threads = 4`) applies
to the DB binaries through one `[[profile.default.overrides]]` whose `filter` repeats the `db`,
`heavy` and `parity` profile lists; custom profiles (`db`, `heavy`, `parity`) apply the default
profile's overrides too (checked with `cargo nextest show-config test-groups --profile db`). The
category guard fails unless that filter's alternative set equals the union of the `db`, `heavy` and
`parity` `default-filter`s and its
`test-group` is `db-tests`, so the lists cannot drift apart. Budget: 3 runs x 4 tests x 5 = 60 <= 100
in the steady state; the momentary peak of 6 per test is 72. Connections a test
detaches from its pool (`PoolConnection::detach`, e.g. `drop_copy`'s import-lock session) or opens
outside it (a second pool, as in `concurrent_migrate_all_is_safe`) are not counted.

**No soft-skip** (R-TEST-2): a category that selects no test fails (vacuum guard, R-TEST-3); `db`
and `heavy` fail when `RO_TEST_DB_URL` is neither in the environment nor in a `.env` in or above the
repository root (the same lookup `TestDb` does; the value is never printed); `full` fails when the
legacy root is missing. The only place where an empty category is accepted is `affected`, where the
affected crates may simply contain no test of that category; the summary then shows `none` for it.

Size on 2026-12-08: 825 non-ignored tests (category guard output), split over `quick`, `db` and
`golden` by the lists in `.config/nextest.toml`; `full` 6 (2026-12-07). 2026-12-09: 1479 non-ignored
tests; `heavy` took the snapshot-importing binaries out of `db` (K109).

## Test binaries

Every test binary of the workspace and its category. Unit-test binaries of libraries carry the
package name, binaries `<package>::bin/<name>`, integration tests `<package>::<file>`.

| Binary id | Category | Why |
|---|---|---|
| `ro-util` | quick | unit tests |
| `ro-bitstream` | quick | unit tests |
| `ro-bitstream::props` | quick | property tests, generated input |
| `ro-bitstream::vectors` | golden | Node oracle vectors `tests/golden/2026-12-04/vectors/bitstream.json` |
| `ro-zlib` | quick | unit tests, including the embedded self-check vector |
| `ro-zlib::vectors` | golden | zlib oracle vectors `tests/golden/2026-12-04/vectors/zlib.json` |
| `ro-db` | quick | unit tests (no database) |
| `ro-db::secrets` | quick | connection errors against unreachable addresses; no database |
| `ro-db::content_build` | db | `TestDb` |
| `ro-db::migrate` | db | `TestDb` |
| `ro-db::settings` | db | `TestDb` |
| `ro-db::test_support` | db | `TestDb` itself: rollback mode, pool leases and their reset, template databases built once by one of two concurrent processes (whose clones and two more are copies of that build, each its own, dropped with the handle), never left ready by a failed fill (K130); the sweep's decisions (old scheme, other migration sets, templates, clones, locks, sessions) on an in-memory catalog, and once on the server |
| `ro-content` | quick | unit tests |
| `ro-content::creation` | quick | character creation rules, level-1 values and start template on content built in memory (`ContentBuilder`) and the in-memory repositories |
| `ro-content::load` | heavy | `TestDb`, a clone of the template holding the real snapshot import of the tables the content loader reads (K130) |
| `ro-content::creation_db` | heavy | `TestDb`: start-template tables (migration content 0013, K101), loader checks, level-1 values of every race with the real snapshot imported (a template clone, K130) |
| `ro-content::phase2_zones` | heavy | `TestDb`, a template clone (K130) of the real snapshot import plus the gate tables: default levels of the Phase 2 zones (content migration 0016), L_HaddarLighlands as a level of zone 3000 and the move of its spawn group (0051, K190), town points per nation, gates by (level, GUID) and their destinations, level actors (Phase 2 Task 9, K122) |
| `ro-content::phase5_zones` | heavy | Haddar 3000 and Hagard 4000 (content 0110, K219) on a template clone (K130) of the real snapshot with the spawn seed and the quests: default level and rules, ground, 133 slots, 8 NPCs, the gates by nation, ground under every spot a town point or a kingdom gate can land a player on, the move of an imported Hagard binding; module `monsters` (content 0111): every slot and kill target of the served zones has a complete row, Death Valley spawns, the 54 new rows recomputed from the quests and the fill rule; module `narun_tower` (content 0280): the floor gates, their levels, ground and spawns of all floors, the sublevels; module `maps` (content 0300 to 0304, T5b packages 0 to 2): the landing rule, Narungard and Arden Valley open, Exile Island and Sevenfold closed, their ground, landing, gates and spawns, Sevenfold's 8 rows recomputed; module `closed_zones` (content 0310 to 0319, Task 5b): the 17 prepared dungeon, arena and provisional levels with ground, landing and spawns (only Balrog spawns), the 20 closed zones, no provisional zone served |
| `ro-content::phase3_items` | db | `TestDb` with hand-written rows: items and the item base lookup, shop lists, the test shop, the sell-back boot invariant, drop slots and groups, drop caps, chest lots, the `drop_coverage` counts (Phase 3 Task 13) |
| `ro-content::phase3_drops` | db | `TestDb` with hand-written rows: the drop tables read as the client's drop generator reads them (Phase 3 Task 13b, K143, K144): the table found by the monster number, the boot refusals of a link, a 13th slot, a group above 1,000,000, a direct item at or below it, a chance beyond `u16`, a member amount outside 1..9999 or a member condition outside its column; the member conditions, rune layouts, the group report and the drop caps as loaded; the checks, defaults and comments of migration content 0022 (`TestDb::tx`, one refusal per transaction) |
| `ro-content::phase3_items_real` | heavy | `TestDb`, a template clone (K130) of the real snapshot import of the item, shop, premium and display-list tables plus the drop copy: the sell-back invariant on the real lists, the `drop_coverage` numbers of monster_drop_slot.md 2e (Phase 3 Task 13), the copied drop tables inside the bounds of the client's drop generator and their group report (Task 13b) |
| `ro-content::phase3_npc_magic` | db | `TestDb` with hand-written rows: NPC stats with their statuses, spawn points and the Phase 3 selection of what spawns (D-10), AI profiles, skills and their effect rows, charge triggers and skill pages, the mechanic settings, class reduce, bonus limits and the area skill rule (Phase 3 Task 14) |
| `ro-content::phase3_npc_magic_real` | heavy | `TestDb`, a template clone (K130) of the real snapshot import of the NPC, AI, magic, class and region tables plus the spawn seed (`level_spawner`): the spawn points of Dorion and Lunaskar, every magic type, the AI profile counts of `hdko-npc-ai.md` §1.3 and §2, the boss points and monster lines of the served levels (Phase 3 Task 14) |
| `ro-content::quests` | quick | the quest catalog on content built in memory (Phase 5 Task 2): start and end NPCs, zone bases, the wheel, the switches of `content.quest_offer_switch`, former paths, chains of previous quests, every reason that stops the boot, the known mistakes of the data (G-P5-07), the report of what stands in a quest's way |
| `ro-content::phase5_quests` | db | `TestDb` with hand-written rows: every column of a quest and its lists as loaded, all broken quests named in one boot, skill quests, the checks and defaults of migrations content 0200 and 0201 (Phase 5 Task 2) |
| `ro-content::phase5_quests_real` | heavy | `TestDb`, a template clone (K130) of the real snapshot import of the quest tables: the counts of build 2026-12-04, the two known mistakes and nothing else broken, the start NPCs of Dorion that stand nowhere, the decided rows of `quest_offer_switch` and `quest_rule_override` and that an import keeps them (Phase 5 Task 2) |
| `ro-db::repo_account` | db | `TestDb`, account repository; `set_authority` by login name without regard to case (Task 29) |
| `ro-db::repo_character` | db | `TestDb`, character repository |
| `ro-db::skillbar_save` | db | `TestDb::tx`: the skill bar in the character save (RPC 304, Phase 2 Task 11): a save with a bar replaces the rows, one without leaves them |
| `ro-db::phase3_tables` | db | `TestDb::tx`: `content.mechanic_setting` (status and source checks, the seeded keys: the three of content 0020, `LevelCap` of 0023 and the four spawn keys of 0024) and `game.economy_log` (character and item foreign keys, kind and reason stored, signed non-zero item amount, counterpart kind and id); every refusal by SQLSTATE and constraint name; columns, keys, checks, indexes and comments of both tables as their documents say (Phase 3 Task 9, K133) |
| `ro-db::item_repo` | db | `TestDb::tx` (the concurrent test: a pool database): the item repository (Phase 3 Task 15): one item transaction is one database transaction, conditional writes (a stale move, a decrement below zero, gold beyond the cap, a taken serial), the economy log rows written with the change and never malformed, and a character save that never writes items or gold |
| `ro-db::progression_save` | db | `TestDb::tx`: the progression in the character save (Phase 3 Task 27, G-P3-94): level, experience, base stats, free stat and skill points, awake level and loyalty survive a save and a load; a save without a progression leaves them; a progression the table's CHECK refuses rolls the whole save back |
| `ro-db::identity_change` | db | `TestDb::tx`: a GM's identity change (Phase 3 Task 32 fix round 1, K163): a nation change moves the account and every character, each race to its counterpart, in one transaction a load reads back; a character without a counterpart refuses the whole change; the `class_start` and account-nation foreign keys refuse a combination creation would refuse; a race change inside the table is written |
| `ro-db::quest_repo` | db | `TestDb::tx`, one test pooled: what a save, an abandon and a reset may write of a quest row, the owed points, the load behind a save under way, the unlocked quest skills in an item transaction; every rule on the in-memory repository too (Phase 5 Tasks 8, 16) |
| `ro-db::saved_buffs` | db | `TestDb::tx`: the saved buffs in the character save (Phase 3 Task 28, `game.character_saved_skill`): a final save that carries them replaces the rows, the entry reads them back with their end instant, a save without them leaves them, a row of an unknown skill refuses the whole save |
| `ro-db::account_premium` | db | `TestDb::tx`: the premiums of an account in the character save (Phase 4 Task 14, `game.account_premium`): the same steps on Postgres and on the memory repository (written, moved, removed, read by another character of the account, a row bought meanwhile kept), and the refusals of the table |
| `ro-db::bank_repo` | db | `TestDb::pooled`: the account bank in the item repository (Phase 4 Task 8): the same steps on Postgres and on the memory repository (deposit, split, merge, swap, withdrawal by another character of the account, refusals of a stranger and of stale writes, a save that writes nothing in the bank, both gold balances in one transaction with their caps), and two characters of one account racing for one item and for the gold; the item protection password, created once with the first protected item (Phase 4 Task 11c) |
| `ro-db::repo_game_server` | db | `TestDb`, game-server repository (K116): seed only into an empty table, ordered load, updates of the named columns, table checks |
| `ro-db::repo_memory` | quick | in-memory repositories, no database |
| `ro-admin` | quick | unit tests |
| `ro-admin::admin` | quick | admin API on a local listener, no database |
| `ro-social` | quick | unit tests (the listener's request-head read-ahead, lenient target and its logged form, the chat binding with a player in transfer) |
| `ro-social::stubs` | quick | side-service stubs on loopback listeners: TLS WebSocket (Engine.IO v4) with a run-time test certificate, no database |
| `ro-social::hardening` | quick | side-service stubs against hostile clients: forged character id, connection cap, session keys in trace logs; loopback, no database |
| `ro-social::chat` | quick | the chat service on loopback listeners: socket binding, routing by type, whisper by name, `pmBlock`, limits, chat text never logged; a test directory, no database |
| `ro-social::chat_presence` | quick | chat across zone change and restart (Phase 2 Task 30): World's presence updates end a binding at a leave and bind a waiting registration at an admission (whisper and Yell follow a zone change), a registration naming the zone of a transfer waits without a violation and keeps one binding, a reconnect after a restart (fresh handshake) is bound once the player is back and stays unbound when it is not, a request target with bytes Node accepts is served and the form of a refused one is logged without values; a test directory, no database |
| `ro-protocol` | quick | unit tests of the generated code |
| `ro-protocol::packet_codec` | quick | packet-layer codecs (handshake, packet header, bunch header): round trips, sizes, malformed input; no recorded data |
| `ro-protocol::rep_roundtrip` | quick | property tapes of the generated replicated classes: round trips, bits against hand-written tapes, malformed input; its ignored test (`full`) round-trips the prototype's decoded open tapes |
| `ro-protocol::wire_dump` | quick | the development wire log (Task 41): matrix lookups, hooks only for records that are not `implemented`, the line format of every carrier, no raw bytes for a record with a `secret` or `sensitive` field, a full channel drops and counts |
| `ro-protocol::phase2_udp` | quick | Phase 2 UDP catalog records (Task 16): the `Client_ReceiveSystemMessage` parameter codec (4-bit `MMO_ESystemMessageType`, round trips, out-of-range values, every truncation) and the relevancy facts of R-01 (80 m / 150 m, always-relevant and owner-only classes, update rates, priorities) |
| `ro-protocol::phase2_udp_golden` | golden | the `Client_ReceiveSystemMessage` parameters of constructed values occur bit for bit, exactly once, in the captured zone-entry line (frame 1547, PlayerController partial bunch ch_seq 845/846 of `tests/golden/2026-12-04/udp-bunches.jsonl`) |
| `ro-protocol::phase2_tcp` | quick | Phase 2 TCP and Socket.IO records (Task 15): the c2s 0x05/0x03 gate request (layout, round trip, every truncation, length overrun, trailing bytes), `chatMessage` in the real client's shape (JSON float `MessageType`, `IRP` for Say/Yell only, EMessageType values) and its malformed forms, the `integral_number` type, the s2c `chatMessage` in the official key order with address 127.0.0.1 (K121 U-3), `pmBlock` and `ClientRegistration`, the authority facts against `AuthorityTypes` |
| `ro-protocol::tcp_phase3` | quick | Phase 3 TCP records (Task 16): every Phase 3 zone TCP record of the matrix (but c2s 0x12, which waits for pre-flight M16) round trips from a constructed payload, and every truncation, a trailing byte, a bad enum value, a `bool8` out of range and a broken constant are refused; the c2s 0x06 basic-attack request, the c2s 0x18 state flags with the sit request, the c2s 0x22 buff cancel, both c2s 0x19 forms, the s2c 0x19 cast phase, the s2c 0x20 refusal reason and the signed 0x15 change field by field; the records moved to phase 8 pending evidence (Task 22: s2c 0x13/0x01, 0x34/0x01; Task 24: s2c 0x07/0x00, 0x07/0x01, 0x15/0x01, 0x15/0x03) are phase 8 rows whose codecs still round-trip and refuse the same malformed input |
| `ro-protocol::udp_phase3` | quick | Phase 3 UDP records (Task 17): every Phase 3 RPC with a codec (110; `OpenLootContainer` and `LootError` wait for an `FText` type), and the nine RPCs Task 24 moved to phase 8 (G-P3-72), which keep their codec decodes a parameter block written from the catalog types to its last bit and encodes back bit for bit; every shorter block and every code outside its enum is refused; the gold change, loot and shop parameters as captured; the classes `BP_NPC_Base_C` and `DropBox_C` with an initial state and a property update each, their layouts, checksums and the spawned NPCs' relevancy facts (R3-05) |
| `ro-protocol::tcp_roundtrip` | golden | TCP frames `tests/golden/2026-12-04/tcp-frames.jsonl` |
| `ro-protocol::http_golden` | golden | login HTTP API bodies `tests/golden/2026-12-04/http.jsonl` and malformed request bodies |
| `ro-protocol::phase2_tcp_golden` | golden | every captured s2c frame of the Phase 2 server records (0x02/0x02, 0x03/0x06, 0x05, 0x09, 0x29/0x02; 444 frames of `tests/golden/2026-12-04/tcp-frames.jsonl`) decodes as its record and encodes back byte for byte |
| `ro-protocol::tcp_phase3_golden` | golden | Phase 3 TCP records (Task 16): every captured frame of a Phase 3 record in the Task 15a kill fixtures (`tests/golden/2026-12-04/phase3/existing/combat-*.jsonl`, 72 frames: the c2s 0x06 basic-attack request, the targeted c2s 0x19, the c2s 0x18/0x01 state flag, the server's hit records) and in the Phase 1 capture (`tcp-frames.jsonl`, 141 frames: the c2s 0x19 casts of mode 2, s2c 0x19, 0x20, 0x23, the 0x29 equipment records) decodes as its record, with the per-record counts written first, and encodes back byte for byte |
| `ro-protocol::build17_golden` | golden | 71 recorded calls of client build 2026-12-17 read and write back (K238 (3)) |
| `ro-codegen::build_layers` | golden | every layer of `catalog/builds` validates; the layer of 2026-12-17 has the recorded indexes, checksums and handles |
| `ro-protocol::udp_phase3_golden` | golden | Phase 3 classes (Task 17): the initial property tapes of 120 spawned NPCs (`BP_NPC_Base_C`) and 117 loot boxes (`DropBox_C`) of the official session 2026-12-12 (`tests/golden/2026-12-04/phase3/official/udp-opens.jsonl`, `ro-pcap convert-opens`) read with the generated codecs to their last bit and write back bit for bit; each archetype export carries the class checksum and the class package; the fields every open carries |
| `ro-protocol::phase2_chat_golden` | golden | the chat Socket.IO shapes of `tests/golden/2026-12-04/sio-chat.jsonl` (`ro-pcap convert-sio-chat`: official session 3 and the 2026-12-10 wire log, identities and text replaced): every c2s `chatMessage` (all seven captured types), `pmBlock` and `ClientRegistration` decodes with the generated types, and every official s2c `chatMessage` is written again by `ChatMessageOut` byte for byte (key order, JSON types) |
| `ro-net-ue` | quick | unit tests |
| `ro-net-ue::nmt_fuzz` | quick | fuzz decode, generated input |
| `ro-net-ue::nmt_roundtrip` | quick | round trip of every NMT message from the catalog, no recorded data |
| `ro-net-ue::nmt_golden` | golden | NMT corpus `tests/golden/2026-12-04/nmt.jsonl` |
| `ro-net-ue::handshake` | quick | stateless handshake on synthetic client packets: challenge, cookie checks, secret rotation, restart, versions, malformed input |
| `ro-net-ue::notify` | quick | packet notify (`FNetPacketNotify` port) on synthetic headers: delivery notifications, reset headers, ack history, send window |
| `ro-net-ue::packet` | quick | datagram framing on generated input: termination bits, size limit, strict reader |
| `ro-net-ue::packet_golden` | golden | UDP datagrams `tests/golden/2026-12-04/udp-packets.jsonl`: byte-exact rebuild, captured handshake replies, packet headers replayed through `PacketNotify` |
| `ro-net-ue::netguid` | quick | NetGUID cache, exports and their acknowledgement, hand-written bits |
| `ro-net-ue::replication` | quick | content blocks, SerializeNewActor, RPC fields, conditions, shadow state, hand-written bits |
| `ro-net-ue::replication_golden` | golden | actor opens and PC RPC bunches of `tests/golden/2026-12-04/udp-bunches.jsonl` re-encoded bit-exact |
| `ro-net-ue::teleport_golden` | golden | the two `TeleportUserSucces` fields of official session 2 (`tests/golden/2026-12-04/udp-teleport.jsonl`, `ro-pcap convert-teleport`: token, character id, session index and zone address replaced in place by placeholders of the same length): `write_rpc` of the constructed values writes each field bit for bit, field header included, and it reads back |
| `ro-net-ue::channels` | quick | connection on synthetic traffic: paced sending under loss with a simulated client, datagram limits, partial bunches both ways, reliable ordering, channel open / close, malformed input |
| `ro-net-ue::bunch_golden` | golden | bunches `tests/golden/2026-12-04/udp-bunches.jsonl`: header round trip, initial reliable sequences, partial bunch layout |
| `ro-net-tcp::framing` | quick | frame codec on synthetic streams: split, coalesced and malformed input |
| `ro-net-tcp::framing_golden` | golden | TCP frames `tests/golden/2026-12-04/tcp-frames.jsonl` re-framed and re-split |
| `ro-net-tcp::cipher` | quick | cipher and nonce frame on generated input |
| `ro-net-tcp::cipher_vectors` | golden | Node oracle vectors `tests/golden/2026-12-04/vectors/tcp-cipher.json` |
| `ro-net-tcp::conn` | quick | connection over an in-memory duplex: handshake, framings, refused c2s frames, rate limit, outbound queue, malformed input |
| `ro-net-tcp::compress_golden` | golden | every s2c 0x04 envelope of `tests/golden/2026-12-04/tcp-frames.jsonl` re-wrapped byte-exact |
| `ro-game` | quick | unit tests |
| `ro-game::tick` | quick | instance tick, effects, queues, tick metrics and panic supervision; no database, no fixtures |
| `ro-game::world` | quick | World sessions, single-use credentials, handover barrier, instance registry, presence updates at every admission and leave (Task 30); in-memory repositories, no database |
| `ro-game::channels` | quick | channels (Phase 2 Task 17): wire zone number and name of channel n, fill-first in channel-number order, seats per channel, open/close, the channel's endpoint in the selection, `zoneChannelInfo`, the 0x35 zone number; in-memory repositories, fake instances |
| `ro-game::endpoint` | quick | zone TCP and UDP endpoints over loopback sockets: login, identity check, timeouts, routing to the instance, full instance queue, UDP link detach, K107 restart answer and link move, recently-closed drop, ICMP reset; in-memory repositories, no database |
| `ro-game::login_burst` | quick | player entity from a character row and in-memory content, the zone TCP login burst, authority in both carriers, frame kinds, per-entry actor ids |
| `ro-game::tcp_session` | quick | zone TCP session in the instance: login burst before any other message, self identity and self state (0x04 envelope) answers, pings, the unknown-opcode policy, leave of a closed connection and its report to World, join and leave queued together, entry values (bank money, session slot, actor id, start time), SmoothSync moves; World, endpoint and instance over loopback or in-memory streams, no database; the c2s 0x27 chat subs decoded and logged only (Task 30, K113 Q5) |
| `ro-game::speed` | quick | server-side speed check on the effective movement speed (K18, K91 (6), K94 P7, K96): walk/run/mount bases, the SpeedPercend slot, unwired sources accepted as logged candidates, the window and its anchor seeded at entry, client timestamps ignored, refused moves keep the saved position; hand-ticked instance with an injected clock, no database |
| `ro-game::login_burst_golden` | golden | every captured message the player writes, rewritten from its decoded values byte-exact; burst order of every login of `tests/golden/2026-12-04/tcp-frames.jsonl` |
| `ro-game::udp_join` | quick | UDP join in the instance with a simulated engine client on a real `UeConnection`: NMT_Welcome, channel and RPC order, possession check until acknowledged, AuthorizeEnterGame replies, event/quest replies, never-sent RPCs, hardware report not logged, game state at `udp.net_update_hz`, detach and refused datagrams; interest readiness on a real session (Task 14): a joined session makes the player a ready viewer, a re-attach or detach resets the viewer and the observer index, a reconnect or detach in the tick the join completes stays not ready; an issued zone transfer sends `TeleportUserSucces` (the beacon, ZoneKanalID 1, the destination level's package) and the player leaves after the departure delay with its final save at the destination (Task 27); a GM's zone transfer without a position lands on the destination's town point the same way (Task 27 fix round 2); Task 28: a channel change (c2s 0x05/0x04 to 7001) asks for the strict channel and sends `TeleportUserSucces` with 7001/7001, ZoneKanalID 1 and `L_Dorion`, the final save on channel 2 at the position the player has when it leaves; a GM's channel move lands at its position on the asked channel and its answer waits for World's |
| `ro-game::udp_join_golden` | golden | the join of a player built from the capture's decoded values, every bunch piece compared bit for bit with the reference session of `tests/golden/2026-12-04/udp-bunches.jsonl` (opens, RPCs, order), NetGUIDs injected |
| `ro-game::level_actors` | quick | the level's placed actors (Task 35): chat area, WorldSettings and NPC opens once per connection in name order with their open values (IRep from the NPC range, health from the seed, AI controller, BehaviorComponent block), `InitNpcClinet` for requests by NetGUID and by path, unseeded NPC logged once, a request repeated in one tick answered once, the WorldSettings name from the level's row, any other reference a violation, no reference to an unexported static NetGUID, NPC id range checks |
| `ro-game::level_actors_golden` | golden | against the reference session, NetGUIDs injected, `IRep` normalized: the ChatAreaMaradon_C open whole (both pieces); for the 7 captured NPC_C opens the content piece whole, the export header, our export piece bit for bit against the package map with nothing acknowledged (join tick) for the references decoded from our bunch, and the captured export piece against the package map in the captured acknowledgement state; for the 47 `InitNpcClinet` answers the content whole, our export piece (or its absence) against the package map in the client's acknowledgement state at its request (16 with, 31 without), and the 46 captured export pieces in the captured state |
| `ro-game::remote_actors_golden` | golden | the remote pawn open of the reference session (frame 1458, channel 19) against our open of a subject built from its values: the same fields (the unmodeled `m_bResHpType` taken out) and bit for bit after NetGUID normalization by role (Phase 2 Task 19) |
| `ro-game::remote_tcp_golden` | golden | the remote player records on zone TCP against the reference session (Phase 2 Task 20): every captured 0x03/0x05 player entry (72), every 0x03/0x06 entry of a player outside clans and parties (35 of 72) and every 0x29/0x02 (14) written again by a player built from the captured values |
| `ro-game::broadcast_golden` | golden | every captured s2c 0x02/0x02 of a player (376) written again by a player whose unit holds the captured state, field for field and byte for byte (Phase 2 Task 21) |
| `ro-game::npc_wire_golden` | golden | spawned NPCs against the captures (Phase 3 Task 20): the 120 captured opens of `BP_NPC_Base_C` (official 2026-12-12; the 50 without the unmodelled `RemoteViewPitch16`/`IsNpcSleep` bit for bit, the values of the server's fields in all 120, one falling monster's movement mode excepted), the 12 captured monster entries of s2c 0x03/0x05 and the 24 captured monster states of s2c 0x02/0x02 (`combat-s3moves`) written again by an NPC holding the captured values, byte for byte |
| `ro-game::equipment_golden` | golden | durability against the captures (Phase 3 Task 22): the 12 s2c 0x34/0x00 records of the Task 15a kill fixtures (`tests/golden/2026-12-04/phase3/existing/combat-*.jsonl`, 3 and 9 kills) written again by a player whose weapon holds the captured duration, byte for byte, and the wear of each kill (the 20-HP kills' 1, the 210-HP `Manki` kill's 3) against `fsd` §8 |
| `ro-game::combat_golden` | golden | the combat records against the existing kills (Phase 3 Task 24, `combat-d6b`, `combat-s3`): the s2c 0x15/0x02 and s2c 0x06 of the 11 basic kills written again byte for byte, the order request → durability → HP → attack event without a flag record, and the P-LB lower bound of the ten Chicken kills; the skill-point columns of the captured s2c 0x31/0x01 against the client's array `GetSkillPoint` (G-P3-73, the Phase 1 `tcp-frames` fixture) |
| `ro-game::buffs_golden` | golden | the buff records against the Phase 1 `tcp-frames` fixture (Phase 3 Task 28): every captured s2c 0x23, s2c 0x11 buff end and s2c 0x08/0x03 written again byte for byte, and the order of the end's two records in their frame |
| `ro-game::regen_golden` | golden | the official sit of 2026-12-12 (Phase 3 Task 29, `phase3/official/combat-sit.jsonl`, `manifest-sit.toml`): the c2s 0x18/0x02 decodes as the sit request, the s2c 0x18 echo with flag 2 and the ten tick records s2c 0x08/0x00 and 0x08/0x01 are written again by our writers byte for byte, each HP record before its MP record, and every tick after the first is the port of `HPTimeChange` (level 82, sitting) applied to the values before it |
| `ro-game::death_golden` | golden | death and revive against the captures (Phase 3 Task 26 fix rounds 1 and 2): every captured `DeathNotify` field (35 monster deaths and the observation character's death of the official session 2026-12-12, 3 monster deaths of D6B; on a monster channel with `NPC_C`'s net cache), the `RespawnClient` field and the 14 PvP `ClinetNativeDeatNotice` fields of D6A (names replaced by same-length placeholders), written again by the entities' writers, bit for bit (`ro-pcap convert-death` fixtures `phase3/official/udp-death.jsonl`, `phase3/existing/udp-death.jsonl`) |
| `ro-game::progression_golden` | golden | the experience and level records against the captures (Phase 3 Task 27 fix round 1, `ro-pcap convert-progression`): the 20 `UpdateExpClinet` / `ChangeExpClinet` pairs of the official session 2026-12-12 (19 kills and the death, the values from the session's own chain through the ports) and D6B's two level-up multicasts of another player, written again by the player's writers and compared bit for bit |
| `ro-game::admission` | quick | zone TCP frames carry the admission of the connection that read them (Task 40, G-P2-23): a replaced connection's frame is dropped and counted (`ro_tcp_stale_frames_total`), the current connection's is applied, a stale actor id of the old connection is no violation |
| `ro-game::actor_list` | quick | the answer to c2s 0x03/0x05 (Task 38a): one s2c 0x03/0x05 with an entry per requested seeded level NPC in request order (repeats answered again; own, unknown and unseeded ids get none), the entry form and values (selector 1, HP/MP of the seed, an unobserved maximum MP as 0, nation, UnitNPC, no body, empty name tail), no answer without an NPC, at most 64 entries per player and tick, a request count that overruns the frame is malformed |
| `ro-game::correction` | quick | the correction candidates (Task 37, R-04): the player entity writes s2c 0x05 (target, facing quaternion, identity scale, selector) and 0x02/0x01 from the catalog codecs with round trips, only 0x05 has a frame kind, the instance queues the candidate, places the unit and re-seeds the speed anchor for a moving candidate and answers with the actor id; the development speed-limit override through the GM command path (Task 29): a raised one accepts a run over the normal limit and refuses one over itself, a lowered one refuses the normal run, it wins over a K96 cast window both ways, `off` brings the normal limit back; K131: a full GM's (authority 0) over-limit run is applied and logged once per second, never corrected, GM mode on or off; a limited GM (250) and a player are corrected |
| `ro-game::actor_list_golden` | golden | the client's 8 captured 0x03/0x05 requests of `zone-20261204-141121-multi` sent to our instance (NPC actor ids normalized by actor name through the captured NPC opens): our NPC entries equal the 10 captured NPC entries (7 NPC actors, three asked for twice) field for field and in order |
| `ro-game::gate_text_golden` | golden | the level-range gate refusal (Phase 2 gate level text): the player entity writes s2c 0x27/0x15 `write_log_from_server` from the catalog template and the captured destination levels, byte for byte the official frame of `tcp-gate-text.jsonl` (official session 2, frame 20903), which decodes as that record |
| `ro-game::level_actors_content` | heavy | the imported Dorion content (a template clone, K130; level actors and init seeds) answers the 47 captured `ServerGetNpcClinet` requests with the captured `InitNpcClinet` contents bit for bit, and the captured 0x03/0x05 requests with the 10 captured NPC entries (Task 38a); with the registered `[interest]` values a player at the official pawn spawn sees exactly the 7 NPCs the official server opened (Phase 2 Task 19) |
| `ro-game::zone_setup_db` | heavy | the Phase 2 zones of the imported content (a template clone, K130; Task 24): every zone the development game-server rows serve builds its world from its default level (WorldSettings and placed actors, the development actor id ranges); Dorion channel 2's wire number is no content zone; the closed zones of Phase 5 T5b (Exile Island 5500, Sevenfold 7500) build theirs too |
| `ro-game::npc_spawn_real` | heavy | the spawn manager on a template clone (K130) of the real snapshot import plus the spawn seed (`level_spawner`), as `ro-content::phase3_npc_magic_real` (Phase 3 Task 18): Dorion's 325 spawners load and nothing is scheduled while no monster has combat values; with combat-ready rows made in the test database the schedule counts the bodies, points (323 field slots at 15 s) and templates (28) that SQL computes from the seeded rows, and Ent and Wraith wait their delay; the 140 skill quests of the build against the cast chain (Phase 5 Task 16): each quest skill is refused for its unlock alone while closed and passes the class-skill and nation gates once open |
| `ro-game::professions_real` | heavy | fishing, crafting and dismantling through the client's requests only, on a template clone (K130) of the real snapshot import (Phase 4 Task 20): a new character fishes with the common rod at each of Dorion's 9 areas, crafts a recipe of every profession and dismantles an item of every rule |
| `ro-game::interest_grid` | quick | the interest grid (spec 9.5, K113 Q4): candidates of the cells overlapping a radius against a brute-force scan (proptest), relocation keeps one entry, enter inside the enter radius and leave outside the exit radius (hysteresis, no flapping at the edge), the per-player cap keeps the nearest, the enter list nearest first, always-relevant subjects never leave, configuration validation |
| `ro-game::shortcuts` | quick | the skill-bar save (RPC 304, Phase 2 Task 11): the checks, round trip and malformed input, and the save through the instance tick with a simulated client |
| `ro-game::item_txn` | quick | the item transaction core (Phase 3 Task 15): the planner's checks (stacks, locks, weight, gold cap, test-shop marker, reasons), a proptest over rearrange sequences, the commit classes in the instance (an exchange applies only after its commit), the handover barrier and the inbound seam |
| `ro-game::anti_dupe` | quick | the anti-dupe proof suite (Phase 3 Task 33, spec §11.4, K145): `AntiDupeSim`, one or two hand-ticked channels with the in-memory database and a persistence stub that injects a refusal, a delayed commit, a commit whose answer is lost and a reordered answer per job; the invariant after every tick and request (every serial in one place across memory and the database, memory equal to the database plus the write-behind changes not yet committed minus the committed Exchanges not yet read, the stored items and gold equal to the start plus the economy log rows, no loot entry given twice); fixed-seed proptests over inventory moves, shop purchases and sales, the monster's drop picked up by two players and the bag operations (Phase 4 Task 7, `tests/anti_dupe/bags.rs`); a player's drop picked up twice (D-2), a crash before the commit's answer and a process crash, the handover with a pending Exchange (logout, gate, channel change), stale saves and a stale item write, double requests in one tick; rule → test map `docs/phase-3/anti-dupe.md` |
| `ro-game::shop` | quick | the NPC shop and the test shop (Phase 3 Task 23): the ported prices of the client's bodies (the sell unit with `fpl` §6.5's examples, `BuyPrice` × pieces, the 32-bit wrap refused) and its checks with their codes in the bodies' order, the interaction gate (unknown NPC, non-merchant, dead or busy player, the distance answered with `NpcMesafeError`), purchases and sales as exchanges applied after their commit with `ChangeGoldClinetSend`, `ClientReceiveLoot` and `UpdateInventoryNativeRobItemClinet` in the official order, the server-chosen slot, every line checked before anything is planned, a double purchase in one tick, the carry cap, test-shop items, the official values of the session 2026-12-12, the anti-dupe rules on both (refused commit, unknown outcome, handover), the open and closed test shop, end to end through the instance with the simulated engine client |
| `ro-game::combat` | quick | the combat core (Phase 3 Task 24, K141): the ports of `FRandomStream`, `GetHitRate`, `GetDamage` (basic attack), `GetMagicDamage`, `GetACDamage`, the HP change and the swing interval against the specifications' worked examples and vectors (`fad`, `fsd`, `fpl`), the reach, the target rules and the gate order, a monster's hit (`guessed (HDKO)` F7), the loot owner of mode 0; the seam of Task 22 (a player's fields are the stat recalc's `Player::derived`, a hit wears the attacker's weapon and the victim's armour by the applied amount through `equipment::wear_effect`); the c2s 0x06 flow through a hand-ticked instance (one swing per request, the interval on the server's clock, the damage path's guards, the damage list and the struck hook); the hit records (the wear's s2c 0x34/0x00 first; a miss's elemental add-on) and the 0x18 echo through the simulated engine client; the class passives of a hit taken from the skill-point counters (G-P3-73); the bodies' branches the worked examples do not reach (family types, special rank, the priest bonus, the source tests of the HP change) |
| `ro-game::death` | quick | death and revive (Phase 3 Task 26; K142, K151, R3-08): the death experience loss against the observed death (level 82, 221,315,968 = 4 % of 5,532,899,200), the guessed premium branch and exceptions, the level maximum of `InitMaxExpValue` with the awake level; a player's death (the latch, the pawn's `DeathNotify` and no death notice, the actions a dead player cannot take); the town revive (`RegeneServer` → `RespawnClient`, HP full and MP kept, the blink, the s2c 0x05 within the town point, the re-seeded movement anchor; the other revive requests and a malformed one; `Server_ClientReviveReady` in its observed place after `RespawnClient`, answered with nothing); a monster's death (one kill apply for every damage path, the reward funnel once per body life with the loot owner, the ledger until the respawn, `NPC_C.DeathNotify` and no `Destroyed` close); the town return's reasons 2 and 3 and the dead and same-tick checks; the channel change in combat; no teleport block; the PvP loyalty and the same-victim kill limit; through a hand-ticked instance and the simulated engine client |
| `ro-game::loot` | quick | drop and loot (Phase 3 Task 30; K141, K145, K146): the ported loot bodies against `fpl` §5.7 and §7 (the streams, gold mode 3 and `GetPartyCoinDrop`, the level and gold-column gates, the chance bonuses and the 1..10000 roll, one draw per live slot, the group lottery's cells, cut and 10,001 draws, the drop caps and the pending item, the record kept between slots, arrows, the special item, the rune layouts, the 12-entry list, the owner modes, the box drop type); the flow through a hand-ticked instance and the simulated engine client: the drop once at the death, lean contents and the serial at the pick-up, the box life and its restart, the owner's window, the view range, `OpenLootContainer` / `LootItem` / `ClientReceiveLoot` / `ChangeGoldClinetSend` type 3 / `DropItemSucces`, the box as a `DropBox_C` dynamic actor closed `Destroyed`, box modes and families, the channel drop switches, the chest's Exchange, and the anti-dupe cases (two looters in one tick, a refused commit, an unknown outcome, a pending handover, a box expiring mid-commit); fix round 1 of the review: a box of an empty list answered by the empty 196-bit `OpenLootContainer`, a template life held to `LootBoxLifeMs`'s range, the picked-up item's row duration and its stack with a bought one, the same entry asked twice, gold at the carry cap, a per-player list, the chest's room checked before its roll (a refused opening draws nothing) and a dead player's chest, and the drop caps' round trip with the harness's World and a second instance (own answers clear the pending item, others do not, a later channel gets the counts, no count past the cap, a report that does not reach World); the pet as an actor (Phase 4 Task 13, `pet.rs`): its channel after its owner's pawn, its entry and movement, the teleport, the loot run with the owner's pick-ups, what it leaves alone, its ends |
| `ro-game::magic` | quick | the magic engine (Phase 3 Task 25, K141): the skill legs of `GetDamage` (types 1 and 2, the six arrow-area skills), `FlySkillConsume` and `isInAttackRange` against `fsd`'s worked examples; the cast flow through a hand-ticked instance (the client's phases 1 and 3, D-11: an instant skill lands on its only request, a cast-bar skill opens and lands on the client's phase 3, the open cast's timeout, the measured cast time and its lenient bound, the anchor), the validation chain (class, points, cooldown, MP, range in metres, the ground point, a refusal charges nothing), the charge order of a landing (MP, first effect, cooldown, second effect, item, result last), potions, heals, over-time slots with their owner, the hidden stun row, area targets, the arrow ledger, a monster's cast and the trigger charges; Task 25b: the projectile leg (c2s 0x21 release judged at apply, the volley in the next tick bounded by the ledger, s2c 0x21 and one s2c 0x14 per landed arrow on the wire), the type-1 area of the `Moral` 35 strikes, the sacrifices 113 and 115, s2c 0x14 and its drawn `effect_flag`; Phase 4 T41 (`stun`): no skill under a stun or a freeze, and one that lands during a cast fails it without a charge (patch 17.0.0) |
| `ro-game::progression` | quick | experience, levels and points (Phase 3 Task 27, K139, K141, K142): the ports of the client's point formulas, the reset's class values, gates and cost, `InitMaxExpValue` and the kept gates of `RecvUserExpServer` against the specification's vectors (`fpl` §1, §3); the official session's experience per kill (4692, 11956, nothing from a Poisonous Rock); the level-up loop, the `LevelCap` setting and the death loss through a hand-ticked instance; the point requests, the experience records, the level-up sequence (Task 22's recalc, the multicasts to observers, the save), the reset's payment (the reset item before gold, the exact cost and its gold record, code 1 for a worn item with a stat requirement) and the client's RPCs through the simulated engine client |
| `ro-game::party` | quick | parties without a client (Phase 5 Task 7): invite, accept, leave, kick, promotion and end in the book, two invites at once, the 60 seconds of an absent member; World's nation and id checks, the delivery to members on other channels, the state after a full queue, a kick during a zone change, commands that never wait |
| `ro-game::party_wire` | quick | parties in an instance (Phase 5 Task 7): the roster, single frames, membership, chat lines and health as the simulated client gets them, the client's requests and their flood limit, reports to World at most every two seconds |
| `ro-game::premium` | quick | premium (Phase 4 Task 14): the state of an account's premiums and the port of `HasActivePremium`, every switch refusal and the cooldown's edge, the 108 values of the six kinds against the official shop text, the experience bonus of nine kinds at every level 0 to 100, each modifier in the instance (experience, drop, gold, battle points, sale, repair, death, weight, free resets), and through the simulated engine client the switch, the end of a premium during play, a box's gold and a GM's orders |
| `ro-game::buffs` | quick | buffs, debuffs and saved buffs (Phase 3 Task 28, K96, K141): the buff set with one entry per `BuffType` and the exact amounts each wrote, the column choice per buff type (an unknown type applies nothing), the inputs of the ported bodies the amounts reach and their exact removal, the speed fold and the freeze slot with the client's clamp, the type-4 landing (gate 8, a refused buff, a refreshed debuff), the recalc of a buffed player, the expiry with the clamp of a lowered maximum, death, the replay of saved buffs, and the records of a landing, an end (s2c 0x11 with 0x08/0x03), a 0x24 and an observer, with their round trips and malformed frames |
| `ro-game::regen` | quick | HP and MP regeneration and sitting (Phase 3 Task 29, K33, K141): the port of `HPTimeChange` against `fpl` §4.5 (standing MP +25 / +42 and the other levels, the low-mana rule, standing HP only with the flag or a proc, sitting HP 168 / 309 and MP 114 / 153 / 183, the rounding of both forms, a game master refilled, the other stances, the stream-A draws in the body's order) and its low-HP triggers; a monster's observed 5 %; the posture request (c2s 0x18/0x02), its refusals and its writer, the speed model (sitting 0), the stand-up by a move, a hit, a teleport and a death; the official sitting of 2026-12-12 tick by tick (protocol §8.6), the clamps, death, the buffed maximum and the server clock through a hand-ticked instance; the owner's s2c 0x08/0x00 and 0x08/0x01 and the observers' s2c 0x18 through the simulated engine client, with their round trips and malformed frames |
| `ro-game::magic_types` | quick | the magic types 5 to 9 and 18 without mounts and pets (Phase 3 Task 31, K138, K141): the cure (only negative entries by the skill's moral or a monster caster, a Rise-own `BuffType` kept, over-time damage removed), the dead/alive filter, the in-place skill revive of another player and of the scroll's user with its refund gate, the type-5 kinds and the transformation refused; taunt as a forced AI target, sleep as a lock entry that stops the AI and ends on a hit, players never affected; the teleport skills through the teleport path with the anchor re-seeded, the bounded forward point, no warp of a dead target, the party warps refused; stealth broken by its state's rule (a move, an attack, a type 1/2/3/7 cast, damage) and skipped by monsters and hostile targeting until detected; placed actors with their deadline, owner side, spawned-NPC id and live cap; emotes; mounts, pets and the summon refused |
| `ro-game::audit` | quick | what the engine does with a skill (`ro_game::audit`, K224): the parts by row, and the facts no pure function tells bound to a running instance (a slow and a stun on a monster, the passives) |
| `ro-game::inventory_wire` | quick | the inventory on the wire (Phase 3 Task 19): the client's inventory requests (c2s 0x30 moves, destroy, sort, refresh, the client's deletion log, the GM clear, `RobBagExpansionSlots` not served), their answers and refusals, the s2c 0x12 weight push, the c2s 0x12 report, item use and ammunition, the receive refusal, the notices of exchanges with their anti-dupe rules, the five official move answers field by field and the codecs, end to end through the instance with the simulated engine client |
| `ro-game::bags` | quick | the bags (Phase 4 Task 7; G-P3-41, G-P3-42): `ServerBagProcess` operations 0..3 through the instance's tick with the simulated engine client, each carried out (`ClinetBagProcess` with both slots, one Rearrange, the expiry of a worn bag) and refused the official way (`ServerBagProcess_Impl` `0x1457B52A0`: the texts as s2c 0x27/0x15 or nothing), the merges of K186, the swap of two bag slots (K192) and the no-split rule, what a pending exchange holds back, a bag worn again, the end of a rental, the removal of every expired item wherever it lies (K191: worn, inventory, bags; its records, stats and looks), a bag taken off with items inside, no cast item taken from a bag, the bags' weight and the 0x31 bag list (modules `tests/bags/`) |
| `ro-game::upgrade` | quick | item upgrade (Phase 4 Task 11b): the anvil (grade, refinement, refined grade, restoration, enchant), the accessories, relics and Nyra and `GetUpgradeRequiredDatas` through the instance's tick with the simulated engine client; the roll is chosen by the test, the persistence jobs are read and answered by it (nothing is told or changed before the commit); every refusal, the cooldown, the paid chance, the boosters, the premium's discount, the anvil effect for owner and observers, the captured `ShowAnvilFx` byte for byte, and the decision rule of `docs/phase-4/upgrade-parity.md` section 3 recomputed from its constants |
| `ro-game::bank` | quick | the account bank (Phase 4 Task 8): `ServerBankaIslem` and `BankaGoldIslemServer` through the instance's tick with the simulated engine client, each operation carried out after its commit (one Exchange, `SendClinetBankaIslem` or `BankaGoldIslemClinet`) and refused the official way (`docs/phase-4/re-bank.md`), the slot searches, the flags and time limits, who may use the bank and where, uses and wear kept in memory, the 0x31 bank list, an expired item (modules `tests/bank/`) |
| `ro-game::trade` | quick | player trade over the wire (Phase 4 Task 10): request, window, item and gold offers, confirmations read only after the client acknowledged every trade record, the Exchange of both sides as one job, refused requests and items, the ends by distance, death, leave and the question's time, the swap trick's records, one trade per player with three and four players (modules `tests/trade/`); the simulated engine client, the persistence jobs answered by the test, no database |
| `ro-game::item_services` | quick | the item services beside the upgrade (Phase 4 Task 11c): the item protection with its password desk, what a protected item refuses, the cross exchange, the item combine and the item recovery through the instance's tick with the simulated engine client, each carried out after its commit (modules `tests/item_services/`) |
| `ro-game::npc_spawn` | quick | the NPC arena, spawn manager, respawn and boss spawners (Phase 3 Task 18): field slots spawn `SpawnFirstDelayMs` after the start with their entry counts, placed inside the point radius (seeded, repeatable) facing the point's yaw; disabled points and groups, monsters without combat values, time bosses, towers, monuments, portals, hour-window bosses and dungeon slots never spawn; a death leaves a corpse for `DisappearTime`, then the one-sided respawn delay (fixed when `MaxRegTime` is not above `RegTime`), stamped once, a late tick releases each body once; a point without map npc spawns once and its body is removed; the respawn reset list (HP/MP, combat state, ledger, buffs, posture, AI state, new placement, new clock phases); bosses absent at start, the double draw, a random location and yaw, the upper-channel roll (11 of 101) and its full retry, dungeon bosses at once and never again; a stale NPC key after the removal; in-memory content, hand-ticked instance, no database |
| `ro-game::npc_wire` | quick | spawned NPCs on the wire (Phase 3 Task 20), through the instance's tick with the simulated engine client: a monster in view opens as the dynamic actor `BP_NPC_Base_C` with its spawn information, the fields of every captured open and its `BehaviorComponent` block; out of range it closes with `Relevancy` after the relevant timeout, back in view it reopens under the same NetGUID; no flapping at the edge; a client close is forgotten; the open budget; every dynamic kind answers the one path; the death (`hp` 0), the corpse's end (`bHidden`) and the respawn (`bHidden` false, full `hp`, a settled movement state) on the open channel; an HP change as a property update; the s2c 0x03/0x05 monster entry answers c2s 0x03/0x05 (not out of view), round trip and cut entries; the kind byte of every record (K148); the s2c 0x02/0x02 movement from the canonical unit, every `NpcMoveBroadcastIntervalMs` on the tick grid (exactly every sixth tick at 30 Hz) and one settled state at the stop or at a death mid-walk, nothing without observers and nothing recorded while unobserved, strictly increasing timestamps; a monster starting outside the viewer's candidate cells opens when it walks in, reopens at its slot after a respawn, and leaves the observer index and the grid in the tick of its removal (Task 20 fix round 1; modules `tests/npc_wire/`) |
| `ro-game::ai` | quick | the monster AI (Phase 3 Task 21): aggression from the Idle within-distance trigger only (agree turns are not aggression), a passive monster fights back, a flee reaction runs one `flee_distance` leg at the flee speed and returns, the struck interrupt reacts on the next tick, keep-or-switch arms with a pinned seed and the NPC's own stream, a striker outside `targets_consideration_radius` ignored, the damage ledger (sums, first and last hit, first-hit order, damage only) survives the death and is cleared at the respawn, one hostility test for keeping and acquiring (dead, invisible, GM mode, blinking), give-up beyond the AttackMelee beyond-distance, the three aggro-beyond-give-up rows, the slot distance measured from the spawn point and the return to the placement, `AiLeashCm` only without a give-up and a slot distance, no take by sight while returning, the full heal at home, the ranged switch, the chase step (speed × dt, stand-off, facing, height blend), the attack interval and the pack stagger, the skill wait, the Family assist, the activity gate and `ro_ai_*` metrics, no AI without players, the random phase of the first thinks (also when the first player arrives after the spawn: thinks and wanders stay spread), the give-up return that ignores strikes and heals at home, a lost-target return that reacts and does not heal, no swing without `attack_delay`, the scans with interest management on (aggro take, the gate radius to 10 cm, the ledger re-take), the think phase kept across late and skipped ticks, a wanderer whose pause is shorter than a think, the boot report of spawnable monsters without `attack_delay`, seeded repeatability, a fixed-capacity pass for idle bodies; in-memory content, hand-ticked instance at 20 Hz, no database |
| `ro-server::metrics_upkeep` | quick | the metrics recorder gives the memory of its histogram samples back although nobody reads `/metrics` (`ro_server::monitor`); `dhat` is this binary's global allocator |
| `ro-game::ai_alloc` | quick | the monster AI's pass allocates no heap block for idle bodies (Phase 3 Task 21, D-6, R-RUST-7): `dhat` is this binary's global allocator (its own binary, because the allocator covers the whole binary) and counts the blocks of 40 AI passes with monsters and no player, with a player far outside every activity range, with one inside the gate radius (every think scans, asserted), and the same with interest management on (the scans read the interest grid) |
| `ro-game::equipment` | quick | equipment (Phase 3 Task 22): the durability wear against `fsd` §8, restore and the repair price; the equip rules and slot codes; the equip, unequip and repair requests end to end through the instance with the simulated engine client (answers in the official order, the official 0x12, the stat pushes, the HP clamp, the visual to observers, the permissive switch, a refusal while an exchange waits, the repair through the UDP session at a placed NPC, its refusal without an NPC of the level, without enough gold or against gold a pending exchange holds), the c2s 0x03/0x0a answer and the codecs |
| `ro-game::recalc` | quick | the port of the client's stat recalc (Phase 3 Task 22, K141): the seven captured anchors (attack 511/649/85/1332, defence 136/184/341), the hit-rate vectors, maximum HP and MP (666/3864, 1814/3034 and with the item terms), and one hand-computed vector per branch of the body: the item-sum conditions (flag 14, weapons disabled, the bag and tool slots), the limits, the shield reduction, the left hand (bow, priest, half damage, the factor without a right hand), the halving of a row without duration, the STR-160 exception, the rogue's +82, the 16-bit cuts of attack, defence and maximum HP, the two MP paths and a class without a mana factor |
| `ro-game::gear` | quick | runes, sets, titles and the gear score in the stat recalc (Phase 4 Task 12, G-P3-65, G-P3-130): the whole rune type map (2 … 42) and every set column against their own field only, the sockets that count, the one row of a worn combination, the limits, the official Priest's 1989 / 207 / 250 / 4 from its worn items, the title bonuses, and through a hand-ticked instance the expiry of a worn rune and item, the 0x13/0x02 totals, the damage fields, the under-N % stamps and the heal of the 20 % trigger, the regeneration procs, and through the zone TCP login the entry with gear that expired offline and with damaged items |
| `ro-game::visibility` | quick | interest management inside the instance (spec 9.5, Task 14): players in range see each other and others do not, a leaving player disappears for every observer in the same apply, appears beyond the open budget wait in distance order and disappears never wait, the observer index mirrors the visible sets (proptest over moves and leaves), compute only proposes, no appear for self, the update period, the time hysteresis (no close before the relevant timeout, a return in time keeps the channel, a cap eviction does not wait), no appear before the viewer is ready and a distance-ordered flush when it is, a spawn or teleport inside one cell is seen, a reset clears the view, its lists and the observer index and tells the sinks, lists of an old view are ignored for a viewer not ready, a leave clears every pending list, timing-out subjects may exceed the cap until the timeout, the `[interest]` section shape, sinks get disappears before appears, appear and leave in one tick cancel out, refiling from the filed position, level actors with a class radius as subjects, setup validation, the visibility metrics; players on different channels (two instances) never see each other, a channel change disappears for the channel left behind (Task 28) |
| `ro-game::remote_actors` | quick | remote players and level actors on UDP (Phase 2 Task 19): an appear opens only the remote pawn (a simulated proxy, full state, no `mana`/`MaxMana`), a disappear closes it (Relevancy out of range, Destroyed on leave) and frees the channel, a reopen sends the full state again, edge walking does not churn (100 cycles), 200 appears respect the open budget, the packet window and the datagram size, changes replicate only while open at the class `NetUpdateFrequency`, a replaced or gone pawn is closed, the chat area and WorldSettings open at the join and NPCs by distance, no reference to an unexported NetGUID, the interest setup from the relevancy facts and the boot refusal of a level class without them |
| `ro-game::remote_tcp` | quick | remote players on zone TCP (Phase 2 Task 20): a c2s 0x03/0x05 for a visible player is answered with 0x03/0x05 then 0x03/0x06 from the subject's state, an invisible one is refused with one violation per id, an appear pushes no record, a blinking arrival's 0x09 set comes before its records (no tail, blinking), present players are not blinking, the 0x09 clear reaches every observer and the player, the equipment visual reaches the player and its observers only, round trip and truncations of what the player writes; a level NPC is answered once its UDP channel was opened, also out of view (placed NPCs keep their channel, R-01 #12), and a never-opened one is refused once |
| `ro-game::broadcast` | quick | the movement broadcast s2c 0x02/0x02 (Phase 2 Task 21): an accepted move reaches the observers and not the mover or players out of range, a refused move is not broadcast, a turn-only state is broadcast as a turn, the broadcast is written from the server state (no angular velocity or scale bit, the unit keeps the last velocity), every accepted state is broadcast once in order, owner timestamps only increase per mover, round trip, truncations and exact quantization |
| `ro-game::town_return` | quick | the town return and in-zone teleport (Phase 2 Task 25): c2s 0x05/0x01 lands within the RandomRadius of a town point of the player's nation at its height with s2c 0x05 selector 3 to the player and its observers, re-seeds the anchor, the official 3.0 s re-use window (s2c 0x38 reason 2 with the seconds left, derived exactly, served at 3.0 s, no violation; a same-tick double lands once), s2c 0x38 reason 1 below half the HP and Err-12 without a town point, a stale state after the teleport is not corrected back (Task 22 M-6), the interest update closes and opens, the connection stays, round trips of 0x05/0x01 and 0x38 |
| `ro-game::speed_push` | quick | the s2c 0x24 run-cap push (Phase 2 Task 23): a speed-modifier change that moves the run cap pushes the entity's 0x24 in the same apply pass, an unchanged cap and the entry push nothing, the check follows the pushed cap, a lowered cap does not refuse moves sent before it, walk/run has no wire signal, after a 0x24 the slot is neutral and a cast window ends and registered percent modifiers re-apply after it, round trip and malformed frames of 0x24 |
| `ro-game::channel_change` | quick | the channel change in the instance (Phase 2 Task 28): c2s 0x05/0x04 to an open other channel is accepted, the same or an unknown channel (also before World's first list) is refused with one Low `UnexpectedMessage` and nothing to the client, the admin `channel` GM order takes the same checks, round trip and malformed frames of 0x05/0x04; the accepted change asks World for the strict channel, a second request while it is under way asks nothing, World's refusal (full, cooldown, same) is only logged; the admin order and a GM's channel move (no cooldown) are answered with World's answer, a GM order during a transfer at once (Task 28 parts 2 and fix round 1) |
| `ro-game::gm` | quick | GM commands (Phase 2 Task 29): a GM panel call from no full GM (player, limited GM), an unserved `Server_Gm*` call included, is an `UnauthorizedGm` violation, changes nothing and logs one line per datagram; the position update is a teleport inside the zone (s2c 0x05 with the GM selector, anchor and placement epoch restart) and reaches the players that see the moved player, not those out of view; teleport and summon in the zone, a cross-zone teleport refused until Task 27; a notice reaches every player of the GM's instance (and a global one every instance); the panel's global notice end to end through the forward queue and World; a forwarded call by exact name (summon direction, go-to, position update, disconnect, unknown or differently cased names), the panel's summon on a production server; the bounds shared by both carriers (position, notice length); a disconnect queues the final save (`kicked`) and ends the player's session; the admin API and the GM panel give the same result; the development-only command refused in production; the GM mode set and multicast; round trip and malformed parameters of every served GM RPC; the authority is the same on 0x03/0x01 and 0x31 |
| `ro-game::gm_phase3` | quick | GM and admin commands of Phase 3 (Task 32): every Phase 3 GM RPC from no full GM (player, limited GM), the pawn's `GMMonsterSpawn` and the rows whose meanings are open included, is an `UnauthorizedGm` violation and changes nothing; the spawns through the spawn manager (spawned actor ids, GM bodies, `SpawnMonsterMessage`, removed after the corpse time, never respawned; refusals); the kills through the death funnel (`Client_CommandNpcKill`); the level change (points on Task 27's formulas, recalc and pushes, records, save; the cap) and the free reset; the item and gold grants as Exchanges with their economy rows (GM reasons, counterpart `Gm`), the carry cap, the timed give not served, the offline character refused ("log in first"); the class, nation and race changes resynced (0x03/0x01, 0x31/0x01, the class records) and their mapping against the 16 real `class_start` rows (K163, K165); a GM kill pays no experience and drops no box where a player's kill does; the forced damage and the inventory view answered on the GM's client, the inspection; round trip and malformed parameters of every Phase 3 GM RPC and every answer |
| `ro-game::gate` | quick | the gate use (Phase 2 Task 27): a gate in reach with the level starts the zone transfer (one request while it is under way), a click beyond the ClickDistance and a destination outside its level range are violations without an answer, an unknown GUID, an index outside the menu and a non-ASCII GUID likewise, the other nation and an unserved zone get s2c 0x38 Err-10 and Err-11, a same-zone destination teleports within the zone with selector 1 and a re-seeded anchor; the cost (Phase 3 Task 23) answers `Client_GateTeleportCostError` when it is not covered and is charged once, as a Consume, on the landing or on World's issued transfer, never on a refused one; the money functions refuse and never clamp; an all-nations gate serves both nations, an unanswered transfer is given up at the timeout, an answer for another zone is dropped; a GM's zone transfer order starts the same pending transfer and is refused for the own zone, a zone without a town point and a transfer under way; a closed zone (Phase 5 Task 5b) refuses a player's gate with Err-11 and takes a full GM and a GM's order |
| `ro-game::transfer` | quick | zone transfers in World (Phase 2 Task 27): the beacon names the destination channel (fill-first), its wire zone number and its endpoint's address, the TeleportHash is single-use, bound to the character, the session and the endpoint, and expires, a login while the old zone holds the player is refused with Teleport Wait without using the hash, the arrival waits for the old final save and loads the destination, an old final save that failed refuses the arrival, an unused hash frees its seat and the character logs in at the destination, a new selection discards the hash, World's refusals name their reason; a session lives while its account is in the game and one session lifetime after the stay ends on every path (leave, logout, new login, new selection, closed destination, crashed destination during a teleport login, unused hash); the account's own stale hash never fills a channel; `WorldTransfers` as the GM's `ZoneTransfer` (served zones, the character's instance, the instance's answer); Task 28: the strict channel change (the asked channel through to the arrival, a full channel refused without fill-first, the 30 s cooldown across the reconnect, World's own same/unknown checks), a GM's channel move (the cooldown neither checked nor started, a full channel refused), and the GM commands between two channels (summon, go-to, position update; the `channel` route's answers); the order of a GM's identity write and a zone admission's load of the same account (Phase 3 Task 32, re-review m-A: a load waits for a write in flight, a load the write overlapped is read again) |
| `ro-game::persist` | quick | persistence queue: per-character order, coalescing, retry with backoff, no stale retry, drain deadline; in-memory repository with an outage switch, paused time, no database |
| `ro-game::persist_db` | db | persistence queue on `TestDb` (commit, refused save not retried) and on an unreachable server (retried until the drain deadline) |
| `ro-game::quest_accept` | quick | taking, finishing and giving up quests (Phase 5 Tasks 9a, 9b, 11, 14): the items of an accept and of a turn-in in their one transaction, every refusal of a turn-in, requests that come twice or wait, the quest wheel, each refusal of an accept and their official order, finished quests that stay finished, the way through the quest script (refusal, no answer, no time left, a leaving player), the records and lists read back by the simulated engine client, the longest list against the bunch limit |
| `ro-game::event_npcs` | quick | an event NPC of an operator row: off and nowhere, on as an `NPC_C` with spawn information, the NPC gate by its NetGUID, its quests (Phase 5 Task 15a) |
| `ro-game::quest_kill` | quick | what a kill counts for the quests (Phase 5 Task 10): the credited players (top damager, every damager, party members alive and within 60 m of the victim, killed players and the limit of one victim), the gates of the data (zone, area, hours, time limit, wheel quests), full counters, the records on the wire, no write per kill, the `Killed` hook of the scripts |
| `ro-game::quest_log` | quick | the quest log in memory (what counts as finished, what a save carries, held and owed quests, resets) and the set of unlocked quest skills over changes of class (Phase 5 Tasks 8, 16) |
| `ro-game::save` | quick | character saves of the instance (Task 29): final save before the next admission, periodic saves spread from each join, a refused final save kept and offered again, no save of a failed join, start items loaded with the character; in-memory repositories, paused time, no database |
| `ro-game::nav` | quick | the navmesh validator and the path search on hand-made meshes (Phase 8, `ro_content::navmesh::sketch`); no database, no fixtures |
| `ro-game::ground_landing` | quick | every position the server chooses for a player stands on the ground grid of the real `L_Dorion` of client 17.0.0 (K306): town return, town revive, same-zone gate (a point without ground skipped, a gate with only such points refused), GM teleport (refused over no ground), and without ground data a town return keeps the point's height; reads the committed grids of `data/zones/2026-12-17`, no database |
| `ro-game::save_db` | db | character state on `TestDb` across a restart (new World and instance load the last committed save and the start items), waiting-process item flag cleared at load; an unlock row that cannot be read refuses the zone login (Phase 5 Task 16) |
| `ro-game::shop_db` | db | a purchase and a sale planned by the shop commit their items, their gold and their economy log rows (`EGiveItemType::NpcShop` / `EGoldLossType::NpcBuy`, `DeleteOperationNpcSelling` / `NpcSell`, the NPC as counterpart) in one transaction of the item repository on `TestDb` (Phase 3 Task 23) |
| `ro-game::loot_db` | db | the pick-up of a box entry planned by `loot::pickup` commits its item (`EGiveItemType::MonsterDrop`) or its gold (`EGoldLossType::NpcDrop`) and the economy log row with the ground as counterpart in one transaction of the item repository on `TestDb` (Phase 3 Task 30); a chest opening's two `ItemExchange` rows (the chest given with the removal's code and a negative amount, the lot received with the gain's code) in one transaction |
| `ro-game::anti_dupe_db` | db | the anti-dupe rules against PostgreSQL (Phase 3 Task 33): two instances with their own persistence writers on one pooled test database (`TestDb::pooled`, real commits): one character loaded into both and a ground item picked up in both keep every serial in one place (the conditional delete and the primary key refuse the second), and the economy log rows match every committed Exchange and gold change while a refused one writes none |
| `ro-game::parity` | db | the pre-registered parity tests of Phase 3 that run on today's recordings (Task 34; `observation-protocol.md` §8, K134, K141, K161, K167): P-LB (the 12 existing lower bounds and session A's) and the death check of P-EXP, with the production ports and the stored `npc_stat` rows and mechanic settings of `TestDb::pooled` (migrations 0035/0036); the statistics module (Pearson X² with the §8 bin rules, merging and pooling, the chi-square tail, the simulation p-value), the port-draw enumeration and P-DROP's exact model (K167: Task 36's mapping, the expected counts against the production generator within a pre-registered 5σ bound, the 12-entry cap, the refit) unit-tested on hand-computed cases (results: `docs/phase-3/parity.md`) |
| `ro-game::parity_acceptance` | parity | the pre-registered parity tests of Phase 3 that wait for a registered sample (Task 34): P-DMG, P-HIT, P-EXP per kill, P-REG, P-DROP (K167), P-GOLD and the §8.11 guard; not ignored, never skipped: each fails at its vacuum guard until its sample is recorded, so the category runs only with `-Scope parity` at the phase acceptance (`docs/phase-3/parity.md` lists what each waits for) |
| `ro-game::upgrade_parity` | parity | the pre-registered upgrade parity tests of Phase 4 (Task 11b, `docs/phase-4/upgrade-parity.md` section 8): `upgrade_parity_accepts_the_chances_of_the_table` and `upgrade_parity_equals_the_shown_chances`; not ignored, never skipped: both fail with "no official sample" until the user's observation is recorded |
| `ro-game::item_records_golden` | golden | the item records against the captures (Phase 4 Task 22; G-P3-43, G-P3-64): the five inventory moves (c2s 0x30, s2c 0x30/0x01), five unequips and five equips (c2s 0x29/0x00 and 0x29/0x01, s2c 0x29/0x03 and 0x29/0x01) of the official session 2026-12-12 (`phase3/official/combat-items.jsonl`) and D4-D's four unequips and two equips (`phase3/existing/combat-d4d-items.jsonl`), each request decoded and written back, each answer written again by the player from the values it carries and compared byte for byte (the 0x29 records with their catalog alignment holes set to zero, the one part our server writes as zero; the converter already stores them as zero); the 77 `UpdateInventoryNativeRobItemClinet` fields of the official session (`udp-rob-item.jsonl`) written again by `Player::item_robbed` and `write_rpc`, bit for bit |
| `ro-game::helper_golden` | golden | the player helper (Phase 4 Task 33): the official `ClinetGetStatus` fields and s2c 0x83 records of three sessions (`phase3/official/player-helper.jsonl`) written again byte for byte from the state they show, and the rules of its time (the daily period, the order free time, Magic Puppet, Power Up, the daily limits, what a save carries, the hours of an item) |
| `ro-game::loot_golden` | golden | the loot answers the server writes against the official session 2026-12-12 (`udp-loot.jsonl`, Phase 3 Task 30): the 38 `OpenLootContainer` (rebuilt from the box's lean contents; the captured location), the 21 `DropItemSucces` and the 18 gold pick-ups' `ChangeGoldClinetSend` (type 3), bit for bit |
| `ro-game::transfer_db` | db | a zone transfer's destination across a restart on `TestDb` (Phase 2 Task 27, spec 17): a player joined over TCP and UDP takes the gate to Lunaskar, World issues the transfer, the instance's final save at the destination goes through the Postgres writer (in the rollback database); the never-arrived client's character is selected into Lunaskar at the arrival spot by a new World; a GM teleport to a position of Lunaskar (Task 29's seam) moves the player there the same way |
| `ro-login` | quick | unit tests (tokens, selection limiter, `MorfArray` hex) |
| `ro-login::api` | quick | login API through its router: in-memory repositories, fake World, no database; its connections (`connections.rs`) over loopback sockets |
| `ro-login::tls` | quick | TLS files and a TLS listener with certificates generated at run time |
| `ro-login::characters` | quick | `/create-character` and `/select-character` through the router: in-memory repositories, creation content in memory, a fake World that checks session and owner |
| `ro-script` | quick | limits meter, error texts, the limits in a VM whose scripts could use `pcall` |
| `ro-script::sandbox` | quick | what a script can reach; nothing survives a call |
| `ro-script::limits` | quick | endless loops, memory, library calls, tick budget, the backstop of the clock |
| `ro-script::reload` | quick | loading: compile errors with line, missing, unknown and double registrations, `needs` |
| `ro-script::quests` | quick | the quest API through `QuestScripts`; the generated API files are up to date |
| `ro-script::desk` | quick | the scripts in use and their reload with real files: a broken file changes nothing and is named with its line, two reloads at once, instances that start during a reload (Phase 5 Task 12b) |
| `ro-script::all_quests` | quick | every committed script file with the server's own compiler, for both builds (727 and 853 quests): each registered once, each accept and turn-in handed over (Phase 5 Task 12b) |
| `ro-login::api_db` | db | `/login` with auto-register, `/create-character` (account nation, unique name) and the worn items of `/characters` (Phase 3 Task 22, G-P1-30) against the test database (`TestDb`) |
| `ro-server` | quick | unit tests |
| `ro-server::bin/ro-server` | quick | unit tests of the binary |
| `ro-server::config` | quick | the committed `config/*.toml`; keys moved by K116 refused by name |
| `ro-server::dotenv` | quick | `.env` handling on temporary files |
| `ro-server::network` | quick | the game-server rows (K116): boot checks, what is built from the rows, admin command arguments; no database |
| `ro-server::config_channels` | quick | channel rows (Phase 2 Task 17): colliding wire zone numbers, duplicate ports and gaps refused; `[[channel_capacity]]` parsing and its check against the rows; no database |
| `ro-server::zones_boot` | quick | the Phase 2 zones at boot (Task 24): the development game-server rows open ten endpoints (Dorion 1 and 2, Lunaskar, Protean, Death Valley, Haddar, Hagard, Narungard, Arden Valley, Narun Tower), one instance per channel row with its zone's default level, NMT_Welcome level and 0x35 of the zone row and channel; a zone without default level or level actors stops the boot; in-memory content, no database |
| `ro-server::logging` | quick | log output to a temporary directory |
| `ro-server::logging_errors` | quick | logging error paths |
| `ro-server::logging_packet_cap` | quick | the side services' packet-logging libraries stay at `info` at trace level |
| `ro-server::wire_dump` | quick | the development wire log's writer (Task 41): throttle, time-stamped lines, suppressed and dropped reports, switch off by default and refused in production, its own daily file |
| `ro-server::replay_guard` | quick | spec section 17 Phase 1 anti-goal (R-PROTO-9): no byte-array, binary-string or hex-string literal over 16 bytes and no path into `tests/golden` or `captures` in `crates/*/src` (outside `generated/`); the allow-list names each accepted literal with its reason (Phase 1 Task 40) |
| `ro-server::dev_commands` | quick | the development correction command (Task 37): `dev_send_position` only in development with a loopback admin API and refused in production at call time, argument parsing with unknown and not-offered candidates refused, the path through World to the character's instance and its answer, one `admin:` audit line per call |
| `ro-server::admin_commands` | quick | the GM commands of the admin API (Phase 2 Task 29): only on a loopback admin API, the development-only ones (`summon`, `speed_limit_override`) only in development, strict argument parsing, `authority` sets an `AuthorityTypes` value for the account's next login; `kick`, `summon` and `players` through World to the character's instance (played by the test), the development route refused at call time in production, the GM panel's forwarded calls carried out by name (an unknown name refused, a position update of a player in another zone sent to the zone transfer), one `admin:` audit line per call with its arguments |
| `ro-server::quest_scripts` | quick | the admin command `reloadlua`: its answers, a broken file named with its line, two callers at once (Phase 5 Task 12b) |
| `ro-server::all_quests` | heavy | `TestDb`, a template clone (K130) of the whole real import with the spawns, the drop lists and the decided quest rows: each of the 727 quests from the accept to a second refusal, with the committed scripts; every offered quest can be finished or is named with its decision; the table `docs/phase-5/quest-coverage.md` (Phase 5 Task 19) |
| `ro-server::all_quests_17` | heavy | the same for client build 2026-12-17: the import of its snapshot with the migrations of `migrations/build-2026-12-17/content` (zone levels, Hexcaller's row), each of its 853 quests with the scripts of `scripts/lua/quests-2026-12-17`; every offered quest can be finished or is named with its decision; every row of `docs/phase-5/quest-coverage-17.csv` (written by `tools/quest-scripts/coverage.py`) has the zone, state and script the server's content gives (Phase 5 Task 19) |
| `ro-server::quest_scripts_real` | heavy | `TestDb`, a template clone (K130) of the real snapshot import of the quest tables: the committed scripts register every quest of the catalog exactly once (Phase 5 Task 12b) |
| `ro-server::boot` | db | boots the server against a `TestDb` |
| `ro-server::wiring` | db | the Phase 1 wiring: boot order, ports, World behind login, side services and admin, the shutdown path and its drain |
| `ro-codegen` | quick | unit tests |
| `ro-codegen::bin/ro-codegen` | quick | unit tests of the binary |
| `ro-codegen::check`, `::cli`, `::enum_links`, `::facts`, `::gen_snapshot`, `::generated_code`, `::http`, `::identifiers`, `::implementation_matrix`, `::layering`, `::layout_holes`, `::legacy_enums`, `::legacy_tcp`, `::legacy_udp`, `::load`, `::packet`, `::phase`, `::provenance`, `::rep_codec`, `::rpc_client_name`, `::schema`, `::secrets`, `::socketio`, `::tcp_layout`, `::validate` | quick | catalog loading, generation and legacy import on synthetic input and the committed catalog; their ignored tests are `full` |
| `ro-codegen::diff` | quick | the difference of two builds of a small made-up catalog |
| `ro-pcap` | quick | unit tests |
| `ro-pcap::bin/ro-pcap` | quick | unit tests of the binary |
| `ro-pcap::guard` | quick | input path guard |
| `ro-pcap::convert` | golden | pcap to fixture conversion (pcap fixtures) |
| `ro-pcap::udp_convert` | golden | the committed UDP fixtures `udp-packets.jsonl` / `udp-bunches.jsonl` against the generated packet codecs, and the capture guard |
| `ro-pcap::gate_text_convert` | golden | `ro-pcap convert-gate-text` (Phase 2 gate level text): a built zone TCP stream (nonce frame, an encrypted gate level refusal with a retransmitted segment, another 0x27/0x15 line) yields exactly the refusal with its levels and the frame of its first byte, the side writer replaces only its own tables, too few records are refused; `full`: official session 2 reproduces the committed `tcp-gate-text` fixture |
| `ro-pcap::combat_convert` | golden | `ro-pcap convert-combat` (Phase 3 Task 15a, T4-G1): a built zone TCP stream (own character record, spawn list, two kills, a record in a compression envelope) converts into the kill fixtures (the monster's own spawn entry only, the records in capture order, the attacker's actor id, the character id and the name of a message about the attacker replaced in place, every other record byte for byte, client records without a catalog layout kept raw); a raw record that holds the own name, character id or actor id is a leak, a record without a rule or about another actor is refused, a name the sanitizer cannot replace is refused, a raw client record that holds the actor id of a unit of the stream that is no monster is refused, too few records and another capture are refused, malformed input is never a panic; a kill's monster movement state is kept as captured and any other actor's state refuses the kill (Phase 3 Task 20) |
| `ro-pcap::combat_sit_convert` | golden | `ro-pcap convert-combat` with a manifest of sits (Phase 3 Task 29): a built zone TCP stream (own character record, the c2s 0x18/0x02 sit, its s2c 0x18 echo with flag 2, two s2c 0x08 ticks) converts with the sitter's actor id replaced by its placeholder and the character id of the 0x08 records replaced, the values kept and the `fixtures.toml` tables of a sit written; a sit naming another player or without its echo is refused and nothing is written |
| `ro-pcap::tcp_walk` | golden | `ro-pcap walk-tcp` (Phase 3 Task 15a, T4-G5): a built zone TCP stream (the client's plain 0x79, the nonce frame, the login pair, then records) gives the counts and frame ranges per opcode and sub-opcode, the spawn list entries per unit type, the record names with their fields, a character id as its order of appearance, an open record with its position and length; the cipher starts after the nonce frame (catalog `tcp.cipher.start`): the client's record before it is counted as 0x79 `login_push`; deny by default (K125): no text of a record reaches the report (a record that names a player, a chat line: character counts only; only a monster's ASCII name in a spawn list is printed), the raw bytes of an undecodable record are printed only for the opcodes whose catalog records hold no text (not 0x41, 0x82, 0x27) and only up to the length of the longest of those records, and a connection that begins with a nonce frame but does not log in as a zone connection is counted by first byte only |
| `ro-pcap::combat_fixtures` | golden | The committed combat fixtures of `ro-pcap convert-combat` (Phase 3 Task 15a): the fixtures of the 12 kills of offline §1.6 (`tests/golden/2026-12-04/phase3/existing/`) hold the record counts per kill, the facts of offline §1.3 and a placeholder attacker; the movement fixture of Phase 3 Task 20 (`manifest-s3moves.toml`) holds per kill the kill's attack event and six of the monster's own movement states, none of a player; the item fixtures of Phase 4 Task 22 (`phase3/official/combat-items`, `phase3/existing/combat-d4d-items`) hold item requests each followed by its answer (0x30, 0x29/0x00, 0x29/0x01), catalog records that encode back to their bytes, every item serial 0 or a placeholder, every 0x29 alignment hole zero (the official server's leftover memory is not stored, R-SEC-1); `full`: the official captures reproduce the fixtures byte for byte |
| `ro-pcap::opens_convert` | golden | The committed opens fixture of `ro-pcap convert-opens` (Phase 3 Task 17): 237 opens, the counts per class, every box owner's name a placeholder; refusals of a missing capture or a zero limit; `full`: the official session 2026-12-12 reproduces the fixture byte for byte |
| `ro-pcap::death_convert` | golden | The committed death fixtures of `ro-pcap convert-death` (Phase 3 Task 26): the official session's 37 fields and the 2026-12-06 captures' 17 (14 `ClinetNativeDeatNotice`, 3 `DeathNotify`), the counts per RPC and the tables, both names of every death notice a fixed-form placeholder (28 names, 25 distinct, as the table counts); refusals of a missing capture, a zero limit or a bad build label; `full`: the captures reproduce both fixtures byte for byte into a copy of each `fixtures.toml` (its other tables kept), one sample too many refused with nothing written |
| `ro-pcap::name_placeholders` | golden | Every name placeholder of the committed fixtures has the fixed name form `n`, `x`…, number (Phase 3 Task 26 fix round 3, review S-1; K125): the player and clan names the TCP layouts name in `tcp-frames.jsonl`, the chat `PlayerName`s of `sio-chat.jsonl`, the loot box owners of `phase3/official/udp-opens.jsonl`, the death notice names of `phase3/existing/udp-death.jsonl`, and that `phase3/*/udp-progression.jsonl` (Task 27) and `phase3/official/udp-loot.jsonl` (Task 30) carry no name at all; the UDP fixtures' names are checked at the walk's positions by the `full` test of `ro-pcap::udp_convert` |
| `ro-pcap::reproduction` | golden | The committed fixtures of the converters without a test binary of their own (follow-up of the `fixtures.toml` fixed-point fix): the inputs the tests list are the ones the fixtures name (the UDP session captures of the main `fixtures.toml`, the chat records and wire log of `sio-chat.jsonl`, the capture of `udp-teleport`, `phase3/official` `udp-loot` and `udp-rob-item`, both `udp-progression`); `full`: `convert` (the main `fixtures.toml`, `tcp-frames`, `nmt`, `udp-packets`, `udp-bunches`), `convert-teleport`, `convert-sio-chat`, `convert-loot`, `convert-rob-item` (Phase 4 Task 22) and `convert-progression` (both directories) reproduce their fixtures and the copied `fixtures.toml` byte for byte; a missing input fails by name. **The http fixture is frozen** (`http.jsonl` and the `[http]` tables): its inputs were lost on 2026-12-08 (the prototype's login cache is empty, `logs/server_gm.log` was overwritten), no reproduction is possible, and a new capture would replace it (G-P3-142) |
| `ro-pcap::tcp_inventory` | golden | The zone TCP inventory of the official captures (Phase 3 Task 15a): the committed `tcp-inventory.toml` (what `walk-tcp` counts in the 14 streams of offline §2: record totals, every count line of the listed record families with its frame range, the s2c 0x18 records by flag, the spawn list entries by unit type; counts and frame numbers only) is whole and holds 304 numbers; the reader of the walker's report (zone streams only) and the renderer of the file; `full`: a walk of the captures gives exactly these numbers, in both directions (no count line of a listed family more or less), and renders the committed file byte for byte from its first stream on (with `RO_PCAP_WRITE_INVENTORY=<path>` the test writes that rendering: the file's generator) |
| `ro-pcap::zone_walk_phase3` | golden | `ro-pcap walk-zone` of Phase 3 Task 15a (T4-G2 to T4-G4): a capture without zone UDP or cut short is walked without a panic; `full`: the gold and loot RPC parameters and frames of the 2026-12-10 session (offline §1.2), the archetype of every actor channel close per session (the `Relevancy` closes of `BP_NPC_Base_C`, none `Destroyed`, a name for each `Destroyed` close), and the four sessions of the D6B capture walked whole across capture interfaces (no open without an archetype name) |
| `ro-pcap::fixture` | golden | the committed fixtures `tests/golden/2026-12-04/fixtures.toml` (the Phase 2 `udp-teleport` and `sio-chat` with their sanitization tables included) and the zlib vectors |
| `ro-import` | quick | unit tests |
| `ro-import::bin/ro-import` | quick | unit tests of the binary |
| `ro-import::extract`, `::mapping`, `::read`, `::snapshot` | quick | extractors, mapping parser, readers and snapshots on the committed `tests/fixtures/` |
| `ro-import::check_mappings` | quick | `check-mappings` on temporary mapping directories, no database |
| `ro-import::quest_asset` | quick | extractor `quest_asset` on hand-written records through the real 14d mappings, no database |
| `ro-import::title_bonus_effect` | quick | extractor `title_bonus_effect` on hand-written lines through the real 14e mapping, no database |
| `ro-import::pak_data_asset` | quick | extractor `pak_data_asset` on hand-written records through fixture mappings, no database |
| `ro-import::build_diff` | quick | `ro-import diff` over two small made-up snapshots, no database |
| `ro-build-diff` | quick | unit tests (names in source lines) |
| `ro-build-diff::bin/ro-build-diff` | quick | unit tests of the binary |
| `ro-build-diff::report` | quick | the whole patch report over a small made-up repository, no database |
| `ro-import::upgrade_mappings` | quick | the mappings of the upgrade tables (Phase 4 Task 11a) on records cut out of the client assets, no database |
| `ro-import::pak_datatable` | quick | extractor `pak_datatable` on hand-written records (value shapes, array mode, dropped list, refusals), no database |
| `ro-import::replicated_actor` | quick | `level_actor` parts `replicated_actor` (group 14j) and `anvil` (Phase 4 Task 26) on hand-written level lines through the real mapping: attached-root composition, rotation normalisation, the class rules and every refusal (pitch/roll, uneven scale, socket or absolute attachment, attach cycle, missing `SSid`, `WorldSettings` with a root, non-boolean `bReplicates`), no database |
| `ro-import::group_14<x>` (pattern `/^ro-import::group_14[a-z]$/`) | heavy | one Task 14 table group: migration + import of the real snapshot `data/builds/2026-12-04`, parity and sample rows |
| `ro-import::group_upgrade` | heavy | the upgrade tables (Phase 4 Task 11a): migrations + import of the real snapshot `data/builds/2026-12-04`, parity, sample rows and the seeded rows |
| `ro-import::group_cash_shop` | heavy | the product tables of the cash shop (Phase 4 Task 25): the rows of migration content/0054 against `data/cash-shop/products.json` and the items and premiums of the real snapshot |
| `ro-skill-matrix` | quick | the claim check of a skill text, the review files, the order of the states (K224) |
| `ro-skill-matrix::matrix` | heavy | `TestDb`, a template clone (K130) of the whole real snapshot import plus the spawn seed and the drop copy: the committed pages of the skill matrix are current, and every skill has its row (K224) |
| `ro-import::group_14j` | heavy | (matched by the `group_14<x>` pattern) Phase 1 Task 22 Dorion seed (K106): `map_replicated_actor` imported from the real level export (492 rows; L_Dorion inventory and NPC ids against the capture, positions against the world map POIs) and the `npc_stat` seed of content migration 0014; `map_anvil` (Phase 4 Task 26): the one anvil, against the export's class chains and the capture's name |
| `ro-import::import_run` | db | `TestDb` |
| `ro-import::registry` | db | `TestDb` |
| `ro-import::report` | db | `TestDb` |
| `ro-import::sync` | db | `TestDb` |
| `ro-import::quest_map` | db | `TestDb`: the registry step of `content.quest_map` in import runs |
| `ro-import::game_server_seed` | db | `TestDb`: the development game-server rows of `ro-import import` (K116), never over an existing row; `game-server-rows` files into an empty table or with `--replace` |
| `ro-import::drop_copy` | heavy | `TestDb` and the real snapshot `data/builds/2026-12-04`: `copy-drops` and `drop-coverage` (task 14e-copy, K79), with the K172 placeholder seed (slot `drop_rate` 5,000, chest `chance_basis_points` 5,000, monster group weights filling 10,000 cells; `monster_drop_slot.md` 2d); the chance file of the lists' build, lists of two builds or of a build without a file refused (Phase 5 Task 1c) |
| `ro-import::level_spawner` | heavy | `TestDb` and the real snapshot `data/builds/2026-12-04`: the seed command `level-spawner` of the 14h spawn and event tables (task 14h-seed, K78) |
| `ro-ramtables` | quick | unit tests |
| `ro-ramtables::bin/ro-ramtables` | quick | unit tests of the binary |
| `ro-ramtables::anchors`, `::cli`, `::compare`, `::extract`, `::minidump`, `::objects`, `::output`, `::pages` | quick | minidump parsing on synthetic dumps |
| `ro-gamedb` | quick | unit tests (page key and IV, record format, `CREATE TABLE` columns) |
| `ro-gamedb::bin/ro-gamedb` | quick | unit tests of the binary |
| `ro-gamedb::export` | quick | the page cipher against the reference and the export of a synthetic enciphered database (K265); `full`: the client's file with the key from `.env` |

Ignored tests (`full`, 9 on 2026-12-09): `ro-codegen::generated_code`
`synthetic_catalog_of_2677_enums_compiles` (long); `ro-codegen::legacy_tcp` `full_counts`,
`rerunning_the_import_reproduces_the_committed_catalog` (reads the prototype) and
`committed_tcp_files_carry_no_observed_values_and_take_the_renames`; `ro-codegen::legacy_udp`
`full::full_counts` and `full::rerunning_the_import_reproduces_the_committed_catalog` (reads the
prototype); `ro-pcap::udp_convert` `no_identity_decoded_by_the_walk_survives_in_the_udp_fixtures`
(reads the prototype's `data/`); `ro-protocol::rep_roundtrip` `captured_open_tapes_roundtrip_bit_exact`
(reads the prototype's `data/pcap-tape-walk.jsonl` and `data/pcap-actor-opens-walk.jsonl`);
`ro-import::group_14i` `every_level_actor_part_reads_the_same_in_a_shared_pass_on_the_real_level_file`
(long, the real level file).

The prototype checkout these tests read is `RO_LEGACY_ROOT` (environment), by default
`C:/riseonlinepoc` (Phase 1 Task 40, G-P8-04); `ci.ps1` / `ci.sh` check that it exists before `full`
runs. The two rerun tests compare every record and key of the rerun with the committed catalog
(only the K85/K112 keys `decision`, `decision_reason`, `phase`, `impl` and the owning-phase note of
`source` are skipped); every other difference must be an entry of the committed list
`tools/ro-codegen/tests/fixtures/legacy/hand-edits.txt` (`<file> | <record path> | <key> | <commit>`,
each commit described in its header). An unlisted difference fails, and so does a listed edit that no
longer differs. After a traced hand edit of an imported catalog file, take the new entries from
`<target>/tmp/hand-edits.<tcp|udp|udp-build>.actual.txt`, which the tests write. The hand-written files
of `catalog/udp` are listed in `tools/ro-codegen/tests/legacy_udp/full.rs` (`HAND_WRITTEN`).

**The chat wire log.** `ro-pcap::reproduction` also reads this server's development wire log of
2026-12-10 (`wire.log.2026-12-10`, the input of `sio-chat.jsonl`) from `RO_WIRE_LOG_DIR`
(environment; empty counts as unset), by default `.superpowers/inputs/wire/` of the main checkout.
A worktree finds that directory through its `.git` file (the test) or `git rev-parse
--git-common-dir` (the scripts). Before `full`, `ci.ps1` / `ci.sh` check that the file exists, the
same way as `RO_LEGACY_ROOT`, and export `RO_WIRE_LOG_DIR` so the test reads the directory they
checked; so every `full` run needs this one file.

- **Why there.** It is a byte-identical copy (sha256 checked) of `logs/wire.log.2026-12-10`, kept
  outside `logs/`. That directory is the development server's live log directory
  (`config/development.toml`: `wire_dump = true`, `max_files = 7`): at every server start and every
  daily rollover its appender deletes the oldest `wire.log*` files beyond the limit, so the original
  will be gone after a few days of development runs.
- **Never prune it.** `.superpowers/inputs/` is git-ignored and no tool manages it. Never delete,
  move or rename the file and never point a log appender at the directory: without it the chat
  fixture can no longer be reproduced (as happened to the http fixture, G-P3-142), and `full` stops.

## affected

`affected` selects the tests of the affected crates with a filterset (`--workspace -E 'package(=…)'`), not `-p`,
so it reuses the workspace build instead of re-resolving features. It diffs against `-Base`/`--base` (default `phase-3-combat`): the committed changes
(`git diff --name-only <base>...HEAD`) plus staged, unstaged and untracked files. Each changed path
maps to crates and categories; the scripts print the mapping of every path.

| Changed path | Runs |
|---|---|
| `crates/<pkg>/…`, `tools/<pkg>/…` | `quick`/`db`/`golden` for `<pkg>` and every workspace crate that depends on it, transitively (normal, dev and build dependencies, from `cargo metadata`) |
| `crates/ro-protocol/…`, `crates/ro-db/…`, `tools/ro-codegen/…`, `tools/ro-import/…` | additionally `codegen` (generated code, sqlx offline data, `check-mappings`) |
| a directory under `crates/` or `tools/` that is not a workspace package | `all` |
| `catalog/…` | `codegen` + `golden` (whole workspace) + crates `ro-codegen`, `ro-net-ue` (their tests read the catalog) |
| `migrations/…` | `db` (whole workspace) + crate `ro-db` |
| `.sqlx/…` | `codegen` + crates `ro-db`, `ro-import` and `ro-content` (the crates with `query!` macros) |
| `docs/data/mapping/…` | `codegen` (`check-mappings`) + crate `ro-import` (mapping parser and DB import tests) |
| `docs/protocol/…` | `codegen` (generated documents) |
| `tests/golden/…` | `golden` (whole workspace) |
| `config/…` | crate `ro-server` |
| `tools/ro-uexport/…` | `uexport` (`ci.ps1`; in `ci.sh` an unknown path, so `all`) |
| `data/builds/…` | `codegen` (`check-mappings --build` reads the snapshot manifest) + crate `ro-import` |
| `.config/nextest.toml` | nothing extra: the crate of a new test binary is affected anyway, and the category guard runs with its tests |
| `deny.toml` | `deny` |
| root `Cargo.toml` | by table, against the file at the merge base (below): changed `[workspace.dependencies]` entries select the crates whose manifest uses one of those keys; a `[workspace]` `members`/`exclude` change selects nothing extra; any other changed table (`[profile.*]`, `[workspace.lints.*]`, `[workspace.package]`, `resolver`, `[patch.*]`, …) selects `all` |
| `Cargo.lock` | the crates whose resolved dependency closure contains a lock entry that is new or changed against the merge base (below); a changed lock header (`version = …`) selects `all` |
| `rust-toolchain.toml`, `clippy.toml`, `.cargo/…`, `.config/…` | `all` |
| `scripts/ci.ps1`, `scripts/ci.sh`, `scripts/tests/test_ci_affected.py` | `all`; with `-NoDependents` / `--no-dependents` only `ciscripts` (K315) |
| other `docs/…`, `graphify-out/…`, `.claude/…`, `release/…`, `scripts/lua/…`, `scripts/build.*`, `scripts/start.*`, root `*.md`, `.gitignore`, `.gitattributes`, `.env.example` | nothing beyond fmt and clippy |
| anything else | `all` (fail safe) |

fmt and clippy always run for the whole workspace. The category guard runs whenever `affected`
runs tests. A docs-only change therefore runs fmt and clippy only. `heavy` is never selected by
`affected` (K109); a path that maps to `all` runs it, as `all` does.

**Manifest changes.** A new dependency used to send every task through the whole workspace
(about 900 tests, 20–25 minutes). The root `Cargo.toml` and `Cargo.lock` are therefore compared
with their version at the merge base of `-Base` and `HEAD` (the side `git diff <base>...HEAD`
compares with) instead of being treated as one opaque path:

- `Cargo.toml` is split into its tables (whole-line comments and blank lines ignored). In
  `[workspace.dependencies]` (and `[workspace.dependencies.<key>]` tables) the changed keys are
  collected: added, removed or changed entries. A crate is selected when its manifest has a
  dependency with one of those keys (normal, dev or build; the key is the `rename`, else the
  package name, from `cargo metadata`), plus its reverse dependencies as usual. A crate that starts
  using a new workspace dependency has changed its own `Cargo.toml` too, so it is selected by its
  path as well. A change of only `members`/`exclude` in `[workspace]` selects nothing extra: the
  files of an added member map on their own, and a removed member's directory is an unknown
  directory (`all`). Every other changed table or key selects `all`: profiles, lints, the
  workspace package fields, the resolver, patches, and anything the simple table reader does not
  understand (fail safe).
- `Cargo.lock` is read as its `[[package]]` entries. An entry is changed when it is new or its text
  differs (version, checksum or dependency list). A workspace crate is selected when its dependency
  closure in the new lock (itself included) reaches a changed entry. A dependency bump therefore
  selects exactly the crates that compile the bumped package; a removed package always shows up as
  a changed dependency list of an entry that referenced it.
- Without the file at the merge base (added or removed), the change selects `all`.

The scripts print the reason with the path, for example
`Cargo.toml -> crates: ro-server (workspace dependencies changed: foo)`.

**Changed crates only (K315).** `-NoDependents` (`ci.ps1`) / `--no-dependents` (`ci.sh`) drops the
reverse dependencies: `affected` then tests only the crates its changed paths map to (the first
row of the table, the crates the other rows name, the crates a manifest change selects). Every
phase round touches `ro-protocol`, `ro-db` or `ro-content`, whose reverse dependencies are nearly
the whole workspace, so without the switch a round tested every crate (70–90 minutes on the shared
runner). The rest of the mapping is unchanged: the wide categories (`migrations/` → `db`,
`catalog/` → `codegen` + `golden`, …), the `all` fail safe for unknown paths and fmt and clippy for
the whole workspace. A change of the CI scripts or of their tests runs `ciscripts` instead of
`all`. The dependents are still compiled: clippy runs with `--workspace --all-targets`, and the
round jobs of the test queue run an all-targets `cargo check` before CI. What breaks in a
dependent's tests is caught by the full run of the phase close (`all`, `heavy`, `full`, `deny`,
`uexport`, K314). The scripts print `affected crates (changed only, no reverse dependencies): …`
in this mode and `affected crates (with reverse dependencies): …` without it.

**Dry run.** `ci.ps1 -Scope affected -DryRun` / `ci.sh --scope affected --dry-run` prints the
mapping of every changed path and one line `dry run: workspace=<all|no> wide categories=<…>
crates=<…>`, then stops: nothing is built or tested (it runs only `git` and `cargo metadata`).
Through the test queue: `tq-submit.ps1 -Worktree <wt> -Name <task>-plan -Command "& '.\scripts\ci.ps1' -Scope affected -DryRun"`.

`ci.sh affected` needs `python3` (or `python`) to read `cargo metadata`.

## sqlx offline data

Fixed-text SQL is compiled with `sqlx::query!` / `query_as!` (R-DATA-3, K81). The macros never
connect to a database in CI: `ci.ps1` / `ci.sh` set `SQLX_OFFLINE=true` and the macros read the
committed `.sqlx/` folder. After a change to any `query!` text or to a migration, regenerate it and
commit `.sqlx/` with the change:

```text
tq-submit.ps1 -Worktree <worktree> -Name <task>-sqlx -Command "& '.\scripts\sqlx-prepare.ps1'"
```

The helper `scripts/sqlx-prepare.ps1` (Windows PowerShell; there is no Linux equivalent yet) runs in
a worktree, through the test queue:

1. reads `RO_TEST_DB_URL` from the `.env` in the root of the checkout it belongs to; a worktree has
   none (`.env` is git-ignored), so then the `.env` of the main checkout is used (the folder that
   holds git's common directory). The URL is never printed; it reaches the tools only as
   `DATABASE_URL` inside the job's process;
2. drops the scratch databases `rizeonline_sqlx_prepare_<pid>` of earlier runs whose process is gone
   (listed with `psql`; without `psql` it warns and does not sweep), then creates its own
   `rizeonline_sqlx_prepare_<pid>` on that server, so two prepare jobs do not collide;
3. applies the migrations the way `ro-db`'s `migrate_all` does: the schemas `content` and `game`,
   then `migrations/content` with `search_path` `content` and `migrations/game` with `search_path`
   `game`, each tracked in its own `_sqlx_migrations` table. sqlx-cli runs them with the same pinned
   sqlx migrator; building `ro-db` for this is not possible, because compiling its `query!` macros
   needs the very offline data being generated. `crates/ro-db/src/migrate.rs` and the script must be
   kept in step;
4. runs `cargo sqlx prepare --workspace -- --all-targets --all-features`;
5. drops its scratch database, also after a failure.

It needs sqlx-cli 0.9.1 (`cargo install sqlx-cli --version =0.9.1 --locked --no-default-features
--features postgres,rustls`).

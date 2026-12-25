#!/usr/bin/env python3
"""Deletes the quest progress of every player, once, when the server moves to another client build.

User decision K242 (1). An operator's step, never part of a migration, an import or a start.

Usage: python tools/quest-reset/reset.py --build 2026-12-17 --backup C:/backups/before-17.dump

Needs `psql` and `pg_restore` (PATH, --pg-bin, or the newest one under C:/Program Files/PostgreSQL)
and the database address in RO_DB_URL (environment, else the file .env of the repository).

Deleted: every row of game.quest_progress (accepted quests, counters, finished marks, waits),
game.character_quest_reset and game.account_quest_reset (the days of the daily reset), and the
wheel's rows of game.player_event_timing (`data_type` 1).
Kept: items, coins, experience, titles, opened quest skills (game.character_skill_quest), dungeon
entries and the collection race.

It refuses, and changes nothing, when
  * --backup is no custom-format dump of this database, or holds other row counts than it;
  * the content is of the target build already (a second run would delete new progress), of a later
    one, or of none;
  * anything else is connected to the database: a running server would write its players back;
  * a finished quest still owes its player experience or battle points;
  * the operator does not type the target build once more.
Exit code 0 = done, 1 = refused, 2 = could not run.
"""

from __future__ import annotations

import argparse
import os
import pathlib
import re
import shutil
import subprocess
import sys
import urllib.parse

ROOT = pathlib.Path(__file__).resolve().parents[2]
WINDOWS_POSTGRES = pathlib.Path("C:/Program Files/PostgreSQL")
BUILD = re.compile(r"\d{4}-\d{2}-\d{2}")
# `ro_db::repo::quest_txn` writes the quest wheel's record with this `data_type`.
WHEEL = 1
# Table -> the rows that go.
TABLES = {
    "quest_progress": "true",
    "character_quest_reset": "true",
    "account_quest_reset": "true",
    "player_event_timing": f"data_type = {WHEEL}",
}
OTHERS = (
    "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() "
    "AND pid <> pg_backend_pid() AND backend_type = 'client backend'"
)
OWED = "FROM game.quest_progress WHERE owed_experience > 0 OR owed_battle_points > 0"


class Refused(Exception):
    """A condition is not met; nothing was changed."""


class Broken(Exception):
    """The step could not run."""


def database_settings(url: str) -> dict[str, str]:
    """The address as libpq variables: on a command line every process of the machine could read it."""
    parts = urllib.parse.urlsplit(url)
    name = parts.path.lstrip("/")
    if parts.scheme not in ("postgres", "postgresql") or not parts.hostname or not name:
        raise Broken("RO_DB_URL is no address of a PostgreSQL database (value not shown)")
    settings = {"PGHOST": parts.hostname, "PGPORT": str(parts.port or 5432), "PGDATABASE": urllib.parse.unquote(name)}
    if parts.username:
        settings["PGUSER"] = urllib.parse.unquote(parts.username)
    if parts.password:
        settings["PGPASSWORD"] = urllib.parse.unquote(parts.password)
    for key, values in urllib.parse.parse_qs(parts.query).items():
        if key == "sslmode":
            settings["PGSSLMODE"] = values[-1]
    return settings


def database_url(environment: dict[str, str], file: pathlib.Path) -> str:
    if environment.get("RO_DB_URL"):
        return environment["RO_DB_URL"]
    for line in file.read_text(encoding="utf-8").splitlines() if file.is_file() else []:
        name, _, value = line.partition("=")
        if name.strip() == "RO_DB_URL" and value.strip():
            return value.strip().strip("\"'")
    raise Broken("RO_DB_URL is not set")


def find_tool(name: str, folder: pathlib.Path | None) -> str:
    if folder:
        found = shutil.which(name, path=str(folder))
    else:
        found = shutil.which(name)
        versions = sorted(WINDOWS_POSTGRES.glob("*/bin"), key=lambda p: int(re.sub(r"\D", "", p.parent.name) or 0))
        for version in reversed(versions) if not found else []:
            found = found or shutil.which(name, path=str(version))
    if not found:
        raise Broken(f"{name} was not found; name its folder with --pg-bin")
    return found


class Postgres:
    """The two PostgreSQL programs, with the address in their environment only."""

    def __init__(self, settings: dict[str, str], folder: pathlib.Path | None):
        self.database = settings["PGDATABASE"]
        self.environment = os.environ | settings
        self.psql = find_tool("psql", folder)
        self.restore = find_tool("pg_restore", folder)

    def _run(self, command: list[str], text: str | None = None) -> str:
        done = subprocess.run(command, input=text, env=self.environment, capture_output=True, encoding="utf-8")
        if done.returncode != 0:
            raise Broken(done.stderr.strip() or f"{pathlib.Path(command[0]).name} failed")
        return done.stdout

    def query(self, sql: str) -> list[str]:
        """The rows of `sql`, fields separated by `|`."""
        return self._run([self.psql, "-X", "-q", "-A", "-t", "-v", "ON_ERROR_STOP=1", "-f", "-"], sql).splitlines()

    def backup_list(self, file: pathlib.Path) -> str:
        return self._run([self.restore, "--list", str(file)])

    def backup_rows(self, file: pathlib.Path, table: str) -> list[str]:
        """The stored rows of a table of the schema `game`, as COPY writes them."""
        text = self._run([self.restore, "--data-only", "--schema=game", f"--table={table}", "-f", "-", str(file)])
        rows, inside = [], False
        for line in text.split("\n"):
            if inside and line == "\\.":
                return rows
            if inside:
                rows.append(line)
            inside = inside or line.startswith(f"COPY game.{table} ")
        raise Refused(f"the backup holds no data of game.{table}")


def check_backup(postgres, file: pathlib.Path, counts: dict[str, int]):
    if not file.is_file():
        raise Refused(f"no backup at {file}")
    with file.open("rb") as dump:
        if dump.read(5) != b"PGDMP":
            raise Refused(f"{file} is no custom-format dump: make it with pg_dump --format=custom")
    named = re.search(r"^;\s+dbname: (.+)$", postgres.backup_list(file), re.MULTILINE)
    if not named or named[1].strip() != postgres.database:
        raise Refused("the backup is of another database")
    for table, count in counts.items():
        stored = len(postgres.backup_rows(file, table))
        if stored != count:
            raise Refused(f"game.{table}: {count} rows in the database, {stored} in the backup; make a new backup")


def check_build(present: str | None, target: str):
    if present is None:
        raise Refused("the database holds no content, so its build is not known")
    if present == target:
        raise Refused(f"the content is of build {target} already: the progress there is belongs to it")
    if present > target:
        raise Refused(f"the content is of build {present}, later than {target}")


def statements(counts: dict[str, int], present: str) -> str:
    """One transaction. It checks everything again under the lock, so nothing can slip in between."""
    names = ", ".join(f"game.{table}" for table in TABLES)
    same = "\n".join(
        f"    IF (SELECT count(*) FROM game.{table}) <> {count} THEN RAISE EXCEPTION 'game.{table} has changed since the check'; END IF;"
        for table, count in counts.items()
    )
    deletes = "\n".join(f"DELETE FROM game.{table} WHERE {which};" for table, which in TABLES.items())
    return f"""\\set ON_ERROR_STOP on
BEGIN;
SET LOCAL lock_timeout = '5s';
LOCK TABLE {names} IN ACCESS EXCLUSIVE MODE;
DO $check$
BEGIN
    IF ({OTHERS}) > 0 THEN RAISE EXCEPTION 'something else is connected to the database'; END IF;
    IF (SELECT client_build FROM content.build_info) IS DISTINCT FROM '{present}' THEN RAISE EXCEPTION 'the content has changed since the check'; END IF;
    IF EXISTS (SELECT 1 {OWED}) THEN RAISE EXCEPTION 'a quest still owes its player something'; END IF;
{same}
END
$check$;
{deletes}
COMMIT;
"""


def reset(postgres, target: str, backup: pathlib.Path, ask) -> dict[str, int]:
    """Checks, asks and deletes; the rows deleted per table."""
    if not BUILD.fullmatch(target):
        raise Refused(f"{target} is no client build (like 2026-12-17)")
    build = postgres.query("SELECT client_build FROM content.build_info;")
    present = build[0] if build else None
    check_build(present, target)
    if not BUILD.fullmatch(present):
        raise Refused("the build of the content is not readable")
    others = int(postgres.query(OTHERS + ";")[0])
    if others:
        raise Refused(f"{others} other connections to the database: stop the server and every tool first")
    owing = postgres.query(f"SELECT DISTINCT character_id {OWED} ORDER BY character_id;")
    if owing:
        raise Refused(
            "finished quests still owe experience or battle points to the characters "
            + ", ".join(owing)
            + ": they get it when they enter the old build once more"
        )
    counts = {table: int(postgres.query(f"SELECT count(*) FROM game.{table};")[0]) for table in TABLES}
    going = {table: int(postgres.query(f"SELECT count(*) FROM game.{table} WHERE {which};")[0]) for table, which in TABLES.items()}
    check_backup(postgres, backup, counts)
    print(f"Database {postgres.database}, build {present} -> {target}. Backup checked: {backup}")
    for table, count in going.items():
        print(f"  game.{table}: {count} of {counts[table]} rows will be deleted")
    if ask(f"Type the target build to delete them for every player ({target}): ").strip() != target:
        raise Refused("not confirmed")
    postgres.query(statements(counts, present))
    left = {table: int(postgres.query(f"SELECT count(*) FROM game.{table} WHERE {which};")[0]) for table, which in TABLES.items()}
    if any(left.values()):
        raise Broken(f"rows are left after the reset: {left}")
    return going


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--build", required=True, help="the client build the server moves to")
    parser.add_argument("--backup", type=pathlib.Path, required=True, help="a dump made with pg_dump --format=custom")
    parser.add_argument("--pg-bin", type=pathlib.Path, help="folder of psql and pg_restore")
    options = parser.parse_args(arguments)
    try:
        settings = database_settings(database_url(dict(os.environ), ROOT / ".env"))
        deleted = reset(Postgres(settings, options.pg_bin), options.build, options.backup, input)
    except EOFError:
        print("REFUSED: nobody confirmed. Nothing was changed.", file=sys.stderr)
        return 1
    except Refused as reason:
        print(f"REFUSED: {reason}. Nothing was changed.", file=sys.stderr)
        return 1
    except Broken as reason:
        print(f"FAILED: {reason}", file=sys.stderr)
        return 2
    print("Done: " + ", ".join(f"{count} rows of game.{table}" for table, count in deleted.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())

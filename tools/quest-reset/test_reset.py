"""Tests of the quest reset: python -m unittest discover tools/quest-reset

A stand-in answers for the database. The SQL itself has to be run once on a test database.
"""

from __future__ import annotations

import contextlib
import io
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import reset  # noqa: E402

TARGET = "2026-12-17"


class Database:
    database = "game_test"

    def __init__(self):
        self.build = ["2026-12-04"]
        self.others = 0
        self.owing: list[str] = []
        self.rows = {"quest_progress": 3, "character_quest_reset": 2, "account_quest_reset": 1, "player_event_timing": 4}
        self.wheel = 2
        self.saved = dict(self.rows)
        self.saved_database = "game_test"
        self.scripts: list[str] = []

    def query(self, sql: str) -> list[str]:
        if "BEGIN;" in sql:
            self.scripts.append(sql)
            self.rows = {table: 0 for table in self.rows} | {"player_event_timing": self.rows["player_event_timing"] - self.wheel}
            self.wheel = 0
            return []
        if "build_info" in sql:
            return self.build
        if "pg_stat_activity" in sql:
            return [str(self.others)]
        if "DISTINCT character_id" in sql:
            return self.owing
        table = next(name for name in self.rows if f"game.{name}" in sql)
        return [str(self.wheel if "data_type" in sql else self.rows[table])]

    def backup_list(self, file):
        return f";\n; Archive created at 2026-12-22\n;     dbname: {self.saved_database}\n;\n"

    def backup_rows(self, file, table):
        return ["row"] * self.saved[table]


class Reset(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.backup = pathlib.Path(folder.name) / "before.dump"
        self.backup.write_bytes(b"PGDMP\x01\x10")
        self.db = Database()

    def run_reset(self, target: str = TARGET, answer: str = TARGET) -> dict[str, int]:
        with contextlib.redirect_stdout(io.StringIO()):
            return reset.reset(self.db, target, self.backup, lambda _: answer)

    def refused(self, reason: str, **arguments):
        with self.assertRaisesRegex(reset.Refused, reason):
            self.run_reset(**arguments)
        self.assertEqual(self.db.scripts, [], "nothing was changed")

    def test_everything_of_the_quests_goes_in_one_transaction(self):
        deleted = self.run_reset()
        self.assertEqual(deleted["quest_progress"], 3)
        self.assertEqual(deleted["player_event_timing"], 2, "only the wheel's rows")
        [script] = self.db.scripts
        self.assertEqual((script.count("BEGIN;"), script.count("COMMIT;")), (1, 1))
        self.assertLess(script.index("LOCK TABLE"), script.index("pg_stat_activity"))
        self.assertLess(script.index("$check$;"), script.index("DELETE FROM"))
        lines = [line for line in script.splitlines() if line.startswith("DELETE")]
        self.assertEqual(lines, [
            "DELETE FROM game.quest_progress WHERE true;",
            "DELETE FROM game.character_quest_reset WHERE true;",
            "DELETE FROM game.account_quest_reset WHERE true;",
            "DELETE FROM game.player_event_timing WHERE data_type = 1;",
        ])  # fmt: skip

    def test_without_a_fitting_backup_nothing_happens(self):
        self.db.saved["quest_progress"] = 2
        self.refused("3 rows in the database, 2 in the backup")
        self.db.saved["quest_progress"] = 3
        self.db.saved_database = "other"
        self.refused("of another database")
        self.db.saved_database = "game_test"
        self.backup.write_bytes(b"-- PostgreSQL database dump")
        self.refused("no custom-format dump")
        self.backup.unlink()
        self.refused("no backup at")

    def test_the_target_build_must_be_the_next_one(self):
        self.refused("no client build", target="17.0.0")
        self.refused("no client build", target="2026-12-17'; --")
        self.db.build = [TARGET]
        self.refused("already")
        self.db.build = ["2027-01-20"]
        self.refused("later than")
        self.db.build = []
        self.refused("no content")

    def test_a_running_server_owed_rewards_and_a_missing_word_stop_it(self):
        self.db.others = 5
        self.refused("5 other connections")
        self.db.others = 0
        self.db.owing = ["7", "12"]
        self.refused("characters 7, 12")
        self.db.owing = []
        for answer in ("", "yes", "2026-12-04"):
            self.refused("not confirmed", answer=answer)

    def test_a_second_run_after_the_import_is_refused(self):
        self.run_reset()
        self.db.build = [TARGET]
        self.db.rows["quest_progress"] = self.db.saved["quest_progress"] = 9
        with self.assertRaisesRegex(reset.Refused, "already"):
            self.run_reset()
        self.assertEqual(self.db.rows["quest_progress"], 9)

    def test_the_address_goes_into_variables_and_never_into_a_message(self):
        settings = reset.database_settings("postgres://me:s%40cret@dbhost:6000/game?sslmode=require")
        self.assertEqual(settings, {
            "PGHOST": "dbhost", "PGPORT": "6000", "PGDATABASE": "game", "PGUSER": "me", "PGPASSWORD": "s@cret",
            "PGSSLMODE": "require",
        })  # fmt: skip
        with self.assertRaises(reset.Broken) as problem:
            reset.database_settings("mysql://me:s3cret@db/game")
        self.assertNotIn("s3cret", str(problem.exception))
        file = self.backup.with_name(".env")
        file.write_text('OTHER=1\nRO_DB_URL="postgres://a/b"\n', encoding="utf-8")
        self.assertEqual(reset.database_url({}, file), "postgres://a/b")
        self.assertEqual(reset.database_url({"RO_DB_URL": "x"}, file), "x")
        with self.assertRaises(reset.Broken):
            reset.database_url({}, file.with_name("none"))

    def test_the_rows_of_the_dump_are_counted(self):
        postgres = reset.Postgres.__new__(reset.Postgres)
        postgres.restore = "pg_restore"
        text = "SET x;\nCOPY game.quest_progress (character_id, quest_id) FROM stdin;\n1\t2\n1\t3\n\\.\n\nSELECT 1;\n"
        with mock.patch.object(reset.Postgres, "_run", return_value=text):
            self.assertEqual(postgres.backup_rows(self.backup, "quest_progress"), ["1\t2", "1\t3"])
            with self.assertRaisesRegex(reset.Refused, "no data of game.account_quest_reset"):
                postgres.backup_rows(self.backup, "account_quest_reset")

    def test_the_command_reports_and_returns_a_code(self):
        def run(result) -> tuple[int, str]:
            output = io.StringIO()
            with (
                mock.patch.dict("os.environ", {"RO_DB_URL": "postgres://u:hidden@h/d"}),
                mock.patch.object(reset, "Postgres"),
                mock.patch.object(reset, "reset", side_effect=result),
                contextlib.redirect_stdout(output),
                contextlib.redirect_stderr(output),
            ):
                return reset.main(["--build", TARGET, "--backup", str(self.backup)]), output.getvalue()

        self.assertEqual(run([{"quest_progress": 3}]), (0, "Done: 3 rows of game.quest_progress\n"))
        for problem, code in ((reset.Refused("x"), 1), (EOFError(), 1), (reset.Broken("x"), 2)):
            found, output = run(problem)
            self.assertEqual(found, code)
            self.assertNotIn("hidden", output)


if __name__ == "__main__":
    unittest.main()

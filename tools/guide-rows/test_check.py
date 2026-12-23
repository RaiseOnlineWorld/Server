#!/usr/bin/env python3
"""Tests of check.py: python tools/guide-rows/test_check.py"""

import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402

GUIDE = "riserehberi"


def found(name: str, text: str) -> list[int]:
    """The lines check 4 names in a file."""
    return [int(entry.split(":")[1]) for entry in check.findings(name, text, {})[0]]


class CodeValues(unittest.TestCase):
    def test_an_item_id_beside_a_comment_that_cites_the_guide_is_found(self) -> None:
        self.assertEqual(found("a.rs", f"// {GUIDE}: drop list\nconst A: i32 = 508_150_103;\n"), [2])
        self.assertEqual(found("a.sql", f"-- the player guide\nINSERT INTO t VALUES (508150103);\n"), [2])
        self.assertEqual(found("a.toml", f"# fan site\nitem = 508150103\n"), [2])

    def test_a_constant_that_cites_the_guide_marks_every_place_that_names_it(self) -> None:
        text = "\n".join(
            [
                f'const SOURCE: &str = "{GUIDE}: 80 and more";',
                *["//"] * 20,
                "Event {",
                "    level: Some(80),",
                "    rewards: &[",
                "        508_150_103,",
                "    ],",
                "    source: SOURCE,",
                "}",
            ]
        )
        self.assertEqual(found("a.rs", text), [23, 25])
        # The text of a long constant stands on the line below its name.
        self.assertEqual(found("a.rs", text.replace("= ", "=\n    ", 1)), [24, 26])

    def test_numbers_in_texts_and_comments_and_far_away_are_no_values(self) -> None:
        far = "\n" * (check.NEAR + 1)
        self.assertEqual(found("a.rs", f'// {GUIDE}:19461\nlet a = "508150103"; // 508150103\n'), [])
        self.assertEqual(found("a.sql", f"-- {GUIDE}\nSELECT 'it''s 508150103'; -- 80\n"), [])
        self.assertEqual(found("a.toml", f"note = \"{GUIDE} shows 120\"\nname = '508150103'\n"), [])
        self.assertEqual(found("a.rs", f"// {GUIDE}{far}const A: i32 = 508_150_103;\n"), [])
        self.assertEqual(found("a.rs", f"// {GUIDE}\nlet a = 7;\nlet b = x86_64(1);\n"), [])

    def test_a_file_without_a_citation_is_clean(self) -> None:
        self.assertEqual(found("a.rs", "// the client\nconst A: i32 = 508_150_103;\n"), [])

    def test_a_reviewed_citation_is_allowed_in_its_own_file_only(self) -> None:
        for name, text, _ in check.REVIEWED:
            line = f"({508150103}, 20, '{text}')\n"
            self.assertEqual(found(name, line), [], name)
            self.assertEqual(found("migrations/other.sql", line), [1], name)

    def test_every_reviewed_place_still_exists(self) -> None:
        for name, text, reason in check.REVIEWED:
            self.assertIn(text, (HERE.parents[1] / name).read_text(encoding="utf-8"), name)
            self.assertTrue(reason)


class Rows(unittest.TestCase):
    def test_the_older_checks_still_find_their_rows(self) -> None:
        marks = {"drops.csv:2": ("Chest Of Tests", "150000")}
        folder = "docs/research/web/"
        for name, text in [
            (folder + "a.csv", "Chest,1,RR-dungeons\n"),
            (folder + "a.csv", "Chest,1,GUIDE\n"),
            ("data/a.json", f'{{"source": "https://{GUIDE}.com/page"}}\n'),
            (folder + "a.md", "| Chest Of Tests | 150,000 |\n"),
        ]:
            self.assertEqual(len(check.findings(name, text, marks)[0]), 1, (name, text))
        self.assertEqual(check.findings("docs/a.md", f"compared with {GUIDE}\n", marks)[0], [])

    def test_the_command_fails_on_a_tracked_value_and_passes_without_it(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            root = pathlib.Path(folder)
            code = root / "a.rs"
            run = lambda *args: subprocess.run(args, cwd=root, capture_output=True, encoding="utf-8")
            code.write_text(f"// {GUIDE}\nconst A: i32 = 508_150_103;\n", encoding="utf-8")
            self.assertEqual(run("git", "init", "-q").returncode, 0)
            self.assertEqual(run("git", "add", "a.rs").returncode, 0)
            wrong = run(sys.executable, str(HERE / "check.py"))
            self.assertEqual((wrong.returncode, "a.rs:2" in wrong.stdout), (1, True), wrong)
            code.write_text(f"// compared with {GUIDE}\n", encoding="utf-8")
            clean = run(sys.executable, str(HERE / "check.py"))
            self.assertEqual((clean.returncode, "1 citations" in clean.stdout), (0, True), clean)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Tests of zendecode.py: python -m unittest discover -s tools/ro-uexport -p 'test_*.py'

No client file, no retoc or repak and no real key: the key below is made up, and the trees are written here.
"""

import io
import json
import pathlib
import sys
import tempfile
import unittest
from contextlib import redirect_stderr

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import zendecode as zd  # noqa: E402

FAKE_KEY = "0x" + "5a" * 32
LEGACY = zd.LEGACY_MAGIC + b"\xf7\xff\xff\xff"
ZEN = b"\x00\x00\x00\x00\x72\x41\x01\x00"


def write(path: pathlib.Path, data: bytes = b"") -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


class Config(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.paks = self.root / "Paks"
        self.paks.mkdir()
        self.retoc = self.root / "retoc.exe"
        self.repak = self.root / "repak.exe"
        write(self.retoc)
        write(self.repak)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def env(self, **overrides: str) -> dict:
        base = {zd.AES_KEY: FAKE_KEY, zd.PAKS_DIR: str(self.paks), zd.RETOC: str(self.retoc), zd.REPAK: str(self.repak)}
        base.update(overrides)
        return base

    def test_dotenv_lines_comments_export_and_quotes(self) -> None:
        parsed = zd.parse_dotenv(["# comment", "", "A=1", "export B = two ", 'C="three"', "D='4'", "=x", "novalue"])
        self.assertEqual(parsed, {"A": "1", "B": "two", "C": "three", "D": "4"})

    def test_the_environment_wins_over_the_dotenv_file(self) -> None:
        sub = self.root / "repo" / "tools"
        sub.mkdir(parents=True)
        (self.root / "repo" / ".env").write_text(f"{zd.PAKS_DIR}=elsewhere\n{zd.AES_KEY}={FAKE_KEY}\n", encoding="utf-8")
        env = self.env()
        del env[zd.AES_KEY]
        config = zd.load_config(env, sub)
        self.assertEqual(config[zd.PAKS_DIR], str(self.paks))
        self.assertEqual(config[zd.AES_KEY], FAKE_KEY)

    def test_a_missing_variable_is_named(self) -> None:
        env = self.env()
        del env[zd.RETOC]
        with self.assertRaisesRegex(zd.ConfigError, zd.RETOC):
            zd.load_config(env, self.root)

    def test_a_malformed_key_is_refused_without_showing_it(self) -> None:
        bad = "0x" + "5a" * 31
        with self.assertRaises(zd.ConfigError) as caught:
            zd.load_config(self.env(**{zd.AES_KEY: bad}), self.root)
        self.assertIn(zd.AES_KEY, str(caught.exception))
        self.assertNotIn("5a5a", str(caught.exception))

    def test_a_missing_pak_directory_is_refused(self) -> None:
        with self.assertRaisesRegex(zd.ConfigError, zd.PAKS_DIR):
            zd.load_config(self.env(**{zd.PAKS_DIR: str(self.root / "nope")}), self.root)


class Retoc(unittest.TestCase):
    def test_the_key_is_scrubbed_in_any_case_and_with_or_without_0x(self) -> None:
        text = f"bad key {FAKE_KEY} / {FAKE_KEY[2:].upper()}"
        scrubbed = zd.scrub(text, FAKE_KEY)
        self.assertNotIn("5a5a", scrubbed.lower())
        self.assertEqual(scrubbed.count(zd.REDACTED), 2)

    def test_the_extracted_totals_are_read_from_the_last_line(self) -> None:
        self.assertEqual(zd.extracted_count("noise\nExtracted 14166 (0 failed) legacy assets to x\n"), (14166, 0))
        self.assertEqual(zd.extracted_count("Extracted 1 (0 failed)\nExtracted 7 (2 failed)"), (7, 2))
        self.assertIsNone(zd.extracted_count("Failed to parse ContainerHeader"))

    def test_the_command_is_an_argument_list_with_the_filter(self) -> None:
        config = {zd.RETOC: "retoc.exe", zd.AES_KEY: FAKE_KEY, zd.PAKS_DIR: "Paks", zd.REPAK: "repak.exe"}
        command = zd.retoc_command(config, "Content/MMO/", pathlib.Path("w/legacy_P.pak"))
        self.assertEqual(command[:2], ["retoc.exe", "-a"])
        self.assertEqual(command[3:7], ["to-legacy", "-f", "Content/MMO/", "Paks"])


class Mirror(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.extracted = self.root / "extracted"
        base = self.extracted / zd.PROJECT / "Content" / "MMO"
        write(base / "Blueprints" / "A.uasset", LEGACY)
        write(base / "Blueprints" / "A.uexp", b"uexp")
        write(base / "Blueprints" / "B.uasset", LEGACY)
        write(base / "Blueprints" / "B.uexp", b"uexp")
        write(base / "Blueprints" / "B.ubulk", b"bulk")
        write(base / "Chat" / "C.uasset", ZEN)
        self.out = self.root / "zendecoded"

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_every_package_is_copied_below_the_project_folder_with_its_side_files(self) -> None:
        zd.prepare_out(self.out)
        counts = zd.mirror(zd.project_root(self.extracted), self.out)
        self.assertEqual((counts["uassets"], counts["uexp"], counts["ubulk"]), (3, 2, 1))
        self.assertEqual(counts["notLegacyMagic"], ["Content/MMO/Chat/C.uasset"])
        self.assertEqual(counts["withoutUexp"], ["Content/MMO/Chat/C.uasset"])
        self.assertEqual((self.out / "Content/MMO/Blueprints/B.ubulk").read_bytes(), b"bulk")
        self.assertEqual((self.out / "Content/MMO/Blueprints/A.uexp").read_bytes(), b"uexp")

    def test_an_unrelated_output_directory_is_never_deleted(self) -> None:
        write(self.out / "keep.txt", b"x")
        with self.assertRaises(SystemExit):
            zd.prepare_out(self.out)
        self.assertTrue((self.out / "keep.txt").is_file())

    def test_an_earlier_output_is_replaced(self) -> None:
        write(self.out / zd.REPORT, b"{}")
        write(self.out / "Content/Old.uasset", LEGACY)
        zd.prepare_out(self.out)
        self.assertEqual(list(self.out.iterdir()), [])

    def test_missing_packages_are_those_under_the_filter_that_the_mirror_lacks(self) -> None:
        expected = [
            "RiseOnline/Content/MMO/Blueprints/A.uasset",
            "RiseOnline/Content/MMO/Blueprints/A.uexp",
            "RiseOnline/Content/MMO/Blueprints/Gone.uasset",
            "RiseOnline/Content/Maps/L.umap",
            "RiseOnline/Content/Other/X.uasset",
        ]
        missing = zd.missing_packages(expected, "Content/MMO/", ["Content/MMO/blueprints/a.uasset"])
        self.assertEqual(missing, ["RiseOnline/Content/MMO/Blueprints/Gone.uasset"])

    def test_skip_convert_mirrors_an_existing_work_directory_and_writes_the_report(self) -> None:
        listing = self.root / "filelist.txt"
        listing.write_text("RiseOnline/Content/MMO/Blueprints/A.uasset\nRiseOnline/Content/MMO/Gone.uasset\n", encoding="utf-8")
        with redirect_stderr(io.StringIO()):
            code = zd.main(["--skip-convert", "--workdir", str(self.root), "--out", str(self.out), "--expected", str(listing)])
        self.assertEqual(code, 0)
        report = json.loads((self.out / zd.REPORT).read_text(encoding="utf-8"))
        self.assertEqual(report["uassets"], 3)
        self.assertEqual(report["missing"], ["RiseOnline/Content/MMO/Gone.uasset"])
        self.assertTrue((self.root / "extracted").is_dir(), "--skip-convert must not delete the work directory")


if __name__ == "__main__":
    unittest.main()

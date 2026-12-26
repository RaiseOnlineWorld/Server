#!/usr/bin/env python3
"""Tests of check.py: python3 tools/release-navmesh/test_check.py

Hand-made folders in a temporary directory, plus the committed export of 2026-12-17 when it lies in the
checkout (its absence is a failure, not a skip: the export is committed, docs/tools/level-data-17.0.0.md).
"""

from __future__ import annotations

import hashlib
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parent.parent
sys.path.insert(0, str(HERE))

import check  # noqa: E402

BUILD = "2026-12-17"


def write_json(path: pathlib.Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")


class Folders:
    """A zones folder whose levels A and B have a navmesh and C has none, and a navmesh folder for A and B."""

    def __init__(self, root: pathlib.Path) -> None:
        self.zones = root / "zones"
        self.navmesh = root / "navmesh"
        write_json(
            self.zones / check.MANIFEST,
            {"levels": [
                {"level": "/Game/Maps/A", "navmeshTiles": 4},
                {"level": "/Game/Maps/B", "navmeshTiles": 1},
                {"level": "/Game/Maps/C", "file": "C.rozh", "navmeshTiles": 0},
                {"level": "/Game/Maps/D", "file": None, "reason": "no landscape and no navmesh"},
            ]},
        )
        self.files = {"/Game/Maps/A": ("A/L_A.ronm", b"RONM-a"), "/Game/Maps/B": ("L_B.ronm", b"RONM-bb")}
        for name, data in self.files.values():
            path = self.navmesh / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        self.manifest = {
            "format": "ronm",
            "version": 1,
            "build": BUILD,
            "totalBytes": 13,
            "levels": [
                {"level": level, "file": name, "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
                for level, (name, data) in self.files.items()
            ] + [{"level": "/Game/Maps/C", "file": None, "reason": "no navmesh"}],
        }
        self.save()

    def save(self) -> None:
        write_json(self.navmesh / check.MANIFEST, self.manifest)

    def run(self, allow_missing: bool = False) -> str:
        return check.check(BUILD, self.zones, self.navmesh, allow_missing)


class Check(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.f = Folders(pathlib.Path(self.tmp.name))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def fault(self, text: str, allow_missing: bool = False) -> None:
        with self.assertRaises(check.Fault) as caught:
            self.f.run(allow_missing)
        self.assertIn(text, str(caught.exception))

    def test_a_complete_folder_is_packed(self) -> None:
        self.assertEqual(self.f.run(), "2 levels, 13 bytes")
        self.assertEqual(self.f.run(allow_missing=True), "2 levels, 13 bytes", "a folder present is checked")

    def test_a_missing_folder_fails_while_levels_have_a_navmesh(self) -> None:
        for path in sorted(self.f.navmesh.rglob("*"), reverse=True):
            path.unlink() if path.is_file() else path.rmdir()
        self.f.navmesh.rmdir()
        self.fault("2 levels of")
        self.fault("--without-navmesh")
        self.assertEqual(self.f.run(allow_missing=True), "missing")

    def test_no_folder_is_needed_when_no_level_has_a_navmesh(self) -> None:
        write_json(self.f.zones / check.MANIFEST, {"levels": [{"level": "/Game/Maps/C", "navmeshTiles": 0}]})
        empty = pathlib.Path(self.tmp.name) / "nothing"
        self.assertEqual(check.check(BUILD, self.f.zones, empty, False), "none")

    def test_a_level_with_ground_data_must_say_its_tiles(self) -> None:
        write_json(self.f.zones / check.MANIFEST, {"levels": [{"level": "/Game/Maps/C", "file": "C.rozh"}]})
        self.fault("without a number navmeshTiles")

    def test_a_folder_without_its_manifest_fails(self) -> None:
        (self.f.navmesh / check.MANIFEST).unlink()
        self.fault("does not exist", allow_missing=True)

    def test_a_missing_or_changed_file_fails(self) -> None:
        (self.f.navmesh / "L_B.ronm").write_bytes(b"RONM-bX")
        self.fault("SHA-256")
        (self.f.navmesh / "L_B.ronm").write_bytes(b"RONM-b")
        self.fault("6 bytes")
        (self.f.navmesh / "L_B.ronm").unlink()
        self.fault("cannot be read")

    def test_the_levels_must_be_those_of_the_ground_heights(self) -> None:
        self.f.manifest["levels"] = self.f.manifest["levels"][:1] + self.f.manifest["levels"][2:]
        self.f.manifest["totalBytes"] = 6
        self.f.save()
        (self.f.navmesh / "L_B.ronm").unlink()
        self.fault("lacking ['/Game/Maps/B']")

    def test_a_file_the_manifest_does_not_name_fails(self) -> None:
        (self.f.navmesh / "A" / "old.ronm").write_bytes(b"x")
        self.fault("does not name")

    def test_another_build_format_or_total_fails(self) -> None:
        for key, value, text in [
            ("build", "2026-12-04", "is of build"),
            ("version", 2, "version 2"),
            ("format", "rozh", "'rozh'"),
            ("totalBytes", 12, "12 bytes in all"),
        ]:
            kept = self.f.manifest[key]
            self.f.manifest[key] = value
            self.f.save()
            self.fault(text)
            self.f.manifest[key] = kept
        self.f.save()
        self.assertEqual(self.f.run(), "2 levels, 13 bytes", "vacuum guard: restored, it passes")

    def test_a_file_outside_the_folder_fails(self) -> None:
        for name in ["../L_A.ronm", "/L_A.ronm", "A\\L_A.ronm"]:
            self.f.manifest["levels"][0]["file"] = name
            self.f.save()
            self.fault("outside the folder")

    def test_the_command_prints_the_line_or_the_reason(self) -> None:
        args = [sys.executable, str(HERE / "check.py"), "--build", BUILD, "--zones", str(self.f.zones)]
        ok = subprocess.run(args + ["--navmesh", str(self.f.navmesh)], capture_output=True, text=True)
        self.assertEqual((ok.returncode, ok.stdout, ok.stderr), (0, "2 levels, 13 bytes\n", ""))
        bad = subprocess.run(args + ["--navmesh", str(self.f.navmesh / "no")], capture_output=True, text=True)
        self.assertEqual((bad.returncode, bad.stdout), (1, ""))
        self.assertTrue(bad.stderr.startswith("navmesh: "), bad.stderr)


class CommittedExport(unittest.TestCase):
    def test_the_export_of_2026_12_17_is_packed_whole(self) -> None:
        line = check.check(BUILD, REPO / "data/zones" / BUILD, REPO / "data/navmesh" / BUILD, False)
        self.assertEqual(line, "34 levels, 59651982 bytes")


if __name__ == "__main__":
    unittest.main()

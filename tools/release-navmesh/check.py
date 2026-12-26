#!/usr/bin/env python3
"""Checks the navigation meshes a release packs (P9-287; docs/tools/deployment.md, "Building a release").

    check.py --build <build> --zones <dir> --navmesh <dir> [--allow-missing]

The ground heights' manifest (`data/zones/<build>/manifest.json`) says which levels have a navmesh in the
client (`navmeshTiles` above 0). The navmesh folder (`data/navmesh/<build>/`, written by `ro-uexport navmesh`,
docs/tools/ro-uexport.md section 11) must then hold exactly those levels, each file as its own manifest names
it (size and SHA-256), and nothing else. A folder that is missing while levels have a navmesh fails, unless
`--allow-missing` is given: the release then carries none and says so.

Prints one line on success, the value of `NAVMESH=` in the release's RELEASE file:
`<levels> levels, <bytes> bytes`, `none` (no level has a navmesh) or `missing` (allowed). On a fault it
prints the reason to stderr and exits with 1. Reads only; never writes.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import sys

MANIFEST = "manifest.json"
# The format and version the server's reader takes (ro_content::navmesh::manifest, file::VERSION).
FORMAT = "ronm"
VERSION = 1


class Fault(Exception):
    """Why the release may not be built."""


def read_json(path: pathlib.Path) -> dict:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except FileNotFoundError:
        raise Fault(f"{path} does not exist") from None
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise Fault(f"{path} cannot be read: {error}") from None
    if not isinstance(value, dict) or not isinstance(value.get("levels"), list):
        raise Fault(f"{path} has no list of levels")
    return value


def expected_levels(zones: pathlib.Path) -> set[str]:
    """The levels the ground heights' manifest says have a navmesh."""
    levels = set()
    for entry in read_json(zones / MANIFEST)["levels"]:
        if isinstance(entry, dict) and "file" in entry and entry["file"] is None:
            # A level with no ground data at all: no landscape and no navmesh (its `reason`).
            continue
        tiles = entry.get("navmeshTiles") if isinstance(entry, dict) else None
        if not isinstance(tiles, int) or isinstance(tiles, bool):
            raise Fault(f"{zones / MANIFEST}: a level without a number navmeshTiles: {entry!r}")
        if tiles > 0:
            level = entry.get("level")
            if not isinstance(level, str) or not level:
                raise Fault(f"{zones / MANIFEST}: a level with tiles has no name: {entry!r}")
            levels.add(level)
    return levels


def inside(folder: pathlib.Path, name: object) -> pathlib.Path:
    """The file `name` of a manifest, which must be a relative path inside `folder`."""
    if not isinstance(name, str) or not name:
        raise Fault(f"{folder / MANIFEST}: a file name that is no text: {name!r}")
    relative = pathlib.PurePosixPath(name)
    if relative.is_absolute() or ".." in relative.parts or "\\" in name:
        raise Fault(f"{folder / MANIFEST}: the file {name!r} lies outside the folder")
    return folder.joinpath(*relative.parts)


def check(build: str, zones: pathlib.Path, navmesh: pathlib.Path, allow_missing: bool) -> str:
    """The line to print (module documentation); raises Fault."""
    expected = expected_levels(zones)
    if not navmesh.exists():
        if not expected:
            return "none"
        if allow_missing:
            return "missing"
        raise Fault(
            f"{navmesh} does not exist, but {len(expected)} levels of {zones / MANIFEST} have a navmesh: run "
            f"`ro-uexport navmesh --build {build}` (docs/tools/ro-uexport.md section 11), or build the release "
            "with --without-navmesh"
        )
    if not navmesh.is_dir():
        raise Fault(f"{navmesh} is no folder")
    manifest = read_json(navmesh / MANIFEST)
    if manifest.get("format") != FORMAT or manifest.get("version") != VERSION:
        raise Fault(
            f"{navmesh / MANIFEST} is format {manifest.get('format')!r} version {manifest.get('version')!r}, "
            f"not {FORMAT} version {VERSION}"
        )
    if manifest.get("build") != build:
        raise Fault(f"{navmesh / MANIFEST} is of build {manifest.get('build')!r}, the release is of {build}")

    found: set[str] = set()
    named = {navmesh / MANIFEST}
    total = 0
    for entry in manifest["levels"]:
        if not isinstance(entry, dict) or not isinstance(entry.get("level"), str):
            raise Fault(f"{navmesh / MANIFEST}: a level without a name: {entry!r}")
        level = entry["level"]
        if entry.get("file") is None:
            continue
        if level in found:
            raise Fault(f"{navmesh / MANIFEST}: {level} is listed twice")
        found.add(level)
        path = inside(navmesh, entry["file"])
        try:
            data = path.read_bytes()
        except OSError as error:
            raise Fault(f"{path} (level {level}) cannot be read: {error}") from None
        if len(data) != entry.get("bytes"):
            raise Fault(f"{path} has {len(data)} bytes, its manifest says {entry.get('bytes')!r}")
        if hashlib.sha256(data).hexdigest() != entry.get("sha256"):
            raise Fault(f"{path} is not the file its manifest names (SHA-256)")
        named.add(path)
        total += len(data)
    if manifest.get("totalBytes") != total:
        raise Fault(f"{navmesh / MANIFEST} says {manifest.get('totalBytes')!r} bytes in all, the files hold {total}")
    if found != expected:
        lacking = sorted(expected - found)
        extra = sorted(found - expected)
        raise Fault(
            f"{navmesh / MANIFEST} does not hold the levels with a navmesh in {zones / MANIFEST}: "
            f"lacking {lacking}, not expected {extra}"
        )
    stray = sorted(str(p) for p in navmesh.rglob("*") if p.is_file() and p not in named)
    if stray:
        raise Fault(f"{navmesh} holds files its manifest does not name: {stray[:5]}")
    return f"{len(found)} levels, {total} bytes"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--build", required=True)
    parser.add_argument("--zones", required=True, type=pathlib.Path)
    parser.add_argument("--navmesh", required=True, type=pathlib.Path)
    parser.add_argument("--allow-missing", action="store_true")
    args = parser.parse_args(argv)
    try:
        print(check(args.build, args.zones, args.navmesh, args.allow_missing))
    except Fault as fault:
        print(f"navmesh: {fault}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

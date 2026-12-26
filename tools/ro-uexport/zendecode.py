#!/usr/bin/env python3
"""Zen -> legacy (.uasset + .uexp) mirror of a part of the client paks (docs/tools/zendecode.md).

Port of the prototype's `scripts/zendecode_mmo.py` / `mirror_zendecoded.py`. The cooked packages of the client
are Zen packages: a loose one cannot be read without its container. `retoc to-legacy` reads the client's
containers and writes the packages under a path filter as one legacy `.pak`; `repak unpack` unpacks it; the
mirror step copies every `.uasset` with its `.uexp` / `.ubulk` into `zendecoded/` (the path below the project
folder, e.g. `zendecoded/Content/MMO/Blueprints/...`) and checks the legacy magic. Plain bytes there can be
searched for literals (`rg -a`); logic needs the bytecode export (`ro-uexport kismet`).

`zendecoded/` is a regenerable artifact of one client build: it is git-ignored and never committed. Re-run the
tool after every client patch.

Configuration (environment first, then the first `.env` upwards from the working directory; never the command
line, never printed):
    RO_PAK_AES_KEY       the pak AES key (0x + 64 hex digits; the same variable as ro-uexport). Secret.
    RO_CLIENT_PAKS_DIR   the client's pak directory
    RO_RETOC_EXE         retoc.exe (with oo2core_9_win64.dll beside it)
    RO_REPAK_EXE         repak.exe

usage:
    python tools/ro-uexport/zendecode.py [--filter Content/MMO/] [--out <dir>] [--expected <filelist.txt>]
                                        [--workdir <dir>] [--keep-workdir] [--skip-convert]

`--filter` is retoc's substring filter on the container file path (`RiseOnline/Content/MMO/...`; a `/Game/...`
package path matches nothing). `--expected` takes a `filelist.txt` of `ro-uexport list` and reports the packages
under the filter that retoc did not give (it cannot parse some patch container headers); export those with
`ro-uexport export --match`. Default output: `<repo>/zendecoded/`; work directory: `<repo>/tmp/zendecode-work/`.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
from typing import Callable, Iterable, Mapping

AES_KEY = "RO_PAK_AES_KEY"
PAKS_DIR = "RO_CLIENT_PAKS_DIR"
RETOC = "RO_RETOC_EXE"
REPAK = "RO_REPAK_EXE"
VARIABLES = (AES_KEY, PAKS_DIR, RETOC, REPAK)

LEGACY_MAGIC = bytes.fromhex("C1832A9E")
REPORT = "_zendecode_report.json"
PROJECT = "RiseOnline"
REDACTED = "<redacted>"
EXTRACTED = re.compile(r"Extracted (\d+) \((\d+) failed\)")
KEY = re.compile(r"^0x[0-9A-Fa-f]{64}$")


class ConfigError(Exception):
    """A configuration problem; the message names the variable, never its value."""


def parse_dotenv(lines: Iterable[str]) -> dict[str, str]:
    """`NAME=value` lines, `#` comments, optional `export ` and quotes (as ro-uexport's DotEnv)."""
    result: dict[str, str] = {}
    for raw in lines:
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("export "):
            line = line[len("export ") :].lstrip()
        name, eq, value = line.partition("=")
        if not eq or not name.strip():
            continue
        value = value.strip()
        if len(value) >= 2 and value[0] in "\"'" and value[-1] == value[0]:
            value = value[1:-1]
        result[name.strip()] = value
    return result


def find_dotenv(start: pathlib.Path) -> dict[str, str]:
    for directory in (start, *start.parents):
        candidate = directory / ".env"
        if candidate.is_file():
            return parse_dotenv(candidate.read_text(encoding="utf-8").splitlines())
    return {}


def load_config(environ: Mapping[str, str], start: pathlib.Path) -> dict[str, str]:
    """The four variables; a key that is not 0x + 64 hex digits is refused without showing it."""
    dotenv = find_dotenv(start)
    config: dict[str, str] = {}
    for name in VARIABLES:
        value = (environ.get(name) or "").strip() or (dotenv.get(name) or "").strip()
        if not value:
            raise ConfigError(f"configuration variable {name} is not set (environment or .env)")
        config[name] = value
    if not KEY.match(config[AES_KEY]):
        raise ConfigError(f"configuration variable {AES_KEY} is not a 0x-prefixed 64-digit hex key (value not shown)")
    if not pathlib.Path(config[PAKS_DIR]).is_dir():
        raise ConfigError(f"configuration variable {PAKS_DIR} does not name an existing directory")
    for name in (RETOC, REPAK):
        if not pathlib.Path(config[name]).is_file():
            raise ConfigError(f"configuration variable {name} does not name an existing file")
    return config


def scrub(text: str, key: str) -> str:
    """The text with the key (with or without 0x, any case) replaced (R-SEC-1)."""
    bare = key[2:] if key.lower().startswith("0x") else key
    if not bare:
        return text
    return re.sub(re.escape(bare), REDACTED, text, flags=re.IGNORECASE)


def extracted_count(output: str) -> tuple[int, int] | None:
    """retoc's `Extracted N (M failed)` totals; None when the line is missing."""
    found = EXTRACTED.findall(output)
    if not found:
        return None
    extracted, failed = found[-1]
    return int(extracted), int(failed)


def retoc_command(config: Mapping[str, str], filter_text: str, legacy_pak: pathlib.Path) -> list[str]:
    # retoc takes the key only as an argument; the command line is never printed or logged.
    return [config[RETOC], "-a", config[AES_KEY], "to-legacy", "-f", filter_text, config[PAKS_DIR], str(legacy_pak)]


def convert(config: Mapping[str, str], filter_text: str, work: pathlib.Path, log: Callable[[str], None]) -> pathlib.Path:
    """retoc to-legacy, then repak unpack; returns the unpacked tree."""
    if work.exists():
        shutil.rmtree(work)
    work.mkdir(parents=True)
    legacy_pak = work / "legacy_P.pak"
    run = subprocess.run(retoc_command(config, filter_text, legacy_pak), capture_output=True, text=True, errors="replace")
    output = scrub(run.stdout + run.stderr, config[AES_KEY])
    totals = extracted_count(output)
    if run.returncode != 0 or totals is None:
        tail = "\n".join(line for line in output.splitlines()[-20:] if "Failed to parse ContainerHeader" not in line)
        raise SystemExit(f"retoc to-legacy failed (exit {run.returncode}):\n{tail}")
    if totals[0] == 0:
        raise SystemExit(f"retoc extracted 0 packages: the filter {filter_text!r} matched no container path")
    log(f"retoc: extracted {totals[0]} ({totals[1]} failed)")
    extracted = work / "extracted"
    run = subprocess.run([config[REPAK], "unpack", "-o", str(extracted), str(legacy_pak)], capture_output=True, text=True, errors="replace")
    if run.returncode != 0:
        raise SystemExit(f"repak unpack failed (exit {run.returncode}):\n{scrub(run.stdout + run.stderr, config[AES_KEY])[-2000:]}")
    return extracted


def project_root(extracted: pathlib.Path) -> pathlib.Path:
    """The unpacked project folder (`<extracted>/RiseOnline`), or the tree itself when repak wrote no such folder."""
    candidate = extracted / PROJECT
    return candidate if candidate.is_dir() else extracted


def prepare_out(out: pathlib.Path) -> None:
    """The output directory must be new, empty or an earlier mirror (it holds a report): then it is emptied."""
    if out.exists():
        if any(out.iterdir()) and not (out / REPORT).is_file():
            raise SystemExit(f"{out} exists and is not an earlier zendecode output; not deleting it")
        shutil.rmtree(out)
    out.mkdir(parents=True)


def mirror(root: pathlib.Path, out: pathlib.Path) -> dict:
    """Copies every .uasset (and its .uexp / .ubulk) of `root` to the same relative path under `out`."""
    uassets = uexp = ubulk = 0
    not_legacy: list[str] = []
    without_uexp: list[str] = []
    for asset in sorted(root.rglob("*.uasset")):
        rel = asset.relative_to(root)
        dst = out / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(asset, dst)
        uassets += 1
        with asset.open("rb") as f:
            if f.read(4) != LEGACY_MAGIC:
                not_legacy.append(rel.as_posix())
        for ext in (".uexp", ".ubulk"):
            side = asset.with_suffix(ext)
            if side.is_file():
                shutil.copyfile(side, dst.with_suffix(ext))
                if ext == ".uexp":
                    uexp += 1
                else:
                    ubulk += 1
            elif ext == ".uexp":
                without_uexp.append(rel.as_posix())
    return {"uassets": uassets, "uexp": uexp, "ubulk": ubulk, "notLegacyMagic": not_legacy, "withoutUexp": without_uexp}


def missing_packages(expected_paths: Iterable[str], filter_text: str, mirrored: Iterable[str]) -> list[str]:
    """`.uasset` paths of a `ro-uexport list` file under the filter that the mirror does not hold.

    `expected_paths` are pak paths (`RiseOnline/Content/MMO/X.uasset`); `mirrored` are paths below the project
    folder (`Content/MMO/X.uasset`). Compared without case, as retoc's filter matches.
    """
    have = {m.lower() for m in mirrored}
    prefix = PROJECT.lower() + "/"
    result = []
    for path in expected_paths:
        path = path.strip()
        if not path.lower().endswith(".uasset") or filter_text.lower() not in path.lower():
            continue
        below = path[len(prefix) :] if path.lower().startswith(prefix) else path
        if below.lower() not in have:
            result.append(path)
    return sorted(result)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--filter", default="Content/MMO/", help="retoc's container path filter (default Content/MMO/)")
    parser.add_argument("--out", help="output directory (default <repo>/zendecoded/)")
    parser.add_argument("--expected", help="filelist.txt of `ro-uexport list`: report the packages retoc did not give")
    parser.add_argument("--workdir", help="work directory (default <repo>/tmp/zendecode-work/)")
    parser.add_argument("--keep-workdir", action="store_true", help="keep the work directory")
    parser.add_argument("--skip-convert", action="store_true", help="mirror an existing work directory again")
    args = parser.parse_args(argv)

    def log(message: str) -> None:
        print(f"[zendecode] {message}", file=sys.stderr)

    repo = pathlib.Path(__file__).resolve().parents[2]
    out = pathlib.Path(args.out) if args.out else repo / "zendecoded"
    work = pathlib.Path(args.workdir) if args.workdir else repo / "tmp" / "zendecode-work"
    if not args.filter:
        raise SystemExit("--filter must not be empty")

    if args.skip_convert:
        extracted = work / "extracted"
        if not extracted.is_dir():
            raise SystemExit(f"--skip-convert: {extracted} does not exist")
    else:
        try:
            config = load_config(os.environ, pathlib.Path.cwd())
        except ConfigError as e:
            raise SystemExit(str(e))
        extracted = convert(config, args.filter, work, log)

    prepare_out(out)
    counts = mirror(project_root(extracted), out)
    report = {"tool": "zendecode", "filter": args.filter, **counts}
    if args.expected:
        expected = pathlib.Path(args.expected).read_text(encoding="utf-8").splitlines()
        mirrored = [p.relative_to(out).as_posix() for p in out.rglob("*.uasset")]
        report["missing"] = missing_packages(expected, args.filter, mirrored)
    (out / REPORT).write_text(json.dumps(report, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    log(f"{counts['uassets']} packages ({counts['uexp']} .uexp, {counts['ubulk']} .ubulk) -> {out}")
    if counts["notLegacyMagic"]:
        log(f"{len(counts['notLegacyMagic'])} .uasset files without the legacy magic (see {REPORT})")
    if "missing" in report:
        log(f"{len(report['missing'])} packages of the file list are missing (see {REPORT})")
    if not args.keep_workdir and not args.skip_convert:
        shutil.rmtree(work, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())

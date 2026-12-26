"""One command for a new recording of the official server.

    python tools/recording-pipeline/new_recording.py               everything that is not read yet
    python tools/recording-pipeline/new_recording.py FILE [...]    only these recordings (tests, one file)
    options: --out DIR, --root CHECKOUT (whose tracked values are compared), --no-lock

It reads each new recording under the readers' lock, one after another: drops, gold and exp
(tools/drop-tables), unknown messages (tools/capture-inventory), monster values and skills
(tools/monster-stats). Then, without the lock, it writes to tools/recording-pipeline/out:

    for-generator/   the CSV files tools/capture-content/generate.py reads
    rule-check.csv   measured attack and defence against the filling rule, ordinary, elite, boss (K245 (4))
    coverage.csv, monster-skills.csv, monsters-seen.csv, monster-behaviour.csv
    ozet.md          the summary for the user, in Turkish; also printed

A recording that is still being written may be used: files another program holds open are left out, so of a
ring only its whole files are read. A hole between two starts of the recorder is a gap, not an end.
It writes to no database and makes no migration: the generator does that on the integration branch.
"""

import argparse
import csv
import datetime
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
TOOLS = HERE.parent
sys.path[:0] = [str(HERE), str(TOOLS / "drop-tables"), str(TOOLS / "capture-inventory")]

import compare_catalog  # noqa: E402
import recordings  # noqa: E402
import rule_check  # noqa: E402
import summary  # noqa: E402

LOCK = Path(os.environ.get("RO_CAPTURE_LOCK", "C:/rizeonline/.superpowers/scripts/capture-lock.sh"))
BASH = os.environ.get("RO_BASH", "C:/Program Files/Git/bin/bash.exe")
NEW_BUILD = "2026-12-17"  # the messages of older clients have been compared already
FOR_GENERATOR = ("proposed-chances.csv", "proposed-exp-gold.csv", "proposed-level-limits.csv")
BESIDE = ("coverage.csv", "monster-skills.csv", "monsters-seen.csv", "monster-behaviour.csv")


def run(*command, **more):
    """A step of its own process; its output goes to ours, a failure ends the run with its name."""
    done = subprocess.run([str(c) for c in command], **more)
    if done.returncode:
        raise SystemExit("step failed (exit %d): %s" % (done.returncode, Path(str(command[1])).name))
    return done


def state_of(series):
    """What decides whether anything has to be read: the files, and every line of code that reads them."""
    h = hashlib.sha256(recordings.reader_version().encode())
    for folder in ("drop-tables", "monster-stats", "capture-inventory"):
        for path in sorted((TOOLS / folder).glob("*.py")):
            h.update(path.name.encode() + path.read_bytes())
    for paths in series:
        for p in paths:
            stat = p.stat()
            h.update(("%s|%d|%d" % (p.resolve().as_posix(), stat.st_size, stat.st_mtime_ns)).encode())
        h.update(b"--")
    return h.hexdigest()


def tally_name(paths):
    whole = hashlib.sha256("".join(map(recordings.content_hash, paths)).encode()).hexdigest()
    code = hashlib.sha256((TOOLS / "capture-inventory" / "capture_tally.py").read_bytes()).hexdigest()
    return "%s-%s%s.json" % (whole[:32], code[:8], recordings.reader_version()[:8])


def label(paths):
    """The name drop_stats gives a recording."""
    return paths[0].name + (" + %d more" % (len(paths) - 1) if len(paths) > 1 else "")


def to_compare(series, sessions):
    """The recordings of the new client with official traffic only: our own server's messages say nothing."""
    by = {}
    for r in sessions:
        by.setdefault(r["file"], []).append(r)
    return [paths for paths in series if any(r["start"] >= NEW_BUILD for r in by.get(label(paths), ()))
            and not any(r["status"] == "own server" for r in by[label(paths)])]


def read_all(series, out):
    """Everything that touches a recording. Runs under the lock."""
    files = [p for paths in series for p in paths]
    (out / "drops").mkdir(parents=True, exist_ok=True)
    run(sys.executable, TOOLS / "drop-tables" / "drop_stats.py", *files, "--out", out / "drops")
    (out / "tally").mkdir(exist_ok=True)
    for paths in to_compare(series, rule_check.read(out / "drops" / "sessions.csv")):
        target = out / "tally" / tally_name(paths)
        if not target.is_file():
            part = target.with_suffix(".part")
            run(sys.executable, TOOLS / "capture-inventory" / "capture_tally.py", *paths, part, "--build", NEW_BUILD)
            part.replace(target)
    (out / "monsters").mkdir(exist_ok=True)
    run(sys.executable, TOOLS / "monster-stats" / "monster_stats.py", *files, "--measured", out / "monsters",
        stdout=subprocess.DEVNULL)


def locked(series, out):
    """The reading step again, as a process of its own behind the lock."""
    listed = out / "series.json"
    listed.write_text(json.dumps([[str(p) for p in paths] for paths in series]), encoding="utf8")
    run(BASH, LOCK, "pipeline", sys.executable, Path(__file__).resolve(), "--read", listed, "--out", out)


def deliver(out):
    """Puts the files the generator reads into one folder, and the rest beside it."""
    target = out / "for-generator"
    target.mkdir(exist_ok=True)
    for name in FOR_GENERATOR:
        shutil.copy(out / "drops" / name, target / name)
    shutil.copy(out / "monsters" / "monster-values.csv", target / "monster-values.csv")
    for name in BESIDE:
        shutil.copy(out / "monsters" / name, out / name)
    return target


def check_rule(out):
    monsters = {r["npc_id"]: r for r in rule_check.read(TOOLS / "monster-stats" / "out" / "content" / "monsters.csv")}
    cover = rule_check.read(out / "coverage.csv")
    names = {r["npc_id"]: r["name"] for r in cover} | {r["monster_id"]: r["name"] for r in rule_check.read(out / "monsters-seen.csv")}
    table = rule_check.rows(rule_check.read(out / "for-generator" / "monster-values.csv"),
                            {m: r["npc_rank"] for m, r in monsters.items()}, {r["npc_id"] for r in cover if r["boss"] == "True"}, names)
    fields = ["npc_id", "name", "kind", "level", "builds"] + [
        label + end for label in ("attack", "defence") for end in ("", "_rule", "_ratio", "_confidence")]
    with open(out / "rule-check.csv", "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fields)
        w.writeheader()
        w.writerows(table)
    return table


def unknown_messages(series, out, root):
    """[(recording, sections of compare_catalog)] of every tally of these recordings."""
    found = []
    for paths in to_compare(series, rule_check.read(out / "drops" / "sessions.csv")):
        tally = json.loads((out / "tally" / tally_name(paths)).read_text(encoding="utf8"))
        found.append((label(paths), compare_catalog.compare(tally, compare_catalog.Catalog(root / "catalog", tally["build"]))))
    return found


def prepare():
    """Our own tables, exported once and read-only."""
    for folder, script in (("drop-tables", "drop_content.py"), ("monster-stats", "content.py")):
        if not (TOOLS / folder / "out" / "content" / "monsters.csv").is_file():
            run(sys.executable, TOOLS / folder / script, stdout=subprocess.DEVNULL)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("files", nargs="*", type=Path)
    p.add_argument("--out", type=Path, default=HERE / "out")
    p.add_argument("--root", type=Path, default=TOOLS.parent)
    p.add_argument("--no-lock", action="store_true", help="another lock holder starts it")
    p.add_argument("--read", type=Path, help=argparse.SUPPRESS)
    a = p.parse_args()
    recordings.quiet()
    a.out = a.out.resolve()
    if a.read:
        return read_all([tuple(map(Path, x)) for x in json.loads(a.read.read_text(encoding="utf8"))], a.out)
    if any(recordings.KEYS in f.name for f in a.files):
        p.error("key files are never read")
    missing = [x for x in (a.root / "catalog/builds" / NEW_BUILD / "udp/classes.toml", a.root / "data/official-values/measured-values.csv",
                           LOCK, Path(BASH)) if not x.is_file()]
    if missing:  # said now, not after minutes of reading
        raise SystemExit("missing: %s" % ", ".join(map(str, missing)))
    a.out.mkdir(parents=True, exist_ok=True)
    started = time.time()
    series, still_open = recordings.whole(recordings.joined(a.files) if a.files else recordings.recordings())
    if not series:
        raise SystemExit("no whole recording: %d file(s) are still being written" % len(still_open))
    prepare()
    memory = a.out / "state.json"
    before = json.loads(memory.read_text(encoding="utf8")) if memory.is_file() else {"state": None, "seen": []}
    state = state_of(series)
    if before["state"] != state:
        read_all(series, a.out) if a.no_lock else locked(series, a.out)
    folder = deliver(a.out)
    table = check_rule(a.out)
    preview = json.loads(subprocess.run([sys.executable, HERE / "preview.py", a.root, folder], capture_output=True, check=True,
                                        encoding="utf8", env={**os.environ, "PYTHONIOENCODING": "utf8"}).stdout)
    names = [label(paths) for paths in series]
    text = summary.write(a.out, {
        "new": [n for n in names if n not in before["seen"]], "all": names, "open": [f.name for f in still_open],
        "unknown": unknown_messages(series, a.out, a.root), "preview": preview, "rule": table,
        "made": datetime.datetime.now().strftime("%Y-%m-%d %H:%M"), "seconds": round(time.time() - started)}, a.root)
    memory.write_text(json.dumps({"state": state, "seen": sorted(set(before["seen"]) | set(names))}, indent=1), encoding="utf8")
    sys.stdout.reconfigure(encoding="utf8")
    print(text)


if __name__ == "__main__":
    main()

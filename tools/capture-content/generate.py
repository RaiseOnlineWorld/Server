"""Official values from our recordings into the content: one command, one new migration.

    python generate.py --chances proposed-chances.csv --exp-gold proposed-exp-gold.csv --monsters monster-values.csv proposed-level-limits.csv
        --root     the checkout that is written (default: the one this file is in)
        --number   the migration's number (default: the next free one of the block 9000 to 9999)
        --check    writes nothing; exit 1 when a run would change something

Reads the files of tools/drop-tables and tools/monster-stats (each may be left out: then only what is tracked
counts), merges them into data/official-values/ and writes ONE migration with the differences against the last
state. No difference: nothing is written. It never touches a database and never edits an older migration.
Rules and files: data/official-values/README.md.
"""

import argparse
import csv
import io
import re
import subprocess
import sys
from pathlib import Path

import base
import report
import rules
import sql
import values
from base import InputError

FOLDER = "data/official-values"
MIGRATIONS = "migrations/content"
BLOCK = range(9000, 10_000)
DECIDED_VALUES_HEADER = "npc_id,column_name,value,status,source\n"

SLOT = ["drop_table_id", "slot_number", "item_id", "drop_group_id"]
MEASURE = ["low", "high", "confidence", "observations"]
WHERE = ["capture_dates", "builds", "basis"]
COLUMNS = {
    "measured-chances.csv": ["drop_table_id", "slot_number", "chance", *MEASURE, "times_dropped", *WHERE],
    "drop-chances.csv": [*SLOT, "chance", "verified_on", "status", "seen_chance", *MEASURE, "times_dropped", *WHERE],
    "measured-values.csv": ["npc_id", "column_name", "value", *MEASURE, *WHERE],
    "monster-values.csv": ["npc_id", "column_name", "value", "status", *MEASURE, *WHERE, "hand_written_value",
                           "hand_written_status"],
}
WHOLE = {"drop_table_id", "slot_number", "item_id", "drop_group_id", "chance", "seen_chance", "low", "high", "observations",
         "times_dropped", "npc_id", "value", "hand_written_value"}
PRIVATE = re.compile(r"\d+\.\d+\.\d+\.\d+|@|pcap|[0-9a-fA-F]{16,}", re.ASCII)  # an address, a recording's name, a key
DAY = re.compile(r"\d{4}-\d{2}-\d{2}(;\d{4}-\d{2}-\d{2})*")


def read(path, required=()):
    """The rows of one CSV file as text."""
    with open(path, encoding="utf-8-sig", newline="") as f:
        reader = csv.DictReader(f)
        missing = set(required) - set(reader.fieldnames or ())
        if missing:
            raise InputError("%s: column(s) missing: %s" % (Path(path).name, ", ".join(sorted(missing))))
        rows = list(reader)
    for number, row in enumerate(rows, 2):
        if row.get("recorded_on") and (not DAY.fullmatch(row["recorded_on"]) or ";" in row["recorded_on"]):
            raise InputError("%s line %d: recorded_on is not a day" % (Path(path).name, number))
        for column in ("capture_dates", "builds"):
            if column in required and row[column] and not DAY.fullmatch(row[column]):
                raise InputError("%s line %d: %s %r is not a list of days" % (Path(path).name, number, column, row[column]))
        for column in ("basis", "premium", "pooled", "source"):
            if PRIVATE.search(row.get(column) or ""):
                raise InputError("%s line %d: %s holds an address, a file name or a key" % (Path(path).name, number, column))
    return rows


def tracked(root, name):
    path = Path(root) / FOLDER / name
    if not path.is_file():
        return []
    return [{k: (int(v) if v else None) if k in WHOLE else v for k, v in row.items()} for row in read(path)]


def text_of(name, rows):
    out = io.StringIO()
    writer = csv.DictWriter(out, COLUMNS[name], extrasaction="ignore", lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue()


def used_numbers(root):
    """The numbers of the block taken here or on any other local branch."""
    names = [p.name for p in (Path(root) / MIGRATIONS).glob("*.sql")]

    def git(*arguments):
        run = subprocess.run(["git", "-C", str(root), *arguments], capture_output=True, text=True, encoding="utf8")
        return run.stdout.splitlines() if run.returncode == 0 else []

    current = git("rev-parse", "--abbrev-ref", "HEAD")
    for branch in git("for-each-ref", "--format=%(refname:short)", "refs/heads"):
        if branch not in current:
            names += [n.rsplit("/", 1)[-1] for n in git("ls-tree", "--name-only", branch, MIGRATIONS + "/")]
    return {int(n[:4]) for n in names if n[:4].isdigit()}


def next_number(root):
    used = used_numbers(root)
    last = max((n for n in used if n in BLOCK), default=BLOCK.start)
    if last + 1 not in BLOCK:
        raise InputError("the block of migration numbers is used up")
    return last + 1


def plan(root, chances=None, exp_gold=None, monsters=None, calibrated=None):
    """What a run would write: {"files": {path: text}, "changes": …} or None when nothing changes.

    `calibrated` (K400): the values of tools/monster-calibration in place of the file's, for the run that writes it."""
    root = Path(root)
    slots = base.drop_slots(root)
    ruled = set()
    stats = base.monster_stats(root / MIGRATIONS, ruled)
    first = not (root / FOLDER / "drop-chances.csv").is_file()

    decided = {}
    for number, row in enumerate(read(root / FOLDER / "decided-chances.csv"), 2):
        what = "decided-chances.csv line %d" % number
        key = values.slot_key(row, slots, what)
        if key in decided or not row["source"] or row["status"] not in ("observed", "verified", "guessed", "placeholder"):
            raise InputError("%s: a slot named twice, or no source or status" % what)
        decided[key] = {**row, "chance": values.chance_of(row["chance_10000"], what)}
    new, refused = values.measured_chances(chances or [], slots, decided)
    old_measured = {(r["drop_table_id"], r["slot_number"]): r for r in tracked(root, "measured-chances.csv")}
    measured = values.merged(old_measured, new)
    chance_rows, notes = values.final_chances(measured, decided, slots)
    before = {(r["drop_table_id"], r["slot_number"]): (r["chance"], r["verified_on"] or None) for r in tracked(root, "drop-chances.csv")}
    start = values.PLACEHOLDER if first else 0, None
    chance_changes = [(r, before.get((r["drop_table_id"], r["slot_number"]), start)) for r in chance_rows]
    gone = [k for k in before if k not in {(r["drop_table_id"], r["slot_number"]) for r in chance_rows} and before[k][0]]
    for key in gone:  # a decision was taken back
        target = slots[key]
        chance_changes.append(({"drop_table_id": key[0], "slot_number": key[1], "item_id": target if base.is_item(target) else None,
                                "drop_group_id": None if base.is_item(target) else target, "chance": 0, "verified_on": None, "status": "taken back",
                                "basis": "no finding and no decision any more"}, before[key]))
    # the first migration names every row it keeps, so that the placeholder pass leaves them alone
    chance_changes = sorted(((r, old[0]) for r, old in chance_changes
                             if (r["chance"], r["verified_on"]) != old and (r["chance"] or old[0]) or first and r["chance"]),
                            key=lambda c: (c[0]["drop_table_id"], c[0]["slot_number"]))

    new, refused_values = values.measured_values(monsters or [], exp_gold or [], stats)
    old_measured = {(r["npc_id"], r["column_name"]): r for r in tracked(root, "measured-values.csv")}
    measured_values = values.merged(old_measured, new)
    written = {(r["npc_id"], r["column_name"]): r for r in tracked(root, "monster-values.csv") if r["status"] in ("observed", "guessed")}
    estimates = rules.read_estimates(root / FOLDER / rules.ESTIMATES)  # K355: no file, no estimate
    if calibrated is None:
        calibrated = rules.read_calibrated(root / FOLDER / rules.CALIBRATED)  # K400: no file, no calibration
    value_rows = rules.fill(values.final_values(measured_values, stats, written), stats, ruled, estimates, calibrated)
    decided_path = root / FOLDER / "decided-values.csv"
    if decided_path.is_file():  # no file: no decided value
        decided_rows = read(decided_path, ("npc_id", "column_name", "value", "status", "source"))
        value_rows = values.apply_decided(value_rows, values.decided_values(decided_rows, stats), stats)
    value_changes = []
    for row in value_rows:
        if row["status"] not in ("observed", "guessed"):
            continue
        old = written.get((row["npc_id"], row["column_name"]))
        if old is None or (old["value"], old["status"]) != (row["value"], row["status"]):
            value_changes.append((row, old["value"] if old else row["hand_written_value"]))

    files = {}
    for name, rows in (("measured-chances.csv", keyed(measured, "drop_table_id", "slot_number")), ("drop-chances.csv", chance_rows),
                       ("measured-values.csv", keyed(measured_values, "npc_id", "column_name")), ("monster-values.csv", value_rows)):
        path, text = root / FOLDER / name, text_of(name, rows)
        if not path.is_file() or path.read_text(encoding="utf8") != text:
            files[path] = text
    changes = {"first": first, "chances": chance_changes, "values": value_changes, "chance_rows": chance_rows,
               "value_rows": value_rows, "notes": notes, "refused": refused + refused_values, "slots": slots, "stats": stats}
    return {"files": files, "changes": changes} if files or chance_changes or value_changes else None


def keyed(rows, *names):
    return [{**row, **dict(zip(names, key))} for key, row in sorted(rows.items())]


def run(root, chances=None, exp_gold=None, monsters=None, number=None, check=False):
    """The names of the written files, in the order written."""
    root = Path(root)
    work = plan(root, chances, exp_gold, monsters)
    if work is None or check:
        return [] if work is None else ["(not written)"]
    changes, files = work["changes"], dict(work["files"])
    name = None
    if changes["chances"] or changes["values"]:
        number = number or next_number(root)
        name = "%04d_official_values.sql" % number
        if number not in BLOCK or list((root / MIGRATIONS).glob("%04d_*.sql" % number)):
            raise InputError("migration number %d is taken or outside the block" % number)
        files[root / MIGRATIONS / name] = sql.migration(changes["chances"], changes["values"], changes["first"], report.header(changes))
    files[root / FOLDER / "last-run.md"] = report.page(changes, name)
    for path, text in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf8", newline="\n")
    return [str(path.relative_to(root)).replace("\\", "/") for path in files]


def main():
    here = Path(__file__).resolve().parents[2]
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("--chances", "--exp-gold"):
        p.add_argument(name, type=Path)
    p.add_argument("--monsters", type=Path, nargs="+", default=[])
    p.add_argument("--root", type=Path, default=here)
    p.add_argument("--number", type=int)
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    where = ("capture_dates", "builds")
    try:
        written = run(
            a.root,
            a.chances and read(a.chances, ("drop_table_id", "slot_number", "item_id", "drop_group_id", "npc_id", "chance_10000", "low_10000",
                                           "high_10000", "confidence", "times_dropped", "boxes_counted", "pooled", "premium", "bonus", *where)),
            a.exp_gold and read(a.exp_gold, ("npc_id", "experience", "experience_low", "experience_high", "experience_kills",
                                             "experience_bonus", "experience_confidence", "money", "money_low", "money_high", "gold_boxes",
                                             "gold_bonus", "gold_confidence", "gold_premium_percent", *where)),
            [row for path in a.monsters
             for row in read(path, ("npc_id", "column", "value", "low", "high", "observations", "confidence", "basis", *where))],
            a.number, a.check)
    except InputError as e:
        sys.exit("refused: %s. Nothing was written." % e)
    print("\n".join(written) or "no difference, nothing written")
    if a.check and written:
        sys.exit(1)


if __name__ == "__main__":
    main()

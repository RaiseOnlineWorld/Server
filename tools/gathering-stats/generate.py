"""Gathering points seen and respawn times from the recording summary: one command, one migration (K285, K288).

    python tools/gathering-stats/generate.py [--summary <export.py output>]
        --root     the checkout that is written (default: the one this file is in)
        --number   the migration's number (default: the next free one of the block 9000 to 9999)
        --check    writes nothing; exit 1 when a run would change something

A new summary replaces the tracked one (data/official-values/gathering/recorded-nodes.json) after it is checked; then
the tracked files are computed from it and the build's snapshot (data/builds/<build>/data/levels/level-actors.jsonl):

    points-seen.csv   per random point (map_gathering_point) a node of its spawn type stood at: how often, first and
                      last day
    respawn.csv       per node class: the samples from a node's breaking (ObjeStatus 2) to its next appearance (0),
                      minimum, median, maximum; without a sample the longest time a broken node was still seen away
    last-run.md       the readable report

and ONE migration migrations/content/9NNN_gathering_observed.sql with the rows that differ from the last state. No
difference: nothing is written. It never touches a database and never edits an older migration. A node appearance
that lies in no sphere of a point of its spawn type is no point of ours: it is reported, never written.
"""

import argparse
import csv
import io
import json
import math
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
FOLDER = "data/official-values/gathering"
MIGRATIONS = "migrations/content"
BLOCK = range(9000, 10_000)
SPHERE_CM = 1000.0  # the radius of a random point (tools/ro-import level_actor POINT_SPHERE_RADIUS)
BROKEN, HIDDEN, STANDING = 2, 1, 0  # MMOObjeStatus WaitCrack, WaitSpawn, WaitPosses
LIFE_KEYS = {"level", "class", "node", "place", "opened", "closed", "tapes"}
TAPE_KEYS = {"ObjeStatus", "TurnItemCurrentCount", "TurnItemMaxCount"}
POINTS = ["level_path", "actor_name", "times_seen", "first_seen_on", "last_seen_on", "client_build", "row_basis"]
RESPAWN = ["node_class", "samples", "minimum_seconds", "median_seconds", "maximum_seconds", "lower_bound_seconds",
           "measured_on", "value_status", "value_basis"]


class InputError(Exception):
    """A summary or snapshot this generator does not take; nothing is written."""


def checked(summary):
    """The summary, refused when it holds anything but the allowed keys (no file, address, account or clock)."""
    if set(summary) != {"build", "recordings", "unread_tapes"}:
        raise InputError("the summary has other keys than build, recordings and unread_tapes")
    for rec in summary["recordings"]:
        if set(rec) != {"day", "build", "lives"} or rec["build"] != summary["build"]:
            raise InputError("a recording has other keys or another build")
        for life in rec["lives"]:
            if set(life) != LIFE_KEYS or any(set(t[1]) - TAPE_KEYS for t in life["tapes"]):
                raise InputError("a node life has other keys")
    return summary


def level_name(path):
    """`RiseOnline/Content/Maps/X/L_Y.umap` -> `/Game/Maps/X/L_Y`."""
    return "/Game/" + path.split("/Content/", 1)[1].removesuffix(".umap")


def snapshot(root, build):
    """(points {level basename: [(level_path, actor, x, y, spawn type)]}, spawn types {node class: {types}})."""
    points, types = {}, {}
    path = Path(root) / "data/builds" / build / "data/levels/level-actors.jsonl"
    with open(path, encoding="utf8") as f:
        for line in f:
            d = json.loads(line)
            exports = d.get("exports") or []
            by = {e["index"]: e for e in exports}
            level = level_name(d["path"]) if d["path"].endswith(".umap") else None
            for e in exports:
                props = e.get("properties") or {}
                if e.get("class") == "ObjetRandomPoint_C" and level:
                    root_ref = (props.get("RootComponent") or {}).get("ObjectPath")
                    loc = (by.get(int(root_ref.rsplit(".", 1)[1]), {}).get("properties") or {}).get("RelativeLocation") if root_ref else None
                    if loc:
                        points.setdefault(level.rsplit("/", 1)[1], []).append(
                            (level, e["name"], loc["X"], loc["Y"], props.get("ObjeSpawnType")))
                elif "GameObjectSpawnType" in props:
                    types.setdefault(e["class"], set()).add(props["GameObjectSpawnType"])
    return points, types


def seen_points(summary, points, types):
    """({(level_path, actor): row}, [not matched])."""
    seen, lost = {}, []
    for rec in summary["recordings"]:
        for life in rec["lives"]:
            x, y = life["place"][:2]
            wanted = types.get(life["class"], set())
            near = [(math.dist((px, py), (x, y)), lp, a) for lp, a, px, py, t in points.get(life["level"], []) if t in wanted]
            best = min(near, default=None)
            if best is None or best[0] > SPHERE_CM:
                lost.append("%s %s at (%d, %d): in no sphere of a point of its spawn type" % (life["level"], life["class"], x, y))
                continue
            row = seen.setdefault((best[1], best[2]), {"level_path": best[1], "actor_name": best[2], "times_seen": 0,
                                                       "first_seen_on": rec["day"], "last_seen_on": rec["day"],
                                                       "client_build": summary["build"]})
            row["times_seen"] += 1
            row["first_seen_on"], row["last_seen_on"] = min(row["first_seen_on"], rec["day"]), max(row["last_seen_on"], rec["day"])
    for row in seen.values():
        row["row_basis"] = "the official recordings of %s (client %s): %d appearance(s) of a node of the point's spawn type in its sphere" % (
            row["first_seen_on"] if row["first_seen_on"] == row["last_seen_on"] else row["first_seen_on"] + " to " + row["last_seen_on"],
            row["client_build"], row["times_seen"])
    return seen, lost


def respawns(summary):
    """{node class: row}: samples from a breaking to the node's next appearance; else the longest time seen away."""
    samples, bounds, days = {}, {}, {}
    for rec in summary["recordings"]:
        by_node = {}
        for life in rec["lives"]:
            by_node.setdefault(life["node"], []).append(life)
        for lives in by_node.values():
            lives.sort(key=lambda life: life["opened"])
            broken = None
            for life in lives:
                for t, values in life["tapes"]:
                    status = values.get("ObjeStatus")
                    if status == BROKEN and broken is None:
                        broken = t
                    elif status == STANDING and broken is not None:
                        samples.setdefault(life["class"], []).append(float(round(t - broken, 1)))
                        days[life["class"]] = max(days.get(life["class"], ""), rec["day"])
                        broken = None
                if broken is not None and life["closed"] is not None:
                    away = float(round(life["closed"] - broken, 1))
                    if away > bounds.get(life["class"], 0):
                        bounds[life["class"]] = away
                        days[life["class"]] = max(days.get(life["class"], ""), rec["day"])
    out = {}
    for cls in sorted(set(samples) | set(bounds)):
        s = sorted(samples.get(cls, []))
        row = {"node_class": cls, "samples": len(s), "minimum_seconds": s[0] if s else None,
               "median_seconds": float(statistics.median(s)) if s else None, "maximum_seconds": s[-1] if s else None,
               "lower_bound_seconds": None if s else bounds.get(cls), "measured_on": days.get(cls),
               "value_status": "observed" if s else "guessed"}
        row["value_basis"] = ("%d breaking(s) followed by the next appearance, official recordings up to %s" % (len(s), row["measured_on"])
                              if s else "no breaking followed by the next appearance; a broken node was still away after %s s (official recordings up to %s); a lower bound, not used by the server" % (
                                  row["lower_bound_seconds"], row["measured_on"]))
        out[cls] = row
    return out


def csv_text(columns, rows):
    out = io.StringIO()
    w = csv.DictWriter(out, columns, lineterminator="\n")
    w.writeheader()
    for row in rows:
        w.writerow({k: "" if row[k] is None else row[k] for k in columns})
    return out.getvalue()


def tracked(path, columns):
    if not path.is_file():
        return {}
    with open(path, encoding="utf8", newline="") as f:
        return {tuple(r[c] for c in columns): r for r in csv.DictReader(f)}


def literal(value):
    if value in (None, ""):
        return "NULL"
    if isinstance(value, (int, float)):
        return repr(value)
    return "'" + str(value).replace("'", "''") + "'"


def migration(point_changes, point_gone, respawn_changes, respawn_gone, header):
    out = ["-- Generated by tools/gathering-stats/generate.py; not edited by hand (data/official-values/gathering/).\n--\n"]
    out += ["-- %s\n" % line for line in header] + ["\n"]
    if point_gone:
        keys = ", ".join("(%s, %s)" % (literal(a), literal(b)) for a, b in point_gone)
        out.append("DELETE FROM content.gathering_point_seen WHERE (level_path, actor_name) IN (%s);\n\n" % keys)
    if point_changes:
        out.append("INSERT INTO content.gathering_point_seen (%s) VALUES\n" % ", ".join(POINTS))
        out.append(",\n".join("    (%s, %s, %d, DATE %s, DATE %s, %s, %s)" % (
            literal(r["level_path"]), literal(r["actor_name"]), int(r["times_seen"]), literal(r["first_seen_on"]),
            literal(r["last_seen_on"]), literal(r["client_build"]), literal(r["row_basis"])) for r in point_changes))
        out.append("\nON CONFLICT (level_path, actor_name) DO UPDATE SET times_seen = excluded.times_seen, "
                   "first_seen_on = excluded.first_seen_on, last_seen_on = excluded.last_seen_on, "
                   "client_build = excluded.client_build, row_basis = excluded.row_basis;\n\n")
    if respawn_gone:
        out.append("DELETE FROM content.gathering_respawn_measured WHERE node_class IN (%s);\n\n" % ", ".join(literal(c) for c in respawn_gone))
    if respawn_changes:
        def num(v):
            return "NULL" if v in (None, "") else repr(float(v))
        out.append("INSERT INTO content.gathering_respawn_measured (%s) VALUES\n" % ", ".join(RESPAWN))
        out.append(",\n".join("    (%s, %d, %s, %s, %s, %s, %s, %s, %s)" % (
            literal(r["node_class"]), int(r["samples"]), num(r["minimum_seconds"]), num(r["median_seconds"]),
            num(r["maximum_seconds"]), num(r["lower_bound_seconds"]),
            "NULL" if not r["measured_on"] else "DATE " + literal(r["measured_on"]), literal(r["value_status"]),
            literal(r["value_basis"])) for r in respawn_changes))
        out.append("\nON CONFLICT (node_class) DO UPDATE SET samples = excluded.samples, minimum_seconds = excluded.minimum_seconds, "
                   "median_seconds = excluded.median_seconds, maximum_seconds = excluded.maximum_seconds, "
                   "lower_bound_seconds = excluded.lower_bound_seconds, measured_on = excluded.measured_on, "
                   "value_status = excluded.value_status, value_basis = excluded.value_basis;\n")
    return "".join(out).rstrip("\n") + "\n"


def used_numbers(root):
    """The numbers of the block taken here or on any other local branch (as tools/capture-content does)."""
    names = [p.name for p in (Path(root) / MIGRATIONS).glob("*.sql")]

    def git(*arguments):
        run = subprocess.run(["git", "-C", str(root), *arguments], capture_output=True, text=True, encoding="utf8")
        return run.stdout.splitlines() if run.returncode == 0 else []

    current = git("rev-parse", "--abbrev-ref", "HEAD")
    for branch in git("for-each-ref", "--format=%(refname:short)", "refs/heads"):
        if branch not in current:
            names += [n.rsplit("/", 1)[-1] for n in git("ls-tree", "--name-only", branch, MIGRATIONS + "/")]
    return {int(n[:4]) for n in names if n[:4].isdigit()}


def plan(root, summary=None):
    root = Path(root)
    folder = root / FOLDER
    if summary is None:
        path = folder / "recorded-nodes.json"
        if not path.is_file():
            return None
        summary = json.loads(path.read_text(encoding="utf8"))
    summary = checked(summary)
    points, types = snapshot(root, summary["build"])
    seen, lost = seen_points(summary, points, types)
    times = respawns(summary)
    point_rows = [seen[k] for k in sorted(seen)]
    respawn_rows = [times[k] for k in sorted(times)]
    files = {}
    texts = {"recorded-nodes.json": json.dumps(summary, indent=1) + "\n", "points-seen.csv": csv_text(POINTS, point_rows),
             "respawn.csv": csv_text(RESPAWN, respawn_rows)}
    for name, text in texts.items():
        path = folder / name
        if not path.is_file() or path.read_text(encoding="utf8") != text:
            files[path] = text
    old_points = tracked(folder / "points-seen.csv", ["level_path", "actor_name"])
    old_times = tracked(folder / "respawn.csv", ["node_class"])
    as_text = lambda columns, r: {c: "" if r[c] is None else str(r[c]) for c in columns}  # noqa: E731
    point_changes = [r for r in point_rows if old_points.get((r["level_path"], r["actor_name"])) != as_text(POINTS, r)]
    point_gone = sorted(k for k in old_points if k not in seen)
    respawn_changes = [r for r in respawn_rows if old_times.get((r["node_class"],)) != as_text(RESPAWN, r)]
    respawn_gone = sorted(k[0] for k in old_times if k[0] not in times)
    header = ["Gathering nodes in the official recordings (K285, K288): %d recording(s), client %s, %d node appearance(s)." % (
                  len(summary["recordings"]), summary["build"], sum(len(r["lives"]) for r in summary["recordings"])),
              "Points seen: %d (%d changed, %d gone); appearances in no sphere of a point of their type: %d." % (
                  len(point_rows), len(point_changes), len(point_gone), len(lost)),
              "Respawn: %d class(es), %d with samples (the server takes their median; the others keep the level's SpawnTime)." % (
                  len(respawn_rows), sum(1 for r in respawn_rows if r["samples"]))]
    changes = (point_changes, point_gone, respawn_changes, respawn_gone)
    report = "\n".join(["# Gathering nodes in the recordings: last run", "",
                        "Written by `tools/gathering-stats/generate.py`; never edited by hand.", ""]
                       + ["- " + h for h in header] + ["", "## Not matched", ""] + ["- " + x for x in lost or ["none"]]
                       + ["", "## Respawn", "", "| Class | Samples | Median s | Lower bound s | Status |", "|---|---|---|---|---|"]
                       + ["| %s | %d | %s | %s | %s |" % (r["node_class"], r["samples"], r["median_seconds"] or "",
                                                          r["lower_bound_seconds"] or "", r["value_status"]) for r in respawn_rows]) + "\n"
    if any(changes) or files:
        path = folder / "last-run.md"
        if not path.is_file() or path.read_text(encoding="utf8") != report:
            files[path] = report
    return {"files": files, "changes": changes, "header": header} if any(changes) or files else None


def run(root, summary=None, number=None, check=False):
    root = Path(root)
    work = plan(root, summary)
    if work is None or check:
        return [] if work is None else ["(not written)"]
    files = dict(work["files"])
    if any(work["changes"]):
        used = used_numbers(root)
        number = number or max((n for n in used if n in BLOCK), default=BLOCK.start) + 1
        if number not in BLOCK or number in used:
            raise InputError("migration number %d is taken or outside the block" % number)
        files[root / MIGRATIONS / ("%04d_gathering_observed.sql" % number)] = migration(*work["changes"], work["header"])
    for path, text in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf8", newline="\n")
    return sorted(str(p.relative_to(root)).replace("\\", "/") for p in files)


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--summary", type=Path)
    p.add_argument("--root", type=Path, default=HERE.parents[1])
    p.add_argument("--number", type=int)
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    try:
        summary = json.loads(a.summary.read_text(encoding="utf8")) if a.summary else None
        written = run(a.root, summary, a.number, a.check)
    except InputError as e:
        sys.exit("refused: %s. Nothing was written." % e)
    print("\n".join(written) or "no difference, nothing written")
    if a.check and written:
        sys.exit(1)


if __name__ == "__main__":
    main()

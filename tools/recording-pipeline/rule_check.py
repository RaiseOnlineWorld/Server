"""Measured monsters against the filling rule for unmeasured ones (K244 (3), K245 (4)).

The rule itself stands only in tools/capture-content/rules.py. A ratio above 1: the monster is stronger
than the rule. Ordinary monsters, elites and bosses are kept apart, so that a multiplier for bosses can be
judged; this file decides nothing. An elite is a monster with `npc_rank` 255, a boss one that our spawn
points name as final boss; both groups' names are `guessed` from those columns.
"""

import csv
import importlib.util
import statistics
from pathlib import Path

RULES = Path(__file__).resolve().parents[1] / "capture-content" / "rules.py"
ELITE = "255"
COUNTED = ("good", "rough")
KINDS = {"ordinary": "sıradan", "elite": "elit", "boss": "boss"}


def rule():
    spec = importlib.util.spec_from_file_location("capture_content_rules", RULES)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read(path):
    with open(path, encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def kind_of(monster, ranks, bosses):
    return "boss" if monster in bosses else "elite" if ranks.get(monster) == ELITE else "ordinary"


def rows(values, ranks, bosses, names):
    """One row per monster with a measured attack or defence. `values`: rows of monster-values.csv."""
    rules, by = rule(), {}
    for v in values:
        if v["confidence"] in COUNTED or v["column"] == "level":
            by.setdefault((v["npc_id"], v["builds"]), {})[v["column"]] = v
    levels = {m: int(c["level"]["value"]) for (m, _), c in sorted(by.items()) if "level" in c}
    out = []
    for (monster, builds), columns in sorted(by.items(), key=lambda x: (int(x[0][0]), x[0][1])):
        level = levels.get(monster)
        if level is None or not {"damage", "defense"} & set(columns):
            continue
        row = {"npc_id": monster, "name": names.get(monster, ""), "kind": kind_of(monster, ranks, bosses), "level": level,
               "builds": builds}
        for column, label in (("damage", "attack"), ("defense", "defence")):
            if column in columns:
                factor, exponent = rules.POWER[column]
                want = factor * level ** exponent
                row.update({label: int(columns[column]["value"]), label + "_rule": round(want),
                            label + "_ratio": round(int(columns[column]["value"]) / want, 2),
                            label + "_confidence": columns[column]["confidence"]})
        out.append(row)
    return out


def groups(table):
    """{kind: {"attack": (n, lowest, median, highest) or None, "defence": …}} for all three kinds."""
    out = {}
    for kind in KINDS:
        out[kind] = {}
        for label in ("attack", "defence"):
            ratios = [r[label + "_ratio"] for r in table if r["kind"] == kind and label + "_ratio" in r]
            out[kind][label] = (len(ratios), min(ratios), round(statistics.median(ratios), 2), max(ratios)) if ratios else None
    return out

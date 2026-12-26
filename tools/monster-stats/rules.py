"""How well a rule guesses a monster that was never seen: ours (K219, npc_stat.md section 7) and others.

    python rules.py      after monster_stats.py; reads measured/monster-values.csv

Every rule is judged by the factor between its guess and the measured value: the middle factor, and the
share of monsters within 1.5 times. A fitted rule is judged on each monster with that monster left out.
"""

import collections
import csv
import math
import statistics

import content
import export


def ours(column, level, hp):
    """The fill rule with the official level and, for the attack, the rule's own HP."""
    guess = {
        "maximum_health": math.exp(3.6048243724837485 + 0.09567952811008364 * level),
        "maximum_mana": math.exp(5.93664539759547 + 0.039707730391456114 * level),
        "defense": 272 * level / 49,
        "poison_resistance": 233 * level / 60}
    return hp * 1806 / 16480 if column == "damage" and hp else guess.get(column)


def line(points):
    n, sx, sy = len(points), sum(x for x, _ in points), sum(y for _, y in points)
    slope = (n * sum(x * y for x, y in points) - sx * sy) / (n * sum(x * x for x, _ in points) - sx * sx)
    return (sy - slope * sx) / n, slope


SHAPES = {"power of the level": math.log, "exponential in the level": float}


def judge(pairs):
    """(middle factor, share within 1.5 times, largest) of [(guess, measured)]."""
    f = [max(a / b, b / a) for a, b in pairs if a > 0 and b > 0]
    return round(statistics.median(f), 2), round(sum(x <= 1.5 for x in f) / len(f), 2), round(max(f), 1)


def left_out(points, shape):
    out = []
    for i, (level, value) in enumerate(points):
        rest = [(shape(lv), math.log(v)) for j, (lv, v) in enumerate(points) if j != i]
        a, b = line(rest)
        out.append((math.exp(a + b * shape(level)), value))
    return out


def rows():
    by = collections.defaultdict(dict)
    with open(export.FOLDER / "monster-values.csv", encoding="utf8", newline="") as f:
        for r in csv.DictReader(f):
            if r["confidence"] in ("good", "rough") and float(r["value"]) > 0:
                by[int(r["npc_id"])][r["column"]] = float(r["value"])
    ordinary = {m: v for m, v in by.items() if "level" in v and m // 1000 != 62}  # 62xxx: event monsters
    out, mine, status = [], content.table("monsters", "npc_id"), content.table("status", "value")
    for column in ("level", "maximum_health", "maximum_mana", "damage", "defense", "poison_resistance"):
        found = [(v["level"], v[column], v.get("maximum_health")) for v in ordinary.values() if column in v]
        if len(found) < 5:
            continue
        stored = [(row[column], v[column]) for m, v in ordinary.items() if column in v and (row := mine.get(m))
                  and row[column] and status.get("%d|%s" % (m, column), {}).get("value_status") == "guessed"]
        if stored:
            out.append((column, "our stored guesses", len(stored), "", *judge(stored)))
        points = [(a, b) for a, b, _ in found]
        if column == "level":
            continue
        out.append((column, "ours, from the official level", len(found), "",
                    *judge([(ours(column, lv, ours("maximum_health", lv, 0)), v) for lv, v, _ in found])))
        for name, shape in SHAPES.items():
            a, b = line([(shape(lv), math.log(v)) for lv, v in points])
            text = "%.4g x L^%.3f" % (math.exp(a), b) if shape is math.log else "%.4g x e^(%.4f L)" % (math.exp(a), b)
            out.append((column, name, len(found), text, *judge(left_out(points, shape))))
    return out


if __name__ == "__main__":
    print("| Column | Rule | Monsters | Fit | Middle factor | Within 1.5 x | Largest factor |\n|---|---|---|---|---|---|---|")
    for r in rows():
        print("| " + " | ".join(map(str, r)) + " |")

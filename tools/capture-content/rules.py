"""The filling rule for attack and defence of monsters nobody measured (K244 (3)). The one place it stands in.

Fitted over the monsters the recordings measured (tools/monster-stats, docs/phase-5/monster-stats-measured.md
section 5): attack over 24 of them, off by a factor of 1.38 in the middle; defence over 17, off by 1.1. It replaces
the rules r4 and r5 of docs/data/tables/npc_stat.md section 7. Every value it gives is `guessed`. A value that was
measured, has a source of its own or was fitted to recorded hits is never replaced.
"""

import csv
import math
from pathlib import Path

POWER = {"damage": (0.227, 2.10), "defense": (7.99, 0.98)}  # factor x level ^ exponent
TRAINING_DUMMIES = {505050, 505051, 505052}  # they never fight and keep their own values

# K355 (K357): the family estimates of tools/monster-family/estimate.py stand in front of the rule. They come as
# rows of this file of data/official-values; a measurement or a decision still wins over them.
ESTIMATES = "family-estimates.csv"
FAMILY_DAY = "2026-12-26"  # the decision K355; the status rows of family estimates carry it
# K400: the calibration of tools/monster-calibration (refitted from every measurement after each recording) stands in
# front of the family estimates and the rule. Its rows carry the day of the newest measurement the fit used.
CALIBRATED = "calibrated-values.csv"


def read_calibrated(path):
    """{(npc, column): (value, basis, day)} of calibrated-values.csv; {} without the file."""
    path = Path(path)
    if not path.is_file():
        return {}
    with open(path, encoding="utf8", newline="") as f:
        return {(int(r["npc_id"]), r["column_name"]): (int(r["value"]), r["basis"], r["day"]) for r in csv.DictReader(f)}


def read_estimates(path):
    """{(npc, column): (value, basis)} of family-estimates.csv; {} without the file."""
    path = Path(path)
    if not path.is_file():
        return {}
    with open(path, encoding="utf8", newline="") as f:
        return {(int(r["npc_id"]), r["column_name"]): (int(r["value"]), r["basis"]) for r in csv.DictReader(f)}


def value(column, level):
    factor, exponent = POWER[column]
    return math.trunc(factor * level ** exponent)


def fill(rows, stats, ruled, estimates=None, calibrated=None):
    """`rows` of monster-values.csv with the rule's values added. `ruled`: the cells that hold rule r2, r4 or r5.

    `estimates` (K355): {(npc, column): (value, basis)} of a guessed cell nobody measured; it stands in front of the
    rule (r2 has none of its own here: an HP cell changes only by an estimate). `calibrated` (K400): {(npc, column):
    (value, basis, day)}, in front of both. A measured or written value, a value with a source of its own (status
    other than guessed) and the training dummies are never touched."""
    out = {(r["npc_id"], r["column_name"]): r for r in rows}
    estimates = estimates or {}
    calibrated = calibrated or {}
    written = ("observed", "guessed", "confirmed")
    for npc, column in sorted(set(ruled) | set(estimates) | set(calibrated)):
        measured = out.get((npc, column))
        if npc in TRAINING_DUMMIES or measured and measured["status"] in written:
            continue
        hand = stats.get(npc, {}).get(column)
        if hand is None or hand[1] != "guessed":
            continue
        seen = measured and {k: measured[k] for k in ("value", "low", "high", "observations")}
        row = {"npc_id": npc, "column_name": column, "status": "guessed", "low": None, "high": None, "observations": 0,
               "capture_dates": "", "builds": "", "seen": seen, "hand_written_value": int(hand[0]), "hand_written_status": hand[1]}
        if (npc, column) in calibrated:
            value_, basis, day = calibrated[npc, column]
            out[npc, column] = {**row, "value": value_, "confidence": "calibrated", "basis": basis, "capture_dates": day}
        elif (npc, column) in estimates:
            estimate, basis = estimates[npc, column]
            out[npc, column] = {**row, "value": estimate, "confidence": "family", "basis": basis}
        elif column in POWER:
            level_row = out.get((npc, "level"))
            level = level_row["value"] if level_row and level_row["status"] in written else int(stats[npc]["level"][0])
            factor, exponent = POWER[column]
            out[npc, column] = {**row, "value": value(column, level), "confidence": "rule",
                                "basis": "%g x level^%.2f at level %d" % (factor, exponent, level)}
    return [out[key] for key in sorted(out)]

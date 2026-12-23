"""The filling rule for attack and defence of monsters nobody measured (K244 (3)). The one place it stands in.

Fitted over the monsters the recordings measured (tools/monster-stats, docs/phase-5/monster-stats-measured.md
section 5): attack over 24 of them, off by a factor of 1.38 in the middle; defence over 17, off by 1.1. It replaces
the rules r4 and r5 of docs/data/tables/npc_stat.md section 7. Every value it gives is `guessed`. A value that was
measured, has a source of its own or was fitted to recorded hits is never replaced.
"""

import math

POWER = {"damage": (0.227, 2.10), "defense": (7.99, 0.98)}  # factor x level ^ exponent
TRAINING_DUMMIES = {505050, 505051, 505052}  # they never fight and keep their own values


def value(column, level):
    factor, exponent = POWER[column]
    return math.trunc(factor * level ** exponent)


def fill(rows, stats, ruled):
    """`rows` of monster-values.csv with the rule's values added. `ruled`: the cells that hold rule r4 or r5."""
    out = {(r["npc_id"], r["column_name"]): r for r in rows}
    written = ("observed", "guessed", "confirmed")
    for npc, column in sorted(ruled):
        measured = out.get((npc, column))
        if npc in TRAINING_DUMMIES or measured and measured["status"] in written:
            continue
        row = out.get((npc, "level"))
        level = row["value"] if row and row["status"] in written else int(stats[npc]["level"][0])
        factor, exponent = POWER[column]
        seen = measured and {k: measured[k] for k in ("value", "low", "high", "observations")}
        out[npc, column] = {
            "npc_id": npc, "column_name": column, "value": value(column, level), "status": "guessed", "low": None, "high": None,
            "confidence": "rule", "observations": 0, "capture_dates": "", "builds": "",
            "basis": "%g x level^%.2f at level %d" % (factor, exponent, level),
            "seen": seen, "hand_written_value": int(stats[npc][column][0]), "hand_written_status": stats[npc][column][1]}
    return [out[key] for key in sorted(out)]

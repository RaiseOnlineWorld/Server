"""The per-monster file of a recording (the RE peer's raw summary) turned into measured values (K355, K357).

The file (`--session`): columns `npc_id,column_name,value,observations,capture_date,build,difficulty`.
- `column_name`: `level` (optional), `max_hp`, `hit_on_player:basic`, `hit_on_player:skill:<iNum>`, `hit_by_player:<iNum|basic>`;
- `value`: the median of the hits (of max_hp: the value);
- `observations`: `min/max/count`, then the hit kind as free text;
- `difficulty`: empty in the open world, `easy`, `medium`, ... inside a dungeon.
The character (`--player-stats`): `capture_date,build,difficulty,level,class,attack,defence,...`.

The hits are solved backwards with the forms tools/monster-stats fitted K244 (3) with
(docs/phase-5/monster-stats-measured.md section 2; tools/monster-stats/formulas.py):
- a monster's swing: hitB = attack x 200 // (defence + 240); a normal hit is trunc(0.85 hitB + 0.3 r), r in 0..hitB,
  so 0.85 to 1.15 hitB with its middle at hitB; a great success x 1.5, so the largest hit is at most 1.725 hitB;
- an own plain hit: hitB = attack x 200 // (defence + 240); trunc(0.3 r + 0.85 hitB), r in 0..trunc(0.2 hitB),
  so 0.85 to 0.91 hitB with its middle at 0.88 hitB; a hit of 0 is a miss. A weapon's element adds to it and is
  not in the file: the defence is solved as if the weapon had none (the basis says so).
The file carries only the median, the smallest, the largest and the count, not every hit, so a solved value is never
`good` (that needs the likelihood of every hit): it is `rough`, with its interval; under 5 hits it is `only seen`
(the rule of tools/monster-stats). A dungeon row keeps its difficulty: it is never mixed with the open world.
"""

import collections
import math
import re

OPEN_WORLD = ("", "open", "none", "field", "conquest")  # conquest: Isle of Conquest (Death Valley), an open map
FEW = 5  # under this many hits: only seen (tools/monster-stats)
OFFSET = 240  # hitB's defence offset (docs/phase-5/monster-stats-measured.md 2.1)
NORMAL_LOW, NORMAL_HIGH, GREAT = 0.85, 1.15, 1.5  # a monster's swing
OWN_LOW, OWN_HIGH, OWN_MIDDLE = 0.85, 0.91, 0.88  # an own plain hit
OBSERVED = re.compile(r"^\s*(\d+)\s*/\s*(\d+)\s*/\s*(\d+)\s*(.*)$")


class SessionError(Exception):
    """A row the adapter refuses."""


def observations(text):
    """(smallest, largest, count, kind) of `min/max/count kind`."""
    m = OBSERVED.match(text or "")
    if not m:
        raise SessionError("observations %r is not min/max/count" % text)
    return int(m.group(1)), int(m.group(2)), int(m.group(3)), m.group(4).strip()


def hit_base(attack, defence):
    return attack * 200 // (defence + OFFSET)


def attacks_for(hb_low, hb_high, defence):
    """The attacks whose hitB lies in [hb_low, hb_high] against `defence`."""
    if hb_high < hb_low or hb_high < 1:
        return []
    low = max(1, math.ceil(hb_low * (defence + OFFSET) / 200) - 1)
    high = (hb_high + 1) * (defence + OFFSET) // 200 + 1
    return [a for a in range(low, high + 1) if hb_low <= hit_base(a, defence) <= hb_high]


def monster_attack(median, smallest, largest, defence):
    """(attack, low, high) of a monster from its hits on a character of `defence`, or None."""
    hb_low = max(1, math.ceil(largest / (NORMAL_HIGH * GREAT)))
    hb_high = math.floor((smallest + 1) / NORMAL_LOW)
    best = min(max(round(median), hb_low), hb_high)
    found = attacks_for(hb_low, hb_high, defence)
    middle = attacks_for(best, best, defence)
    if not found or not middle:
        return None
    return middle[(len(middle) - 1) // 2], found[0], found[-1]


def defences_for(hb_low, hb_high, attack):
    """The defences whose hitB against `attack` lies in [hb_low, hb_high]."""
    if hb_high < hb_low or hb_low < 1:
        return []
    top = attack * 200 // hb_low - OFFSET + 1
    return [d for d in range(max(0, attack * 200 // (hb_high + 1) - OFFSET - 1), top + 1)
            if hb_low <= hit_base(attack, d) <= hb_high]


def monster_defence(median, smallest, largest, attack):
    """(defence, low, high) of a monster from the character's plain hits of `attack` on it, or None."""
    smallest = smallest if smallest > 0 else None  # a 0 is a miss
    hb_low = max(1, math.ceil(largest / OWN_HIGH))
    hb_high = math.floor((smallest + 1) / OWN_LOW) if smallest else hb_low * 2
    best = min(max(round(median / OWN_MIDDLE), hb_low), hb_high)
    found, middle = defences_for(hb_low, hb_high, attack), defences_for(best, best, attack)
    if not found or not middle:
        return None
    return middle[(len(middle) - 1) // 2], found[0], found[-1]


def player_row(players, capture_date, build, difficulty):
    """The character's stat state of a capture (docs/phase-9/k357-data/k357-player-stats.csv: one row per state of
    the stat panel, zone TCP 0x13/02; `attack` = total_atack_power, `defence` = total_defanse). The file names the
    client version, not the data build, so the capture date and difficulty choose the rows. A summary of hits has no
    time, so a fight cannot be matched to the state of its moment: the dominant state (the most frequent attack and
    defence pair) of the capture stands for all, and a capture without a row is refused."""
    found = [p for p in players if p["capture_date"] == capture_date and (p.get("difficulty") or "") == difficulty]
    found = found or [p for p in players if p["capture_date"] == capture_date]
    if not found:
        raise SessionError("no character stats for the capture of %s (build %s)" % (capture_date, build))
    states = collections.Counter((p["attack"], p["defence"]) for p in found)
    (attack, defence), _ = states.most_common(1)[0]
    return next(p for p in found if (p["attack"], p["defence"]) == (attack, defence))


def derive(rows, players):
    """(values, skills, listed): values in the columns of tools/monster-stats/measured/monster-values.csv plus
    `difficulty`; skill hits in the columns of monster-skills.csv; listed: rows used for nothing, with the reason."""
    values, skills, listed = [], [], []
    for r in rows:
        npc, column, difficulty = int(r["npc_id"]), r["column_name"], (r.get("difficulty") or "").strip().lower()
        smallest, largest, count, kind = observations(r["observations"])
        median = float(r["value"])
        common = {"npc_id": npc, "capture_dates": r["capture_date"], "builds": r["build"],
                  "difficulty": "" if difficulty in OPEN_WORLD else difficulty}
        confidence = "only seen" if count < FEW else "rough"
        if column == "level":
            values.append({**common, "column": "level", "value": int(median), "low": smallest, "high": largest,
                           "observations": count, "confidence": "good" if smallest == largest else "rough",
                           "basis": "read from the spawn entry (%s)" % (kind or "spawn")})
        elif column == "max_hp":
            values.append({**common, "column": "maximum_health", "value": int(median), "low": smallest, "high": largest,
                           "observations": count, "confidence": "good" if smallest == largest else "rough",
                           "basis": "read from the replicated MaxHp (%s)" % (kind or "spawn")})
        elif column == "hit_on_player:basic":
            p = player_row(players, r["capture_date"], r["build"], difficulty)
            solved = monster_attack(median, smallest, largest, int(p["defence"]))
            if solved is None:
                listed.append((npc, column, "no attack gives these hits at defence %s" % p["defence"]))
                continue
            values.append({**common, "column": "damage", "value": solved[0], "low": solved[1], "high": solved[2],
                           "observations": count, "confidence": confidence,
                           "basis": "solved from the median %g, smallest %d, largest %d of its hits on a character of defence %s "
                                    "(hitB = attack x 200 / (defence + 240), 0.85 to 1.15, great x 1.5)" % (
                                        median, smallest, largest, p["defence"])})
        elif column.startswith("hit_on_player:skill:"):
            skills.append({**common, "skill_id": column.rsplit(":", 1)[1], "first_damage": "%d to %d" % (round(median), round(median)),
                           "tick_damage": "", "observations": count, "range": "%d to %d" % (smallest, largest)})
        elif column == "hit_by_player:basic":
            p = player_row(players, r["capture_date"], r["build"], difficulty)
            solved = monster_defence(median, smallest, largest, int(p["attack"]))
            if solved is None:
                listed.append((npc, column, "no defence gives these hits at attack %s" % p["attack"]))
                continue
            values.append({**common, "column": "defense", "value": solved[0], "low": solved[1], "high": solved[2],
                           "observations": count, "confidence": confidence,
                           "basis": "solved from the median %g, smallest %d, largest %d of plain hits of a character of attack %s "
                                    "(hitB = attack x 200 / (defence + 240), 0.85 to 0.91; a weapon element taken as none)" % (
                                        median, smallest, largest, p["attack"])})
        elif column.startswith("hit_by_player:"):
            listed.append((npc, column, "a skill's hit on the monster: its percent and element are not solved here"))
        else:
            raise SessionError("column_name %r" % column)
    return values, skills, listed


MEASURED_COLUMNS = ("npc_id", "column", "value", "low", "high", "observations", "confidence", "basis", "capture_dates", "builds")


def measured_rows(values):
    """The open-world values in the columns tools/capture-content/generate.py --monsters reads; a dungeon row (a
    difficulty) is never among them: one npc_stat row cannot hold an easy and a medium value."""
    return [{k: v[k] for k in MEASURED_COLUMNS} for v in values if not v["difficulty"]]


def native(rows):
    """Rows of a tools/monster-stats measured file (`npc_id,column,value,low,high,observations,confidence,basis,
    capture_dates,builds[,difficulty]`, as docs/phase-9/k357-data/k357-monster-values.csv) as values of `derive`."""
    out = []
    for r in rows:
        difficulty = (r.get("difficulty") or "").strip().lower()
        out.append({"npc_id": int(r["npc_id"]), "column": r["column"], "value": int(float(r["value"])),
                    "low": r["low"], "high": r["high"], "observations": int(r["observations"] or 0),
                    "confidence": r["confidence"], "basis": r["basis"], "capture_dates": r["capture_dates"],
                    "builds": r["builds"], "difficulty": "" if difficulty in OPEN_WORLD else difficulty})
    return out


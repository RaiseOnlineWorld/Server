"""The level gate: from which level difference on a monster stops giving gold and exp.

User's decision (2026-12-22): a kill without a box, or with a box that has not even gold in it, says
nothing about chances and stays out of every rate. The cut is made by its cause: per monster the
character level from which the looted boxes hold no gold. Everything behind the gate goes into a table
of its own. A looted box without gold at a level that should still give some is a FINDING: listed, kept.
Difference = character level - monster level (official level where the traffic gave it); the character's
level is the one before the level-up the kill itself brings.
"""

import collections

FULL_LIFE = 29.0  # s: an untouched box with something in it lives 29.8 to 30.5 s (2026-12-22)
GAP = 30  # crates/ro-game/src/loot/roll.rs GOLD_LEVEL_GAP: no gold above monster level + 30


def official_levels(sessions):
    """monster -> level of the spawn records; a monster seen with two levels is left out."""
    seen = collections.defaultdict(set)
    for s in sessions:
        for m, level in s.get("monster_levels", {}).items() if s["counted"] else ():
            seen[int(m)].add(level)
    return {m: levels.pop() for m, levels in seen.items() if len(levels) == 1}


def find_gates(kills, levels):
    """{(monster, build): gate}: `last_gold`, `first_none` (character levels) and `from_level`, or None.

    `kills`: dicts with monster, build, level, view, gold, life. A box that vanished at once counts as
    one without gold. Without any gold seen the gap rule decides."""
    by = collections.defaultdict(lambda: {"gold": set(), "none": set()})
    for k in kills:
        if (k["view"] != "unknown" or vanished(k)) and k["level"] is not None:
            by[k["monster"], k["build"]]["gold" if k["gold"] else "none"].add(k["level"])
    out = {}
    for key, seen in by.items():
        last = max(seen["gold"], default=None)
        level = levels.get(key[0])
        if last is not None:
            above = [x for x in seen["none"] if x > last]
            start, how = (min(above), "measured") if above else (None, "not reached")
        elif level is not None and any(x > level + GAP for x in seen["none"]):
            start, how = min(x for x in seen["none"] if x > level + GAP), "no gold seen at all; the +%d rule" % GAP
        else:
            start, how = None, "no gold seen at all"
        out[key] = {"last_gold": last, "first_none": start, "how": how}
    return out


def place(kill, gates):
    """"counted", "behind" the gate, or "finding" (a looted box without gold before the gate)."""
    gate = gates.get((kill["monster"], kill["build"]))
    if gate is None or kill["level"] is None:
        return "counted"
    if gate["first_none"] is not None and kill["level"] >= gate["first_none"]:
        return "behind"
    if gate["first_none"] is not None and gate["last_gold"] is not None and kill["level"] > gate["last_gold"]:
        return "behind"  # between the last gold and the first box without: never looted, so unknown
    return "finding" if kill["view"] != "unknown" and not kill["gold"] else "counted"


def vanished(kill):
    """A box nobody touched that was gone long before its time (seen: 0.1 to 1.0 s): the server removes
    an empty box at once. guessed: that it was empty; every such box stood behind a gate."""
    return kill["view"] == "unknown" and kill["life"] is not None and kill["life"] < FULL_LIFE


def our_rule(character, monster_level, column):
    """Whether our server gives gold: roll.rs `gold_part` (the column, then the gap)."""
    if character is None or monster_level is None:
        return None
    return (not column or column < 1 or character <= column) and character <= monster_level + GAP


def pairs(kills, levels, content):
    """Per monster and character level: what the official server gave and what ours would give."""
    rows = {}
    for k in kills:
        if k["level"] is None:
            continue
        r = rows.setdefault((k["monster"], k["level"], k["build"]), collections.Counter())
        r["kills"] += 1
        r["exp"] += bool(k["exp"])
        if k["view"] == "unknown":
            r["vanished_at_once" if vanished(k) else "never_looted"] += 1
        else:
            r["gold" if k["gold"] else "no_gold"] += 1
            r["items_no_gold"] += bool(k["items"]) and not k["gold"]
            r["empty"] += not k["items"] and not k["gold"]
    out = []
    for (m, level, build), r in sorted(rows.items()):
        ours = content.monsters.get(m, {})
        official = levels.get(m)
        used = official if official is not None else ours.get("level")
        measured = None if not r["gold"] + r["no_gold"] else bool(r["gold"])
        rule = our_rule(level, ours.get("level"), ours.get("maximum_gold_drop_level"))
        gap = our_rule(level, used, None)
        out.append({"monster_id": m, "monster": content.monster_name(m), "build": build, "monster_level_official": official,
                    "monster_level_ours": ours.get("level"), "character_level": level,
                    "difference": None if used is None else level - used,
                    **{x: r[x] for x in ("kills", "gold", "no_gold", "empty", "items_no_gold", "vanished_at_once", "never_looted", "exp")},
                    "official_gives_gold": measured, "ours_gives_gold": rule, "gap_rule_alone": gap,
                    "same": None if measured is None or rule is None else measured == rule})
    return out


def limit_rows(kills, levels, content):
    """The highest character level that still gets gold, per monster and newest build (a box that vanished at
    once counts as one without gold). `value` is the lowest limit the kills allow, never a guess between."""
    seen = collections.defaultdict(lambda: {"gold": collections.Counter(), "none": collections.Counter(), "dates": set()})
    newest = {}
    for k in kills:
        if k["level"] is not None and (k["view"] != "unknown" or vanished(k)):
            one = seen[k["monster"], k["build"]]
            one["gold" if k["gold"] else "none"][k["level"]] += 1
            one["dates"].add(k["start"][:10])
            newest[k["monster"]] = max(k["build"], newest.get(k["monster"], k["build"]))
    out = []
    for (monster, build), one in sorted(seen.items()):
        if build != newest[monster] or not one["gold"]:
            continue
        low = max(one["gold"])
        above = [x for x in one["none"] if x > low]
        high = min(above) - 1 if above else None
        ours = content.monsters.get(monster, {}).get("maximum_gold_drop_level")
        level = levels.get(monster)
        basis = "gold up to character level %d, none from %s" % (low, high + 1 if above else "any level seen")
        if high is not None and level is not None and high >= level + GAP:
            basis += "; monster level %d + %d explains the cut too, the column may be higher" % (level, GAP)
        out.append({"npc_id": monster, "monster": content.monster_name(monster), "column": "maximum_gold_drop_level",
                    "value": low, "low": low, "high": high, "observations": sum(one["gold"].values()) + sum(one["none"].values()),
                    "confidence": "only seen" if high is None else "good" if low == high else "rough", "basis": basis,
                    "capture_dates": ";".join(sorted(one["dates"])), "builds": build, "ours": ours,
                    "ours_contradicted": ours is not None and ours >= 1 and (ours < low or high is not None and ours > high)})
    return out

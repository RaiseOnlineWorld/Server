"""Chances of the list entries from the recording summary. Pure: no files, no output.

Per (monster, list entry): the chance of 10,000 that the entry fires, without premium. A box counts for an entry
only when it was looted and could have shown every item the entry can give (its `unseen` holds none of them); it
is a find when it holds an item that only this entry of the monster can give. An item two entries of a monster
can give is never counted for either (the box cannot tell them apart); the boxes are named in the warning. The
premium's drop percent is a percentage of the slot chance, added (docs/data/tables/monster_drop_slot.md 2c), so
the measured rate is divided by (100 + percent) / 100. Boxes of an unknown premium are not counted.

Pooling (the rule of tools/drop-tables/drop_values.py): the same item or group on several monsters is counted
together when the counts do not contradict one common chance (chi-square, 5 % level, drawn with a fixed seed). A
monster whose own count differs from the others' (exact test, 5 %) keeps its own count. guessed: one common
chance per item or group.

Per (group, item): the part of the group's fires that gave the item, over every monster whose list names the
group: the member's share of the group's 10,000-cell lottery (docs/data/tables/monster_drop_group_item.md 2c).
A fired slot whose cell is empty gives nothing and looks like a slot that did not fire, so the measured slot
chance already holds the empty cells: measured shares fill all 10,000 cells. A group's weights are written only
when every member of it is measured (good or rough): a part of the members alone would not fill the lottery.
The weights of one group depend on each other, so every member takes the group's weakest status (K266 (2)).

Confidence (tools/drop-tables/drop_values.py, data/official-values/README.md):
    good       5 or more finds, an interval of at most +/- 25 % of the value, no warning; status observed
    rough      2 or more finds that miss one of these; status guessed, with its interval
    only seen  one find; listed, never written
    not seen   none; listed, never written: the entry keeps no chance (it does not drop)
"""

import collections
import math
import random
from collections import Counter, defaultdict

Z = 1.959964  # 95 %
PRECISION = 0.25
ENOUGH = 5
SCALE = 10_000
LEVEL, ROUNDS = 0.05, 4000
GOOD, ROUGH, ONCE, NONE = "good", "rough", "only seen", "not seen"
STATUS = {GOOD: "observed", ROUGH: "guessed"}
WRITTEN = (GOOD, ROUGH)
# The copy's placeholder weights (tools/ro-import/src/drops/seed.rs, placeholder_member_weight).
MEMBERS_READ, EQUAL_WEIGHT = 251, 1


def wilson(k, n, z=Z):
    if not n:
        return 0.0, 1.0
    p, z2 = k / n, z * z
    mid = (p + z2 / (2 * n)) / (1 + z2 / n)
    half = z * math.sqrt(p * (1 - p) / n + z2 / (4 * n * n)) / (1 + z2 / n)
    return (0.0 if k == 0 else mid - half), (1.0 if k == n else mid + half)


def boxes_needed(p, precision=PRECISION):
    """Boxes for a 95 % interval of about +/- precision x p."""
    return math.ceil(Z * Z * (1 - p) / (p * precision * precision)) if 0 < p < 1 else None


def confidence(k, value, low, high, warnings):
    if not k:
        return NONE
    if k == 1:
        return ONCE
    if k >= ENOUGH and (high - low) / 2 <= PRECISION * value and not warnings:
        return GOOD
    return ROUGH


def scaled(k, n, factor):
    """(value, low, high) of 10,000 with the premium factor taken out."""
    low, high = wilson(k, n)
    return tuple(min(SCALE, round(SCALE * x / factor)) for x in ((k / n if n else 0.0), low, high))


def equal(counts):
    """Whether [(k, n)] can come from one common chance, and the level."""
    counts = [(k, n) for k, n in counts if n]
    hits, total = sum(k for k, _ in counts), sum(n for _, n in counts)
    if len(counts) < 2 or hits in (0, total):
        return True, 1.0

    def distance(ks):
        return sum((k - n * hits / total) ** 2 / n for k, (_, n) in zip(ks, counts))

    owner = [i for i, (_, n) in enumerate(counts) for _ in range(n)]
    seen, rng, above = distance([k for k, _ in counts]), random.Random(1), 0
    for _ in range(ROUNDS):
        drawn = collections.Counter(rng.sample(owner, hits))
        above += distance([drawn[i] for i in range(len(counts))]) >= seen - 1e-9
    return above / ROUNDS >= LEVEL, above / ROUNDS


def against_rest(k, n, all_k, all_n):
    """The level of one monster's count against the others' (two-sided, exact); 1.0 without others."""
    rest_k, rest_n = all_k - k, all_n - n
    if not n or not rest_n:
        return 1.0
    ways = [math.comb(n, i) * math.comb(rest_n, all_k - i) for i in range(max(0, all_k - rest_n), min(n, all_k) + 1)]
    own = math.comb(n, k) * math.comb(rest_n, rest_k)
    return sum(w for w in ways if w <= own) / sum(ways)


def counted(boxes):
    """The boxes a chance can use: looted, of a known premium."""
    return [b for b in boxes if b["looted"] and b["drop_percent"] is not None]


def owners(lists, monster):
    """item -> the slots of the monster that can give it."""
    out = defaultdict(set)
    for e in lists.entries.get(monster, []):
        for item in lists.items_of(e):
            out[item].add(e.slot)
    return out


def own_cells(lists, boxes):
    """Per (monster, entry) the own count, and the group fires for member_rows."""
    by_monster = defaultdict(list)
    for b in boxes:
        by_monster[b["monster"]].append(b)
    cells, fires = [], defaultdict(list)
    for monster in sorted(by_monster):
        entries = lists.entries.get(monster, [])
        usable = counted(by_monster[monster])
        who = owners(lists, monster)
        for e in entries:
            items = lists.items_of(e)
            shown = [b for b in usable if not items.intersection(b["unseen"])]
            k, ambiguous, doubles = 0, 0, 0
            for b in shown:
                own = [i for i, _ in b["items"] if i in items and who[i] == {e.slot}]
                if own:
                    k += 1
                    if e.group_id is not None:
                        doubles += len(set(own)) > 1
                        fires[e.group_id].append((monster, sorted(set(own))))
                elif any(i in items for i, _ in b["items"]):
                    ambiguous += 1
            cells.append({
                "entry": e, "kills": len(by_monster[monster]), "boxes": len(usable), "n": len(shown), "k": k,
                "factor_sum": sum((100 + b["drop_percent"]) / 100 for b in shown),
                "days": {b["day"] for b in shown}, "ambiguous": ambiguous, "doubles": doubles,
                "empty_group": e.group_id is not None and not items})
    return cells, fires


def entry_rows(lists, boxes):
    """One row per entry of every monster with a kill, pooled where the rule allows; and the group fires."""
    cells, fires = own_cells(lists, boxes)
    # cells that may pool: the entry alone names its item or group in the monster's list, nothing ambiguous
    by_name = defaultdict(list)
    for c in cells:
        if c["n"] and not c["ambiguous"]:
            by_name[c["entry"].names()].append(c)
    rows = []
    for c in cells:
        e = c["entry"]
        same = [x for x in by_name.get(e.names(), []) if x is not c]
        used, pooled, level_p = [c], "no", None
        if same and c in by_name[e.names()]:
            group = [c, *same]
            alike, level_p = equal([(x["k"], x["n"]) for x in group])
            apart = against_rest(c["k"], c["n"], sum(x["k"] for x in group), sum(x["n"] for x in group))
            if alike and apart >= LEVEL:
                used = group
                pooled = "over %d monsters (one common chance not contradicted, p = %.3f)" % (len(group), level_p)
            else:
                pooled = "no: %s (p = %.3f)" % (
                    "the monsters differ" if not alike else "this monster's own count differs from the others'",
                    level_p if not alike else apart)
        k, n = sum(x["k"] for x in used), sum(x["n"] for x in used)
        factor = sum(x["factor_sum"] for x in used) / n if n else 1.0
        chance, low, high = scaled(k, n, factor)
        warnings = [text for text, true in (
            ("%d box(es) held an item another entry of this monster gives too" % c["ambiguous"], c["ambiguous"] > 0),
            ("%d box(es) held two members of the group" % c["doubles"], c["doubles"] > 0),
            ("the group has no member in the pool list", c["empty_group"])) if true]
        level = confidence(k, chance, low, high, warnings)
        rows.append({
            "npc_id": e.monster, "list_entry_id": e.entry_id, "slot_number": e.slot, "item_id": e.item_id,
            "drop_group_id": e.group_id, "kills": c["kills"], "boxes": c["boxes"], "boxes_counted": c["n"],
            "found": c["k"], "pooled_boxes": n, "pooled_found": k, "pooled": pooled,
            "chance": chance if level in WRITTEN else None, "seen_chance": chance if k else None,
            "low": low, "high": high, "confidence": level, "status": STATUS.get(level, ""),
            "premium_factor": round(factor, 4), "warning": "; ".join(warnings),
            "days": sorted(set().union(*(x["days"] for x in used))),
            "more_boxes": max(0, (boxes_needed(k / n) or 0) - n) if n and 0 < k < n else None})
    return rows, fires


def placeholder_weight(index, count):
    """The weight the copy gives member `index` (from 0) of a group of `count` members."""
    read = min(count, MEMBERS_READ)
    if index >= read or not read:
        return EQUAL_WEIGHT
    return SCALE // read + (1 if index < SCALE % read else 0)


def filled(shares):
    """Weights of 10,000 cells in all from the counts, by largest remainder (ties: member order)."""
    total = sum(shares)
    if not total:
        return [0] * len(shares)
    exact = [SCALE * s / total for s in shares]
    out = [math.floor(x) for x in exact]
    for i in sorted(range(len(out)), key=lambda i: (-(exact[i] - out[i]), i))[:SCALE - sum(out)]:
        out[i] += 1
    return out


def member_rows(lists, fires):
    """One row per member of every group that fired at least once in a counted box."""
    rows = []
    for group in sorted(fires):
        found = fires[group]
        total = len(found)
        given = Counter(i for _, own in found for i in own)
        monsters = sorted({m for m, _ in found})
        members = lists.members.get(group, [])
        levels = []
        for m in members:
            k = given.get(m.item_id, 0)
            low, high = wilson(k, total)
            levels.append(confidence(k, k / total, low, high, []))
        complete = bool(members) and all(level in WRITTEN for level in levels)
        # the weights depend on each other: the group takes its weakest status (K266 (2))
        weakest = STATUS[ROUGH] if ROUGH in levels else STATUS[GOOD]
        weights = filled([given.get(m.item_id, 0) for m in members])
        for index, (m, level, weight) in enumerate(zip(members, levels, weights)):
            k = given.get(m.item_id, 0)
            low, high = wilson(k, total)
            rows.append({
                "drop_group_id": group, "member_number": m.member_number, "pool_entry_id": m.pool_entry_id,
                "item_id": m.item_id, "members": len(members), "fires": total, "found": k,
                "old_weight": placeholder_weight(index, len(members)),
                "weight": weight if complete else None, "seen_weight": round(SCALE * k / total) if k else None,
                "low": round(SCALE * low), "high": round(SCALE * high), "confidence": level,
                "status": weakest if complete else "",
                "whole_group": "measured" if complete else "not every member measured: weights listed, not written",
                "monsters": monsters})
    return rows


def outside_rows(lists, boxes):
    """Items in looted boxes that no list entry of the monster can give: reported, never imported."""
    out = Counter()
    for b in boxes:
        candidates = lists.candidates(b["monster"])
        for item, _ in b["items"]:
            if item not in candidates:
                out[b["monster"], item] += 1
    return [{"npc_id": m, "item_id": i, "boxes_with": n} for (m, i), n in sorted(out.items())]


def monster_rows(lists, boxes, behind, entries):
    """Per monster with kills: kills, boxes, gold, items seen, entries measured or not."""
    by_monster = defaultdict(list)
    for b in boxes:
        by_monster[b["monster"]].append(b)
    gated = dict(behind)
    out = []
    for monster in sorted(set(by_monster) | set(gated)):
        mine = by_monster.get(monster, [])
        looted = [b for b in mine if b["looted"]]
        gold = [b["gold"] for b in looted if b["gold"]]
        rows = [r for r in entries if r["npc_id"] == monster]
        out.append({
            "npc_id": monster, "kills": len(mine), "behind_gate": gated.get(monster, 0), "boxes": len(looted),
            "boxes_with_items": sum(bool(b["items"]) for b in looted),
            "gold_boxes": len(gold), "gold_min": min(gold, default=None), "gold_max": max(gold, default=None),
            "gold_mean": round(sum(gold) / len(gold), 1) if gold else None,
            "items_seen": len({i for b in looted for i, _ in b["items"]}),
            "entries": len(lists.entries.get(monster, [])),
            "measured": sum(r["confidence"] in WRITTEN for r in rows),
            "seen_once": sum(r["confidence"] == ONCE for r in rows),
            "not_seen": sum(r["confidence"] == NONE for r in rows)})
    return out

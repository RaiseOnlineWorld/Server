"""Rates and comparisons from the session summaries of drop_session.py. Pure: no files, no output.

One group is (monster, premium, build): sessions of different premium or build are never mixed. A rate
is k of n, where n is only the looted boxes in which the item COULD have been seen: every box opened by
hand, and of those a pet or auto-loot emptied the ones whose filter lets the item through.
"""

import collections
import math
import statistics

import drop_exp
import drop_gate
from loot_filter import lets_through

Z = 1.959964  # 95 %
PRECISION = 0.25  # a rate counts as measured when its interval is at most a quarter of it wide on each side


def wilson(k, n, z=Z):
    if not n:
        return 0.0, 1.0
    p, z2 = k / n, z * z
    mid = (p + z2 / (2 * n)) / (1 + z2 / n)
    half = z * math.sqrt(p * (1 - p) / n + z2 / (4 * n * n)) / (1 + z2 / n)
    return (0.0 if k == 0 else mid - half), (1.0 if k == n else mid + half)


def boxes_needed(p, precision=None):
    """Boxes for a 95 % interval of about +/- precision x p (normal approximation)."""
    precision = precision or PRECISION
    return math.ceil(Z * Z * (1 - p) / (p * precision * precision)) if 0 < p <= 1 else None


def poisson_low(k, mean):
    """P(X <= k) for a Poisson count."""
    return sum(math.exp(-mean + i * math.log(mean) - math.lgamma(i + 1)) for i in range(k + 1)) if mean else 1.0


def dedupe(sessions):
    """Marks a session whose server datagrams another session has too: the longer one is counted.

    A counted recording wins over one that could not be counted."""
    order = sorted(sessions, key=lambda s: (not s.get("counted"), -s.get("datagrams", 0), s["file"], s["number"]))
    kept, seen = [], {}
    for s in order:
        twin = next((seen[h] for h in s["sketch"] if h in seen), None)
        if twin and s["server"] == twin["server"]:
            s.update(counted=False, duplicate=True, why="the same session as %s #%d" % (twin["file"], twin["number"]))
            continue
        kept.append(s)
        seen.update((h, s) for h in s["sketch"])
    return kept


def level_at(session, t):
    """The character's level just before a time: a kill counts with the level before its own level-up
    (its exp arrives in the frame of the level-up). None when the recording does not say."""
    level = session.get("level")
    for at, new in session["levels"]:
        if at >= t:
            break
        level = new
    return level


def last(changes, t):
    """The value in force at `t`; the first one also holds before it is announced."""
    value = changes[0][1] if changes else None
    for at, new in changes:
        if at <= t:
            value = new
    return value


def exp_jumps(session):
    """Every change of a monster's exp per kill inside a session, with the cause the traffic shows."""
    seen, out = {}, []
    full = collections.defaultdict(int)
    kills = sorted((b["killed"], b["monster"], b["exp"]) for b in session["boxes"] if b["own"] and b["exp"] is not None)
    for t, m, exp in kills:
        full[m, level_at(session, t)] = max(full[m, level_at(session, t)], exp)
    for t, m, exp in kills:
        old = seen.get(m)
        seen[m] = (t, exp)
        if old is None or old[1] == exp:
            continue
        before, after = level_at(session, old[0]), level_at(session, t)
        if before != after:
            why = "level %s to %s" % (before, after)
            if exp < full[m, after]:
                why += ", and the kill was shared (guessed)"
        else:
            why = "same level: a part of the damage was somebody else's (guessed)"
        out.append({"t": t, "monster": m, "from": old[1], "to": exp, "why": why})
    return out


class Group:
    """All own kills of one monster under one premium and one build."""

    def __init__(self, key):
        self.monster, self.premium, self.build = key
        self.boxes, self.sessions, self.levels = [], set(), collections.Counter()
        self.exp = collections.defaultdict(collections.Counter)

    def looted(self):
        return [b for b in self.boxes if b["view"] != "unknown"]

    def kills(self):
        return len(self.boxes)


def own_kills(sessions):
    """Every own box as one flat record with what held at that moment."""
    out = []
    for s in sessions:
        if not s["counted"]:
            continue
        for b in s["boxes"]:
            if b["own"] and b["monster"] is not None:
                out.append({**b, "level": level_at(s, b["killed"]), "filter": last(s["filters"], b["t"]),
                            "session": s["id"], "start": s["start"], "premium": s["premium"], "build": s["build"]})
    return out


def groups(sessions, content):
    """(groups by (monster, premium, build), kills behind the gate, findings, gates).

    A kill without a box is left out of everything here (user, 2026-12-22); the report counts it."""
    kills, levels = own_kills(sessions), drop_gate.official_levels(sessions)
    known = {m: levels.get(m, r["level"]) for m, r in content.monsters.items()} | levels
    gates = drop_gate.find_gates(kills, known)
    out, behind, findings = {}, [], []
    for b in kills:
        where = drop_gate.place(b, gates)
        if where == "behind":
            behind.append(b)
            continue
        if where == "finding":
            findings.append(b)
        key = (b["monster"], b["premium"], b["build"])
        g = out.setdefault(key, Group(key))
        g.boxes.append(b)
        g.sessions.add(b["session"])
        g.levels[b["level"]] += 1
        if b["exp"] is not None:
            g.exp[b["level"]][b["exp"]] += 1
    return out, behind, findings, gates


def official_exp(sessions, content):
    """[(session, bases per monster, extras by time, unexplained, how many, the kills)]: drop_exp.solve on the whole kills."""
    levels, out = drop_gate.official_levels(sessions), []
    for s in sessions:
        seen = collections.defaultdict(collections.Counter)
        kills = []
        for b in own_kills([s]):
            if b["exp"] and b["level"] is not None and b["monster"] in levels:
                percent = content.exp_percent(s["premium"], b["level"])
                if percent is not None:
                    kills.append((b["killed"], b["monster"], b["level"] - levels[b["monster"]], percent, b["exp"]))
                    seen[b["monster"], b["level"]][b["exp"]] += 1
        # at one level a smaller amount of the same monster is a shared kill (guessed)
        whole = [k for k in kills if k[4] == max(e for (m, _), c in seen.items() for e in c
                                                 if m == k[1] and k[4] in c)]
        if whole:
            out.append((s["id"], *drop_exp.solve(whole), len(whole), sorted(whole)))
    return out


def visible(box, item_row):
    """True, False or None (cannot be told) for "this item would have been seen in this box"."""
    if box["view"] == "full":
        return True
    if box["view"] == "unknown":
        return False
    return lets_through(box["filter"], item_row)


def item_rows(group, content):
    """One row per item that dropped or that our table has."""
    looted, ours = group.looted(), content.chances(group.monster)
    got = {i for b in looted for i, _ in b["items"]}
    drop = content.premium.get(group.premium, {}).get("drop_percent")
    out = []
    for item in sorted(got | set(ours)):
        row = content.items.get(item)
        # an unknown item cannot be judged by the filter: only boxes opened by hand can prove its absence
        seeable = [b for b in looted if visible(b, row) or (row is None and any(i == item for i, _ in b["items"]))]
        hits = [n for b in seeable for i, n in b["items"] if i == item]
        against = sum(visible(b, row) is False and any(i == item for i, _ in b["items"]) for b in looted)
        k, n = len(hits), len(seeable)
        full = [b for b in seeable if b["view"] == "full"]
        low, high = wilson(k, n)
        chance = ours.get(item)
        boosted = None if chance is None or drop is None else min(1.0, chance * (100 + drop) / 100)
        p = k / n if n else None
        need = boxes_needed(p or boosted or 0)
        if boosted is None or not n:
            verdict = "not in our table" if chance is None else "not comparable"
        elif k == 1:
            verdict = "one find"  # of a group's many items some one always turns up "too often"
        elif not low <= boosted <= high:
            verdict = "outside"
        else:
            verdict = "inside" if need and n >= need else "too few"
        out.append({
            "monster": group.monster, "premium": group.premium, "build": group.build, "item": item,
            "boxes_with": k, "boxes_seeable": n, "rate": p, "low": low, "high": high,
            "full_with": sum(any(i == item for i, _ in b["items"]) for b in full), "full_boxes": len(full),
            "amounts": collections.Counter("?" if a is None else a for a in hits), "against_filter": against,
            "derived_rate": p * 100 / (100 + drop) if p is not None and drop is not None else None,
            "ours": chance, "ours_with_premium": boosted, "verdict": verdict,
            "more_boxes": max(0, need - n) if need else None})
    out.sort(key=lambda r: (-(r["rate"] or 0), -(r["ours"] or 0), r["item"]))
    return out


def gold_range(money, percent):
    """Our gold per box without a party (crates/ro-game/src/loot/gold.rs, mode 3), then the premium."""
    if not money or money <= 0:
        return None
    low, high = money * 70 // 100, money
    low, high = (low + 1 if low > 10 else low), (high + 9 if high > 10 else high)
    return low * (100 + percent) // 100, high * (100 + percent) // 100


def monster_row(group, content):
    looted, ours = group.looted(), content.monsters.get(group.monster, {})
    gold = [b["gold"] for b in looted if b["gold"] and b["gold_paid"]]
    premium = content.premium.get(group.premium)
    n_items = collections.Counter(len(b["items"]) for b in looted)
    exp = []
    for level, counts in sorted(group.exp.items(), key=lambda x: x[0] or 0):
        percent = content.exp_percent(group.premium, level)
        base = ours.get("experience")
        whole = max(counts, key=lambda e: (counts[e], e))  # another amount: shared with somebody (guessed)
        exp.append({"level": level, "exp": whole, "kills": counts[whole], "shared": sum(counts.values()) - counts[whole],
                    "ours": None if base is None or percent is None else math.trunc(base) * (100 + percent) // 100})
    return {
        "monster": group.monster, "premium": group.premium, "build": group.build, "sessions": sorted(group.sessions),
        "kills": group.kills(), "looted": len(looted),
        "full": sum(b["view"] == "full" for b in looted), "levels": sorted(x for x in group.levels if x is not None),
        "gold": gold, "gold_low": min(gold, default=None), "gold_high": max(gold, default=None),
        "gold_mean": statistics.fmean(gold) if gold else None,
        "gold_ours": gold_range(ours.get("money"), premium["noah_percent"]) if premium else None,
        "exp": exp, "items_per_box": dict(sorted(n_items.items())),
        "slot_holes": sum(b["slots"] is not None and b["slots"] != list(range(len(b["slots"]))) for b in group.boxes)}


def slot_model(all_groups, content):
    """Tests the generator's model on the boxes: independent slots, one member per group slot.

    Per monster the slots come from OUR table (the client's display list). A pair is two slots that
    fired in one box; the expected number follows from the measured slot rates if slots are independent.
    """
    rows, expected, observed, doubles, outside = [], 0.0, 0, [], collections.Counter()
    for g in all_groups:
        slots, looted = content.slots.get(g.monster, []), g.looted()
        sets = [(s, content.members(s)) for s in slots]
        for b in looted:
            hit = [s["slot_number"] for s, members in sets if any(i in members for i, _ in b["items"])]
            observed += len(hit) * (len(hit) - 1) // 2
            for s, members in sets:
                inside = [i for i, _ in b["items"] if i in members]
                if len(inside) > 1:
                    doubles.append((g.monster, s["slot_number"], len(inside)))
            known = {i for _, members in sets for i in members}
            outside.update((g.monster, i) for i, _ in b["items"] if i not in known)
        rates = []
        for s, members in sets:
            # a box counts for a slot only if every item the slot can give would have been seen in it
            seen = [b for b in looted if all(visible(b, content.items.get(i)) for i in members)]
            full = [b for b in seen if b["view"] == "full"]
            hits = [b for b in seen if any(i in members for i, _ in b["items"])]
            k, n = len(hits), len(seen)
            low, high = wilson(k, n)
            rates.append(k / n if n else 0.0)
            rows.append({"monster": g.monster, "premium": g.premium, "build": g.build, "slot": s["slot_number"],
                         "names": s["item_id"] or s["drop_group_id"], "is_group": s["item_id"] is None,
                         "k": k, "n": n, "low": low, "high": high, "full_n": len(full), "dates": {b["start"][:10] for b in seen},
                         "pieces": collections.Counter("?" if a is None else a for b in hits for i, a in b["items"] if i in members),
                         "full_k": sum(b["view"] == "full" for b in hits)})
        expected += len(looted) * sum(a * b for i, a in enumerate(rates) for b in rates[i + 1:])
    return {"rows": rows, "pairs_expected": expected, "pairs_observed": observed,
            "pairs_probability": poisson_low(observed, expected), "group_doubles": doubles, "outside": outside}


def world_rows(sessions):
    """Everybody's kills: deaths, boxes and times per monster; nobody's content is known from these."""
    out = collections.defaultdict(lambda: {"deaths": 0, "body": [], "respawn": [], "boxes_own": 0, "boxes_other": 0,
                                           "life_untouched": []})
    for s in sessions:
        if not s["counted"]:
            continue
        for m, gone, back in s["respawns"]:
            row = out[m]
            row["deaths"] += 1
            if gone is not None:
                row["body"].append(gone)
            if back is not None:
                row["respawn"].append(back)
        for b in s["boxes"]:
            row = out[b["monster"]]
            row["boxes_own" if b["own"] else "boxes_other"] += 1
            if b["own"] and b["view"] == "unknown" and b["life"] is not None:
                row["life_untouched"].append(b["life"])
    return dict(out)


def official_check(tables, all_groups, content):
    """The official drop table replies against the measured slot rates of the same item or group.

    guessed: a slot that names the same item or group has the same chance on every monster."""
    model = slot_model(all_groups, content)["rows"]
    out = []
    for table in tables:
        for name, rate in zip(table["items"], table["rates"]):
            if not name or not rate:
                continue
            for premium in sorted({r["premium"] for r in model if r["names"] == name}, key=str):
                rows = [r for r in model if r["names"] == name and r["premium"] == premium]
                drop = content.premium.get(premium, {}).get("drop_percent")
                k, n = sum(r["k"] for r in rows), sum(r["n"] for r in rows)
                if drop is None or not n:
                    continue
                low, high = wilson(k, n)
                want = rate / 10000 * (100 + drop) / 100
                out.append({"monster": table["monster"], "slot_names": name, "official": rate / 10000,
                            "premium": premium, "with_premium": want, "k": k, "n": n, "low": low, "high": high,
                            "monsters": len(rows), "inside": low <= want <= high})
    return out

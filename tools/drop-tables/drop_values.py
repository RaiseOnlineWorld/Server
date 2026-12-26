"""What the recordings propose for our content: proposed-chances.csv and proposed-exp-gold.csv.

Nothing here changes the database: another tool turns the files into migrations, the user decides.

Chances     one row per slot of content.monster_drop_slot (drop_table_id, slot_number, item_id or
            drop_group_id) of every monster with looted boxes; a group slot is counted over all its items.
            `chance_10000` is without premium: k / n divided by (100 + premium drop %) / 100.
Pooling     the same item or group on several monsters is taken together only when the counts do not
            contradict one common chance (`equal`, 5 % level); `pooled` says over which monsters. A monster whose
            own count alone differs from the others' stays pooled but carries a `warning`.
confidence  good       5 or more finds, an interval of at most +/- 25 % of the chance (drop_rates.PRECISION),
                       no warning, and the whole drop bonus is known (`bonus`)
            rough      2 or more finds that miss one of these
            only seen  one find
            official table  the chance stands in the official reply itself (premium not in it)
            not seen   none: `chance_10000` stays empty, `high_10000` is the most it can be
Exp, gold   solved exactly (drop_exp.py, drop_gold.py); `bonus` says whether the bonus is proven, that is
            whether exactly one bonus explains every amount. An unproven one is never `good`.
"""

import collections
import math
import random
import tomllib
from pathlib import Path

import drop_exp
import drop_gate
import drop_gold
import drop_rates as dr

PATCH, HALVED = "2026-12-17", ("L_Haddar", "L_Hagard")  # patch 17.0.0, row 34: monster exp -50 % there
# The server's New Year bonus (poster of patch 17.0.0): 300 % experience, 15 % battle points, 20 % gathering,
# 10 % craft; it names neither gold nor drops. Farm Premium doubles each slot's chance (same page), so a
# premium multiplies every slot. Nothing is known about server bonuses before that patch.
KNOWN = "premium only: the server's bonus list names no drop bonus"
# The extra exp of 2026-12-22, percent -> its parts. The scroll was used at 20:48:34, between the last kill
# with 300 and the first with 320 (its use stands in the zone TCP records).
EXTRA = {300: "New Year server bonus +300 %", 320: "New Year server bonus +300 %, Exp Scroll +20 %"}
ENOUGH, LEVEL, ROUNDS = 5, 0.05, 4000


def equal(counts):
    """Whether [(k, n)] can come from one common chance: chi-square, its level by drawing with a fixed seed."""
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
    """The level of one monster's own count against the others' (two-sided, exact); 1.0 without others."""
    rest_k, rest_n = all_k - k, all_n - n
    if not n or not rest_n:
        return 1.0
    ways = [math.comb(n, i) * math.comb(rest_n, all_k - i) for i in range(max(0, all_k - rest_n), min(n, all_k) + 1)]
    own = math.comb(n, k) * math.comb(rest_n, rest_k)
    return sum(w for w in ways if w <= own) / sum(ways)


def scaled(k, n, factor):
    """(chance, low, high) of 10,000 without the bonus factor."""
    low, high = dr.wilson(k, n)
    return tuple(min(10000, round(10000 * x / factor)) for x in ((k / n if n else 0), low, high))


def published():
    """The official lists of official_tables.toml, in the form of a drop table reply."""
    with open(Path(__file__).with_name("official_tables.toml"), "rb") as f:
        return tomllib.load(f)["table"]


def chance_rows(groups, content, official):
    """`official`: the drop table replies, only used to confirm a chance."""
    named = collections.defaultdict(set)
    for table in official:
        for name, rate in zip(table["items"], table["rates"]):
            if name and rate:
                named[name].add(rate)
    cells = collections.defaultdict(lambda: [0, 0, 0.0, 0, 0, set(), set(), set(), collections.Counter()])
    # k, n, sum of factors, full k, full n, premiums, dates, builds, pieces
    for r in dr.slot_model(groups, content)["rows"]:
        premium = content.premium.get(r["premium"])
        if premium is None:
            continue  # unknown bonus state
        c = cells[(r["names"], r["build"]), r["monster"], r["slot"]]
        c[0] += r["k"]
        c[1] += r["n"]
        c[2] += r["n"] * (100 + premium["drop_percent"]) / 100
        c[3] += r["full_k"]
        c[4] += r["full_n"]
        c[5].add((r["premium"], premium["drop_percent"]))
        c[6] |= r["dates"]
        c[7].add(r["build"])
        c[8] += r["pieces"]
    by_name = collections.defaultdict(dict)
    newest = {}  # builds are never pooled; a monster seen in two builds is proposed from the newer one
    for ((_, build), monster, _), c in cells.items():
        if c[1]:
            newest[monster] = max(build, newest.get(monster, build))
    listed = {table["monster"] for table in official}
    for (name, monster, slot), c in cells.items():
        if c[1] and newest[monster] == name[1] and monster not in listed:
            by_name[name][monster, slot] = c
    out = []
    for (name, _), monsters in by_name.items():
        # a monster that names it in two slots: its boxes count once, and no slot can be told from the other
        once = {monster: c for (monster, _), c in monsters.items()}
        twice = {m for m in once if sum(monster == m for monster, _ in monsters) > 1}
        same, level = equal([(c[0], c[1]) for c in once.values()])
        for (monster, slot), c in sorted(monsters.items()):
            used = list(once.values()) if same else [c]
            k, n = sum(x[0] for x in used), sum(x[1] for x in used)
            chance, low, high = scaled(k, n, sum(x[2] for x in used) / n)
            apart = against_rest(c[0], c[1], sum(x[0] for x in once.values()), sum(x[1] for x in once.values()))
            confirmed = monster not in twice and any(low <= rate <= high for rate in named[name])
            pieces = sum((x[8] for x in used), collections.Counter())
            sizes = sorted(p for p in pieces if p != "?")
            known = confirmed or min(set().union(*(x[6] for x in used))) >= PATCH
            warnings = [text for text, true in (
                ("two slots of this monster give it: only the sum was measured", monster in twice),
                ("this monster's own count differs from the others'", same and apart < LEVEL)) if true]
            is_item = name > 1000000
            out.append({
                "npc_id": monster, "monster": content.monster_name(monster), "drop_table_id": monster, "slot_number": slot,
                "item_id": name if is_item else None, "drop_group_id": None if is_item else name,
                "gives": content.item_name(name) if is_item else "group %d" % name,
                "chance_10000": chance if k and monster not in twice else None, "low_10000": low, "high_10000": high,
                "confidence": "not seen" if not k else "only seen" if k == 1 or monster in twice else
                "good" if k >= ENOUGH and (high - low) / 2 <= dr.PRECISION * chance and known and not warnings else "rough",
                "times_dropped": k, "boxes_counted": n, "measured_pct": round(100 * k / n, 2),
                "pieces_min": sizes[0] if sizes else None, "pieces_max": sizes[-1] if sizes else None,
                "pieces_known": sum(pieces[p] for p in sizes), "pieces_unknown": pieces["?"],
                "own_times_dropped": c[0], "own_boxes_counted": c[1], "own_full_view_boxes": c[4],
                "pooled": "over %d monsters (equal chances not contradicted, p = %.3f)" % (len(once), level) if same and
                len(once) > 1 else "no" if len(once) == 1 else "no: the monsters differ (p = %.3f)" % level,
                "own_against_rest_p": round(apart, 4) if len(once) > 1 else None,
                "warning": "; ".join(warnings),
                "premium": "; ".join("type %s: +%d %% drop" % p for p in sorted(set().union(*(x[5] for x in used)))),
                **origin(*(set().union(*(x[i] for x in used)) for i in (6, 7))),
                "official_table_10000": "; ".join(map(str, sorted(named[name]))),
                "bonus": "confirmed by the official table" if confirmed else KNOWN if known else
                "premium known, a server bonus before the patch is not"})
    for g in (g for g in groups if g.build == newest.get(g.monster)):  # finds no slot of ours can give
        known = {i for s in content.slots.get(g.monster, []) for i in content.members(s)}
        for item, k in sorted(collections.Counter(i for b in g.looted() for i, _ in b["items"] if i not in known).items()):
            out.append({"npc_id": g.monster, "monster": content.monster_name(g.monster), "item_id": item,
                        "gives": content.item_name(item), "confidence": "only seen" if k == 1 else "rough", "times_dropped": k,
                        "boxes_counted": len(g.looted()), "pooled": "no", "premium": "type %s" % g.premium, "bonus": "NO SLOT in our table gives it",
                        **origin({b["start"][:10] for b in g.looted()}, {g.build})})
    out += official_rows(official, content)
    return sorted(out, key=lambda r: (r["npc_id"], r.get("slot_number") or 99))


def origin(dates, builds):
    return {"capture_dates": ";".join(sorted(dates)), "builds": ";".join(sorted(builds))}


def official_rows(official, content):
    """The official replies slot by slot; a slot of ours that the reply does not name has chance 0 there."""
    out = []
    for table in official:
        free = [(s["item_id"] or s["drop_group_id"], s["slot_number"]) for s in content.slots.get(table["monster"], [])]
        rows = []
        for i, (name, rate) in enumerate(zip(table["items"], table["rates"])):
            if name:  # the same item in two slots: first with first, second with second
                mine = next((x for x in free if x[0] == name), (name, None))
                free = [x for x in free if x != mine]
                rows.append((name, i + 1, rate, mine[1]))
        # a reply of the server is complete, so a slot it leaves out has no chance; a text may forget one
        rows += [(name, None, None if "source" in table else 0, slot) for name, slot in free]
        for name, slot, rate, our_slot in rows:
            is_item = name > 1000000
            out.append({
                "npc_id": table["monster"], "monster": content.monster_name(table["monster"]), "drop_table_id": table["monster"],
                "slot_number": our_slot, "official_slot": slot, "item_id": name if is_item else None,
                "drop_group_id": None if is_item else name, "gives": content.item_name(name) if is_item else "group %d" % name,
                "chance_10000": rate, "low_10000": rate, "high_10000": rate,
                "confidence": "not seen" if rate is None else "official table",
                "warning": "the official list does not name it" if rate is None else
                "guessed: which item the official text means" if name in table.get("guessed", ()) else "", "pooled": "no",
                "premium": "none: the table itself", "official_table_10000": rate, "bonus": table.get("source", "the server's own reply"),
                **origin({table["date"]}, {table["build"]})})
    return out


def proven_exp(sessions, content):
    """{monster: [(bases, extra, proven, kills, session)]} from drop_rates.official_exp."""
    out, where = collections.defaultdict(list), {s["id"]: s for s in sessions}
    for session, known, stretches, _, _, kills in dr.official_exp(sessions, content):
        for i, (start, extra) in enumerate(stretches):
            end = stretches[i + 1][0] if i + 1 < len(stretches) else float("inf")
            part = [k for k in kills if start <= k[0] < end]
            proven = sum(drop_exp.explain(part, x, {})[0] == len(part) for x in drop_exp.EXTRAS) == 1
            for m in {k[1] for k in part} & set(known):
                out[m].append((known[m], extra, proven, sum(k[1] == m for k in part), where[session],
                               [(k[2], k[3] + extra, k[4]) for k in part if k[1] == m]))
    return out


def outdated(session):
    """Whether the exp of this session was changed by the patch of 2026-12-17."""
    return session["start"][:10] < PATCH and (session["map"] or "").startswith(HALVED)


def exp_gold_rows(groups, sessions, content):
    levels, exp = drop_gate.official_levels(sessions), proven_exp(sessions, content)
    gold, window, source = collections.defaultdict(list), collections.defaultdict(list), collections.defaultdict(lambda: (set(), set()))
    for g in groups:
        premium = content.premium.get(g.premium)
        if premium:
            gold[g.monster, premium["noah_percent"]] += [b["gold"] for b in g.looted() if b["gold"] and b["gold_paid"]]
            window[g.monster] += [b["gold"] for b in g.looted() if b["gold"] and not b["gold_paid"]]
            source[g.monster][0].update(b["start"][:10] for b in g.looted() if b["gold"])
            source[g.monster][1].add(g.build)
    # a gold bonus is proven when no other bonus explains as many monsters exactly
    proof = {}
    for percent in {p for _, p in gold}:
        lists = [a for (_, p), a in gold.items() if p == percent and a]
        hits = {x: sum(bool(drop_gold.fits(a, x)) for a in lists) for x in range(0, 401, 5)}
        best = max(hits.values(), default=0)
        proof[percent] = [x for x, h in hits.items() if h == best] == [percent] and best > 1
    looted = collections.Counter()
    for g in groups:
        looted[g.monster, "all"] += len(g.looted())
        looted[g.monster, "gold"] += sum(bool(b["gold"]) for b in g.looted())
    out = []
    for monster in sorted({m for m, _ in gold} | set(exp)):
        ours = content.monsters.get(monster, {})
        row = {"npc_id": monster, "monster": content.monster_name(monster), "level_official": levels.get(monster),
               "level_ours": ours.get("level"), "experience_ours": ours.get("experience"), "money_ours": ours.get("money")}
        with_gold, n = looted[monster, "gold"], looted[monster, "all"]
        if n:
            low, high = dr.wilson(with_gold, n)
            row.update(gold_times=with_gold, gold_looted_boxes=n, gold_chance_pct=round(100 * with_gold / n, 1),
                       gold_chance_low_pct=round(100 * low, 1), gold_chance_high_pct=round(100 * high, 1))
        found = exp.get(monster, [])
        sure = [f for f in found if f[2]]
        use = sure or found
        for f in use:
            source[monster][0].add(f[4]["start"][:10])
            source[monster][1].add(f[4]["build"])
        row.update(origin(*source[monster]), premium="; ".join("type %s" % p for p in sorted(
            {f[4]["premium"] for f in use} | {g.premium for g in groups if g.monster == monster}, key=str)))
        bases = set.intersection(*(set(f[0]) for f in use)) if use else set()
        if bases:
            both = drop_exp.either_way(bases, [k for f in use for k in f[5]])
            ordered, kills = sorted(both or bases), sum(f[3] for f in use)
            row.update(experience=ordered[len(ordered) // 2], experience_low=ordered[0], experience_high=ordered[-1],
                       experience_kills=kills, experience_rounding="" if both else "holds only if a half is rounded to the even number; rounded up, the base is another",
                       experience_extra_bonus=" ".join("+%d%%" % x for x in sorted({f[1] for f in use})),
                       experience_bonus_source="; ".join(
                           ("+%d: " % x) + EXTRA.get(x, "not named" if x else "none seen") for x in sorted({f[1] for f in use})),
                       experience_bonus="proven" if sure else "extra bonus not proven",
                       experience_confidence="good" if sure and kills > 1 and both else "rough" if kills > 1 else "only seen")
            if all(outdated(f[4]) for f in use):
                row.update(experience_confidence="outdated", experience_bonus="recorded before the patch of %s, which"
                           " halved monster exp in Hagard and Haddar" % PATCH)
        elif found:
            row.update(experience_bonus="sessions contradict each other", experience_confidence="none")
        for (m, percent), seen in sorted(gold.items()):
            if m != monster or not seen:
                continue
            fits = drop_gold.fits(tuple(seen), percent, tuple(window[monster]))
            row.update(gold_premium_percent=percent, gold_boxes=len(seen), gold_window_boxes=len(window[monster]), gold_measured_min=min(seen),
                       gold_measured_max=max(seen), gold_bonus="proven" if proof[percent] else "bonus not proven")
            if not fits:
                row["gold_confidence"] = "none: no money gives all amounts"
                continue
            money, all_money = fits[0][0], [x for x, _ in fits]
            whole = drop_gold.possible(money, 0)
            row.update(money=money, money_low=min(all_money), money_high=max(all_money), gold_min=min(whole), gold_max=max(whole),
                       gold_confidence="only seen" if len(seen) == 1 else
                       "good" if proof[percent] and len(seen) >= ENOUGH else "rough")
        if "experience" in row or "money" in row:
            out.append(row)
    return out


def few_rows(items):
    """Items that were seen on a monster, but in too few boxes for a chance of their own: only the counts."""
    return [{k: r[k] for k in ("monster_id", "monster", "build", "premium_type", "item_id", "item", "boxes_with", "boxes_seeable",
                               "low_pct", "high_pct", "amounts")} for r in items if 0 < r["boxes_with"] < ENOUGH]


def other_rows(sessions, content):
    """Gathering, chests, exchanges, quests: what came out, how often it was tried, how many pieces."""
    got, tried, where = collections.defaultdict(list), collections.Counter(), collections.defaultdict(lambda: (set(), set()))
    for s in sessions:
        for cause, things in s["attempts"].items():
            for what, times in things.items():
                tried[cause, what, s["build"]] += times
                where[cause, what, s["build"]][0].add(s["start"][:10])
        for r in s["received"]:
            key = (r["cause"], str(r["node"] or r["asked"]), s["build"])
            got[key, r["item"]].append(r["amount"])
            where[key][0].add(s["start"][:10])
    out = []
    for (key, item), pieces in sorted(got.items(), key=str):
        cause, what, build = key
        known, n = [p for p in pieces if p is not None], tried[key]
        row = {"source": cause, "from": "" if what == "None" else content.item_name(int(what)) if what.isdigit() else what,
               "from_id": what if what.isdigit() else "", "item_id": item, "item": content.item_name(item), "times": len(pieces),
               "attempts": n or None, "pieces_min": min(known, default=None), "pieces_max": max(known, default=None),
               "pieces_unknown": len(pieces) - len(known), "builds": build, "capture_dates": ";".join(sorted(where[key][0]))}
        if n and len(pieces) <= n:
            low, high = dr.wilson(len(pieces), n)
            row.update(share_pct=round(100 * len(pieces) / n, 1), low_pct=round(100 * low, 1), high_pct=round(100 * high, 1))
        out.append(row)
    for key, n in sorted(tried.items(), key=str):
        if not any(k == key for k, _ in got):
            out.append({"source": key[0], "from": key[1], "item": "nothing received", "times": 0, "attempts": n, "builds": key[2],
                        "capture_dates": ";".join(sorted(where[key][0]))})
    return out

"""What the recorded hits prove about the formulas themselves: python proof.py (after monster_stats.py).

Prints the tables of docs/phase-5/monster-stats-measured.md: per monster the great successes and misses
beside what our hit roll predicts, and per constant the range the hits allow (each monster keeps its own
free attack or defence).
"""

import collections
import math

import content
import fights
import formulas
import monster_stats as ms

ROWS = ((5.0, 35, 2), (3.0, 25, 4), (2.0, 20, 6), (1.25, 15, 8), (0.8, 10, 10), (0.5, 8, 20), (0.33, 6, 30),
        (0.2, 4, 40), (-1.0, 2, 50))  # rate from, % great success, % fail (formulas-attack-defence.md section 4)


def predicted(sessions):
    """monster -> [(great %, fail %)] of our hit roll at each hit taken: our hit rate / the character's evasion."""
    ours, classes, out = content.table("monsters", "npc_id"), content.table("classes", "class"), collections.defaultdict(list)
    for s in sessions:
        level = dex = None
        row = classes.get((s["profile"] or {}).get("class"))
        for e in s["events"]:
            if e["what"] == "level":
                level = e["level"]
            elif e["what"] == "attributes":
                dex = e["dex"]
            elif e["what"] == "taken" and row and level and dex and len(e["by"]) == 1 and e["by"][0] in ours:
                evasion = row["evasion_rate"] * level * dex + 1
                rate = ours[e["by"][0]]["hit_rate"] / evasion
                out[e["by"][0], ms.build_of(s)].append(next((g, m, rate) for low, g, m in ROWS if rate >= low))
    return out


def fit(groups, scale, make):
    """The best log-likelihood over the attack for one shape of the formula."""
    best = -math.inf
    mean = [(ac, sum(d * n for d, n in h.items()) / sum(h.values()) * 100 / scale) for ac, h in groups]
    low, high = (f(v * (ac + 240) / 200 for ac, v in mean) for f in (min, max))
    for attack in range(max(1, int(low * 0.7)), int(high * 1.3) + 2, max(1, int(low / 1500))):
        best = max(best, formulas.best_share(groups, make(attack), scale, best)[0])
    return best


def constant(chosen, values, make):
    """(best value, every tried value within 1.92 of it, the scores) of a constant, all monsters together."""
    scores = {v: sum(fit(g, scale, lambda a, v=v: make(a, v)) for g, scale in chosen) for v in values}
    best = formulas.interval(scores)[0]
    return best, [v for v in values if scores[v] >= scores[best] - formulas.DROP], scores


def main():
    files = ms.load(ms.recordings.recordings())
    sessions, _ = ms.once(files)
    facts = ms.gather(sessions)
    said = predicted(sessions)
    print("| Id | Build | Level | Defence of the character | Hits | Attack | Not possible | Great | Share | Our roll: great | Swings"
          " | Without a hit | Our roll: miss |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    chosen, total = [], collections.Counter()
    of = ms.levels(sessions)
    for m, f in sorted(facts.items()):
        at = ms.attack_of(f)
        if not at or at["n"] < ms.FEW:
            continue
        groups, scale = ms.taken_groups(f)
        chosen.append((groups, scale))
        great = sum(n for ac, h in groups for d, n in h.items()
                    if not any(b in formulas.monster_hit(formulas.hit_base(at["attack"], ac))[0] for b in formulas.unscale(d, scale)))
        great -= at["misfits"]
        g = said.get(m, [])
        mean = ["%.0f %%" % (sum(x[i] for x in g) / len(g)) if g else "" for i in (0, 1)]
        total.update(hits=at["n"], great=great, odd=at["misfits"], swings=f["swings"], missed=f["missed"])
        print("| %s | %s | %s | %d to %d | %d | %d (%d to %d) | %d | %d | %.1f %% | %s | %d | %d | %s |" % (
            *m, ms.one(of[m]["level"]) if m in of else "", groups[0][0], groups[-1][0], at["n"], at["attack"], at["low"],
            at["high"], at["misfits"], great, 100 * great / at["n"], mean[0], f["swings"], f["missed"], mean[1]))
    print(dict(total))
    chosen = [c for c in chosen if ms.count(c[0]) >= 20]
    print("monsters with 20 hits or more: %d" % len(chosen))
    hit, base = formulas.monster_hit, formulas.hit_base
    for name, values, make in (
            ("offset 240", (0, 100, 200, *range(220, 262, 2), 270, 280, 300, 400),
             lambda a, v: lambda ac: hit(base(a, ac, v))),
            ("spread 0.30 (with 0.85 held)", [0.20, 0.25, 0.28, 0.29, 0.295, 0.30, 0.305, 0.31, 0.32, 0.35, 0.40],
             lambda a, v: lambda ac: hit(base(a, ac), 0.85, v)),
            ("great success 150 %", (130, 140, 145, 148, 149, 150, 151, 152, 155, 160, 170),
             lambda a, v: lambda ac: hit(base(a, ac), 0.85, 0.3, v))):
        best, allowed, scores = constant(chosen, sorted(values), make)
        print("%s: best %s, allowed %s; tried %s" % (
            name, best, allowed, {v: round(s - max(scores.values()), 1) for v, s in scores.items()}))


if __name__ == "__main__":
    main()

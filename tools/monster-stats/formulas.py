"""The damage formulas forwards (exact probabilities per damage) and backwards (likelihood).

Forwards, from the client's bodies as our server has them (docs/phase-3/formulas-attack-defence.md
section 2, formulas-skill-damage.md sections 4 and 6): the own hit on a monster. The monster's hit
on a player has no client body; ours is HDKO's F7, guessed (combat/monster_hit.rs).

Backwards: every value of the unknown is tried and gets the likelihood of all hits. A sum that has
fallen below the best by more than the interval is not finished (every further hit only lowers it). The interval is
where the log-likelihood lies within 1.92 of the best (95 % profile interval). A hit that no roll can
give at the best value is a MISFIT and is counted, never bent away.
"""

import math
import struct
from functools import lru_cache

NEVER = 1e-9  # stands for probability 0 so that one odd hit does not hide the rest
DROP = 1.92  # half the 95 % point of chi square with one degree of freedom
MISS = 0.04  # share of misses assumed for an own hit (the GetHitRate rows give 2 to 10 %)
CRIT_SHARES = (0.02, 0.04, 0.06, 0.08, 0.10, 0.15, 0.20, 0.25, 0.30, 0.35, 0.40)
RESISTANCES = range(0, 401)


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


S03, S085, S06, S099, S02, S001 = f32(0.3), f32(0.85), f32(0.6), f32(0.99), f32(0.2), f32(0.01)
ELEMENT, THIRTIETH = struct.unpack("<ff", struct.pack("<II", 0x3F933334, 0x3D088889))


def hit_base(attack, defence, offset=240, ac_percent=100):
    """hitB = idiv(attack x 200, defence + 240); a broken defence counts its percent (`Torture` leaves 70:
    defence x 70 / 100, magic/type1_apply.rs)."""
    return attack * 200 // (defence * ac_percent // 100 + offset)


def element(level, amount, resistance):
    """What one elemental damage of the weapon adds (formulas-skill-damage.md section 4.3)."""
    q = amount * 230 // (resistance + 250)
    return int(f32(f32(f32(level) * f32(q * ELEMENT)) * THIRTIETH)) if q else 0


@lru_cache(maxsize=4000)
def own_hit(kind, percent, base, flat=0):
    """{damage without elements: probability} of a landed own hit.

    kind: "plain" (section 2.4), "strike" (type 1, section 6.2), "arrow" (type 2, section 6.3).
    flat: the `AddDamage` of a type-1 row, added to every landed strike (K224, magic/type1.rs).
    """
    if kind == "plain":
        top, fixed, plus = int(f32(base * S02)), f32(base * S085), 0.0
    else:
        d = int(f32(f32(percent * S001) * base))
        top, plus = int(f32(d * S02)), S099
        fixed = f32(d * S06) if kind == "arrow" else float(d)
    out = {}
    for r in range(top + 1):
        value = int(f32(f32(f32(r * S03) + fixed) + plus))
        value += flat if value > 0 else 0
        out[value] = out.get(value, 0) + 1 / (top + 1)
    return out


@lru_cache(maxsize=1500)
def monster_hit(base, low=0.85, spread=0.3, great_percent=150):
    """({damage: probability} of a normal hit, the same of a great success) of a monster's swing."""
    normal, great = {}, {}
    for r in range(base + 1):
        value = int(low * base + spread * r)
        for out, v in ((normal, max(value, 1)), (great, max(value * great_percent // 100, 1))):
            out[v] = out.get(v, 0) + 1 / (base + 1)
    return normal, great


@lru_cache(maxsize=1500)
def flat_hit(value):
    """The client's unit form (section 7): value = attack - defence, 0.7 to 1.3 of it."""
    normal, great, m = {}, {}, int(value * 0.6)
    for r in range(m + 1):
        v = int(r + value * 0.7)
        normal[v] = normal.get(v, 0) + 1 / (m + 1)
        great[v * 3 // 2] = great.get(v * 3 // 2, 0) + 1 / (m + 1)
    return normal, great


def interval(scores):
    """(best, low, high, log-likelihood) of {value: log-likelihood}; the best is the middle of ties."""
    top = max(scores.values())
    ties = sorted(v for v, s in scores.items() if s >= top - 1e-9)
    near = [v for v, s in scores.items() if s >= top - DROP]
    return ties[(len(ties) - 1) // 2], min(near), max(near), top


def extended(group):
    """A group of `score_dealt` with its flat part and defence percent."""
    return (*group, 0, 100)[:8] if len(group) == 6 else group


def score_dealt(groups, defence, elements, floor=-math.inf):
    """Log-likelihood of own hits.

    groups: [(kind, percent, attack, weapon key, {damage: n}, {hp left at a killing hit: n}[, flat, defence
    percent])]: the flat part of a strike (K224) and the percent of a broken defence, 0 and 100 when left out.
    """
    total = 0.0
    for kind, percent, attack, key, hits, last, flat, ac in map(extended, groups):
        body, e = own_hit(kind, percent, hit_base(attack, defence, ac_percent=ac), flat), elements[key]
        for damage, n in hits.items():
            p = (1 - MISS) * body.get(damage - e, 0.0) + (MISS if damage == e else 0.0)
            total += n * math.log(max(p, NEVER))
            if total < floor:
                return total
        for left, n in last.items():  # a killing hit was at least the HP that was left
            p = (1 - MISS) * sum(q for v, q in body.items() if v + e >= left) + (MISS if e >= left else 0.0)
            total += n * math.log(max(p, NEVER))
    return total


def solve_defence(groups, weapons, highest=1500):
    """Defence and elemental resistance together, or None without a hit that did not kill.

    weapons: {weapon key: (character level, elemental amount)}.
    """
    if not any(g[4] for g in groups):
        return None
    by_elements = {}
    for r in RESISTANCES if any(amount for _, amount in weapons.values()) else (0,):
        elements = tuple(element(lv, amount, r) if amount else 0 for lv, amount in weapons.values())
        by_elements.setdefault(elements, []).append(r)
    defence, best_by, scores_r, best, won = {}, {}, {}, -math.inf, -math.inf
    for elements, resistances in by_elements.items():
        named, top = dict(zip(weapons, elements)), -math.inf
        for ac in range(0, highest + 1):
            s = score_dealt(groups, ac, named, best - DROP - 1e-6)
            top, best = max(top, s), max(best, s)
            defence[ac] = max(s, defence.get(ac, -math.inf))
        for r in resistances:
            scores_r[r] = top
        if top >= best and top > won:
            won, best_by = top, named
    ac, low, high, top = interval(defence)
    r, r_low, r_high, _ = interval(scores_r)
    odd = misses = 0
    for kind, percent, attack, key, hits, _, flat, ac_percent in map(extended, groups):
        body = own_hit(kind, percent, hit_base(attack, ac, ac_percent=ac_percent), flat)
        for d, n in hits.items():
            odd += n * (d - best_by[key] not in body and d != best_by[key])
            misses += n * (d == best_by[key] and d - best_by[key] not in body)
    return {"defence": ac, "low": low, "high": high, "resistance": r, "r_low": r_low, "r_high": r_high,
            "misfits": odd, "element_only": misses, "score": top}


def unscale(damage, scale):
    """The amounts that a class passive (percent of the hit) turns into this loss."""
    if scale == 100:
        return (damage,)
    first = damage * 100 // scale
    return tuple(v for v in range(first, first + 3) if v * scale // 100 == damage)


def score_taken(groups, form, share, scale, floor=-math.inf):
    """Log-likelihood of hits taken. groups: [(own defence, {damage: n})]; form: defence -> chances."""
    total = 0.0
    for defence, hits in groups:
        chances = form(defence)
        for damage, n in hits.items():
            p = 0.0
            if chances:
                for before in unscale(damage, scale):
                    p += (1 - share) * chances[0].get(before, 0.0) + share * chances[1].get(before, 0.0)
            total += n * math.log(max(p, NEVER))
            if total < floor:
                return total
    return total


def ratio_form(attack, offset=240):
    return lambda defence: monster_hit(hit_base(attack, defence, offset))


def flat_form(attack):
    return lambda defence: flat_hit(attack - defence) if attack > defence else None


def best_share(groups, form, scale, floor=-math.inf):
    """(log-likelihood, share of great successes); `floor`: below it the exact number does not matter."""
    top = (-math.inf, CRIT_SHARES[0])
    for c in CRIT_SHARES:
        top = max(top, (score_taken(groups, form, c, scale, max(floor, top[0])), c))
    return top


def solve_attack(groups, scale=100, form=ratio_form, offset=240):
    """The monster's attack from hits taken, or None without hits. groups: [(own defence, {damage: n})]."""
    if not any(h for _, h in groups):
        return None
    if form is ratio_form:
        guesses = [d * 100 / scale * (offset + ac) / 200 for ac, h in groups for d in h]
        first, last = int(min(guesses) / 1.75), int(max(guesses) / 0.8) + 2

        def make(a):
            return ratio_form(a, offset)
    else:
        guesses = [d * 100 / scale + ac for ac, h in groups for d in h]
        first, last, make = 1, int(max(guesses) * 1.6) + 2, form
    scores, shares, top = {}, {}, -math.inf
    for attack in range(max(1, first), last + 1, max(1, (last - first) // 1500)):
        scores[attack], shares[attack] = best_share(groups, make(attack), scale, top - DROP - 1e-6)
        top = max(top, scores[attack])
    attack, low, high, top = interval(scores)
    odd = 0
    for ac, hits in groups:
        chances = make(attack)(ac)
        odd += sum(n for d, n in hits.items()
                   if not chances or not any(b in chances[0] or b in chances[1] for b in unscale(d, scale)))
    return {"attack": attack, "low": low, "high": high, "great": shares[attack], "misfits": odd, "score": top}

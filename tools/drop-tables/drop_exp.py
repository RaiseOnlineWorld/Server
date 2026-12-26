"""The official exp of a kill, solved from the recordings.

    exp = trunc( round_half_even(base * band) * (100 + premium % + extra %) / 100 )

  band   by character level minus monster level: below 8 the whole, 8..9 75 %, 10..19 50 %, from 20 on 25 %,
         from 31 on nothing. Seen: whole at 5..6, 75 % at 8..9, 50 % at 10..19, 25 % at 21..30; that 7 is still
         whole and 20 already 25 % is guessed
  extra  what else was active (event, title, clan ...): one number for a stretch of time, solved here
  level  the character's level BEFORE the level-up the kill brings

The formula is guessed from the numbers, not read from code. `solve` accepts only exact hits: a monster
has one whole-number base that gives every one of its amounts to the last point.
"""

import collections

BANDS = ((8, 100), (10, 75), (20, 50), (10**6, 25))
EXTRAS = range(0, 1001, 5)  # percent, the steps of the known bonuses


def band(difference):
    return next(percent for limit, percent in BANDS if difference < limit)


def reduced(base, percent):
    """base x percent / 100, a half goes to the even neighbour."""
    whole, rest = divmod(base * percent, 100)
    return whole + (rest > 50 or rest == 50 and whole % 2)


def reduced_up(base, percent):
    """The same with a half going up: the recordings do not decide between the two."""
    return (base * percent + 50) // 100


def either_way(known, kills):
    """The bases of a monster that hold for both ways to round a half; empty when they exclude each other.
    `kills`: [(difference, premium + extra percent, exp)]"""
    return {b for b in range(1, max(known) + 3) if all(
        reduced_up(b, band(d)) * (100 + percent) // 100 == exp for d, percent, exp in kills)} & set(known)


def amount(base, difference, premium, extra):
    return reduced(base, band(difference)) * (100 + premium + extra) // 100


def bases(exp, difference, premium, extra):
    """Every base that gives exactly this amount."""
    percent, total = band(difference), 100 + premium + extra
    middle = exp * 10000 // (percent * total)
    width = 10000 // (percent * total) + 100 // percent + 2
    return {b for b in range(max(1, middle - width), middle + width + 1) if amount(b, difference, premium, extra) == exp}


def explain(observations, extra, known):
    """How many observations from the start one extra explains, and the bases that remain."""
    bases_now, count = dict(known), 0
    for _, m, diff, premium, exp in observations:
        fits = bases(exp, diff, premium, extra)
        both = fits & bases_now[m] if m in bases_now else fits
        if not both:
            break
        bases_now[m], count = both, count + 1
    return count, bases_now


def solve(observations):
    """`observations`: [(time, monster, difference, premium percent, exp)] of one session, whole kills only.

    Returns ({monster: bases}, [(time, extra)], [observations nothing explains]). It walks forward in
    time: the extra that explains the longest stretch exactly is taken; where it ends, either another
    extra begins or, when leaving the one observation out explains more, that one stays unexplained."""
    todo, known, stretches, missed = sorted(observations), {}, [], []
    while todo:
        count, extra = max(((explain(todo, x, known)[0], x) for x in EXTRAS), key=lambda r: (r[0], -r[1]))
        after = explain(todo, extra, known)[1]
        if stretches:
            skipped = explain(todo[1:], stretches[-1][1], known)[0]
            if skipped >= count:
                missed.append(todo.pop(0))
                continue
        if not count:
            missed.append(todo.pop(0))
            continue
        if not stretches or stretches[-1][1] != extra:
            stretches.append((todo[0][0], extra))
        known, todo = after, todo[count:]
    return known, stretches, missed

"""The official `money` of a monster, solved from the gold in its boxes.

Our generator's rule (crates/ro-game/src/loot/gold.rs, mode 3, no party), then the premium:

    gold = trunc(money x R(70..100) / 100), above 10 plus R(1..9);  box = trunc(gold x (100 + percent) / 100)

`fits` keeps every money whose possible amounts contain ALL amounts seen: exact, no tolerance. The one
that makes the seen amounts most likely is the estimate; the others bound it.
"""

import collections
import math
from functools import lru_cache


@lru_cache(maxsize=None)
def possible(money, percent):
    """amount -> probability for one box."""
    out = collections.Counter()
    for spread in range(70, 101):
        gold = money * spread // 100
        for extra in range(1, 10) if gold > 10 else (0,) * 9:
            out[(gold + extra) * (100 + percent) // 100] += 1 / 279
    return out


def fits(amounts, percent, window=()):
    """[(money, log likelihood)], the most likely first. `window`: amounts read in an opened box, which
    shows them before the premium."""
    if not amounts and not window:
        return []
    top = max([a * 100 // (100 + percent) for a in amounts] + list(window)) + 2
    out = []
    for money in range(1, top * 100 // 70 + 20):
        chances = possible(money, percent)
        plain = possible(money, 0)
        if all(a in chances for a in amounts) and all(a in plain for a in window):
            out.append((money, sum(math.log(chances[a]) for a in amounts) + sum(math.log(plain[a]) for a in window)))
    return sorted(out, key=lambda x: (-x[1], x[0]))

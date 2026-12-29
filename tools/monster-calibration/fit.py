"""The fits of the K400 calibration. Pure functions: no file, no database.

Monster values (`fit_model`, `predict`): value = base(level) x family factor x band factor.
- The base is a weighted least-squares curve over ln(value): `constant`, `power` (ln v = a + b ln L) or `logquad`
  (ln v = a + b ln L + c ln L^2), chosen per column by the weighted leave-one-out error of the whole model.
- The family factor is the weighted geometric mean of measured / base over the family's measured monsters, pulled
  towards 1 by SHRINK pseudo-points; the band factor is the same over the level band, on what the family factor
  left. A family or a band nobody measured has factor 1.

Drop chances (`chance_model`, `fitted_chance`): the chance of an unmeasured slot is the measured or sourced chance
of the same item or group on other monsters; failing that, the median over the measured targets of its class (the
kind of what it gives and whether it is an item or a group), refined by the monster's family or level band where
enough targets were measured there; failing that, of its category, then of every measured target.
"""

import math
import statistics

BANDS = ((1, 29), (30, 59), (60, 79), (80, 255))  # level bands of the band factor and of the chance classes
SHRINK = 1.0  # pseudo-points at factor 1 of a family or band factor
CURVES = {"constant": 1, "power": 2, "logquad": 3}  # base forms and their number of coefficients
MIN_POINTS = {"constant": 1, "power": 3, "logquad": 8}  # points a form needs before it is compared
FACTOR_RANGE = (0.2, 5.0)  # a family or band factor is never stretched past these (a guard against one wild point)


class FitError(Exception):
    """A fit that cannot be made from its points."""


def band_of(level):
    for low, high in BANDS:
        if low <= level <= high:
            return low, high
    raise FitError("level %r is in no band" % (level,))


def band_label(band):
    return "%d-%d" % band


# ---------------------------------------------------------------- least squares

def solve(matrix, vector):
    """x of matrix · x = vector (Gauss-Jordan with partial pivoting); FitError for a singular system."""
    size = len(vector)
    m = [list(row) + [v] for row, v in zip(matrix, vector)]
    for col in range(size):
        pivot = max(range(col, size), key=lambda r: abs(m[r][col]))
        if abs(m[pivot][col]) < 1e-12:
            raise FitError("the points do not determine the curve")
        m[col], m[pivot] = m[pivot], m[col]
        for r in range(size):
            if r != col:
                k = m[r][col] / m[col][col]
                m[r] = [a - k * b for a, b in zip(m[r], m[col])]
    return [m[i][size] / m[i][i] for i in range(size)]


def features(kind, level):
    x = math.log(level)
    return [1.0, x, x * x][:CURVES[kind]]


def fit_curve(kind, points):
    """The coefficients of ln(value) over `features` of the level, weighted least squares."""
    if len(points) < MIN_POINTS[kind] or len({p["level"] for p in points}) < CURVES[kind]:
        raise FitError("a %s curve needs %d points over %d levels" % (kind, MIN_POINTS[kind], CURVES[kind]))
    size = CURVES[kind]
    a = [[0.0] * size for _ in range(size)]
    b = [0.0] * size
    for p in points:
        f, w, y = features(kind, p["level"]), p["weight"], math.log(p["value"])
        for i in range(size):
            b[i] += w * f[i] * y
            for j in range(size):
                a[i][j] += w * f[i] * f[j]
    return solve(a, b)


def curve_value(kind, coefficients, level):
    return math.exp(sum(c * f for c, f in zip(coefficients, features(kind, level))))


def describe_curve(kind, c):
    if kind == "constant":
        return "%.4g" % math.exp(c[0])
    if kind == "power":
        return "%.4g x level^%.3f" % (math.exp(c[0]), c[1])
    return "exp(%.4f + %.4f ln(level) + %.4f ln(level)^2)" % tuple(c)


# ---------------------------------------------------------------- factors and the model

def shrunk_factor(pairs):
    """(factor, n) of [(log ratio, weight)]: exp(sum w x / (sum w + SHRINK)), kept inside FACTOR_RANGE."""
    if not pairs:
        return 1.0, 0
    total = sum(w * x for x, w in pairs) / (sum(w for _, w in pairs) + SHRINK)
    low, high = FACTOR_RANGE
    return min(high, max(low, math.exp(total))), len(pairs)


def fit_model(points, kind):
    """The model of one column over its measured points (dicts with level, value, family, weight)."""
    coefficients = fit_curve(kind, points)
    base = {id(p): curve_value(kind, coefficients, p["level"]) for p in points}
    by_family = {}
    for p in points:
        by_family.setdefault(p["family"], []).append((math.log(p["value"] / base[id(p)]), p["weight"]))
    families = {f: shrunk_factor(pairs) for f, pairs in by_family.items()}
    by_band = {}
    for p in points:
        rest = p["value"] / base[id(p)] / families[p["family"]][0]
        by_band.setdefault(band_of(p["level"]), []).append((math.log(rest), p["weight"]))
    bands = {b: shrunk_factor(pairs) for b, pairs in by_band.items()}
    return {"kind": kind, "coefficients": coefficients, "families": families, "bands": bands, "points": len(points)}


def predict(model, level, family):
    """(value, family factor, its points, band, band factor, its points) of a monster of `level` and `family`."""
    family_factor, family_n = model["families"].get(family, (1.0, 0))
    band = band_of(level)
    band_factor, band_n = model["bands"].get(band, (1.0, 0))
    value = curve_value(model["kind"], model["coefficients"], level) * family_factor * band_factor
    return value, family_factor, family_n, band, band_factor, band_n


def loo_error(points, kind):
    """Weighted mean absolute log error of the whole model, each point predicted without itself."""
    total = weight = 0.0
    for i, p in enumerate(points):
        model = fit_model(points[:i] + points[i + 1:], kind)
        total += p["weight"] * abs(math.log(p["value"] / predict(model, p["level"], p["family"])[0]))
        weight += p["weight"]
    return total / weight


def choose(points, kinds):
    """The model of the base form with the smallest leave-one-out error (the simpler form on a tie), with the
    errors of every form compared."""
    errors = {}
    for kind in kinds:
        try:
            errors[kind] = loo_error(points, kind)
        except FitError:
            continue
    if not errors:
        raise FitError("no base form fits %d points" % len(points))
    best = min(errors, key=lambda k: (round(errors[k], 9), CURVES[k]))
    model = fit_model(points, best)
    model["loo"] = errors
    return model


def rule_error(points, rule):
    """Weighted mean absolute log error of a fixed rule (level -> value) over the points."""
    weight = sum(p["weight"] for p in points)
    return sum(p["weight"] * abs(math.log(p["value"] / max(rule(p["level"]), 1))) for p in points) / weight


# ---------------------------------------------------------------- drop chances

LEVELS = ("target", "class and family", "class and band", "class", "category", "every target")
MIN_TARGETS = {"target": 1, "class and family": 2, "class and band": 2, "class": 1, "category": 1, "every target": 1}


def keys_of(slot):
    """The key of `slot` (a dict with target, class, category, family, band) on every level, in order."""
    return {"target": slot["target"], "class and family": (slot["class"], slot["family"]),
            "class and band": (slot["class"], slot["band"]), "class": slot["class"], "category": slot["category"],
            "every target": "all"}


def chance_model(evidence):
    """{level: {key: [(target, chance, dates, sources)]}} of the evidence rows (dicts with target, class,
    category, family, band, chance, dates, source): one median chance per target, counted once under each key."""
    per_target = {}
    for row in evidence:
        per_target.setdefault(row["target"], []).append(row)
    model = {level: {} for level in LEVELS}
    for target, rows in sorted(per_target.items()):
        chance = statistics.median(r["chance"] for r in rows)
        dates = sorted({d for r in rows for d in r["dates"] if d})
        sources = sorted({r["source"] for r in rows if r["source"]})
        seen = set()
        for row in rows:
            for level, key in keys_of(row).items():
                if (level, key) in seen:
                    continue
                seen.add((level, key))
                model[level].setdefault(key, []).append((target, chance, dates, sources))
    return model


def fitted_chance(model, slot):
    """(chance of 10,000, level, key, entries) for an unmeasured slot; None when nothing was ever measured."""
    for level, key in keys_of(slot).items():
        entries = model[level].get(key, [])
        if len(entries) >= MIN_TARGETS[level]:
            chance = statistics.median(e[1] for e in entries)
            return max(1, min(10_000, int(round(chance)))), level, key, entries
    return None

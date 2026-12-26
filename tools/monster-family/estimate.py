"""K355: maximum HP, attack and defence of the monsters nobody measured, estimated per family from the measured ones.

    python tools/monster-family/estimate.py            # writes the three outputs below
    python tools/monster-family/estimate.py --check    # writes nothing, ends with 1 when an output would change

Inputs (read only; never a database):
- the monster rows as the repository holds them on `--content-ref` (default `main`): the hand-written `npc_stat`
  migrations, read by `tools/capture-content/base.py`, and `data/official-values/` (measured-values.csv,
  monster-values.csv, decided-values.csv), read from git at that ref (pinned: CONTENT_REF, main of 2026-12-26);
- the measured monster skills of `tools/monster-stats/measured/monster-skills.csv` at `--skills-ref`
  (pinned: SKILLS_REF, phase-8-ahead, the branch the statistics tool lives on);
- the client's MonsterInfoDb (family, rank, name) and MAGIC_TYPE3 of build 2026-12-17 (`data/builds`, looked for
  upwards, as a worktree has no snapshot);
- `--session FILE` (any number): the RE peer's per-monster file of a recording (raw: medians, smallest, largest
  and count of the hits, with the dungeon difficulty), and `--player-stats FILE` for the recording character;
  `session.py` solves them into values with the forms K244 (3) was fitted with. Open-world values enter the fit
  and stop their cells from being targets; dungeon rows keep their difficulty and are only reported (section 9).
  `--write-measured FILE` writes the open-world values for `tools/capture-content/generate.py --monsters`.

Outputs: the report and the per-cell CSV in docs/research/monster-stats, and data/official-values/family-estimates.csv,
which tools/capture-content/generate.py reads (K357 (1)): run this tool first, then the generator.

Model (the doc says why): value = trunc(family factor x base(level)). The base is the rule of K244 (3) for attack and
defence (`tools/capture-content/rules.py`) and a fit of the level over every measured HP for maximum HP (a power or
a log-quadratic, chosen by leave-one-out; K244 (3) has no HP rule). The family factor is the geometric mean of measured / base over the family's measured
monsters, pulled towards 1 by SHRINK pseudo-points; a family with fewer than MIN_POINTS measured monsters keeps
factor 1, which is K244 (3). Every estimate is `guessed`; a measured or decided value is never a target.
"""

import argparse
import collections
import csv
import io
import json
import math
import re
import statistics
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools/capture-content"))

import base  # noqa: E402  (tools/capture-content: the reader of the hand-written npc_stat migrations)
import session  # noqa: E402  (this folder: the per-monster file of a recording solved into values)
import rules  # noqa: E402  (tools/capture-content: the rule of K244 (3), the one place it stands in)

# The inputs are pinned, so the committed outputs are reproducible; `--content-ref main` reads the newest state.
CONTENT_REF = "4a777ea41bdff5155ba6a5c4bdcfc9b1f6690839"  # phase-7-ahead, batch 21 (2026-12-26)
SKILLS_REF = "400f46b9c024487e0dda42e0dee4ea1c5f98fb8b"  # phase-8-ahead (tools/monster-stats lives there)

OUT = ROOT / "docs/research/monster-stats"
OUT_CSV = OUT / "2026-12-26-family-estimates.csv"
OUT_REPORT = OUT / "2026-12-26-family-estimates-report.md"
OUT_ESTIMATES = ROOT / "data/official-values/family-estimates.csv"  # read by tools/capture-content/generate.py

MONSTER_INFO = "data/builds/2026-12-17/data/database/monster-info.jsonl"
CATALOG = "docs/phase-9/monster-family-catalog.csv"  # the RE peer's family catalog (MonsterInfoDb, row key)
MAGIC_TYPE3 = "data/builds/2026-12-17/dump_ram_MAGIC_TYPE3.jsonl"
SKILLS_CSV = "tools/monster-stats/measured/monster-skills.csv"
# The recordings of 2026-12-25/26 (K357), tools/monster-stats' own output by the RE peer: read as measured values.
K357_VALUES = "docs/phase-9/k357-data/k357-monster-values.csv"
K357_SKILLS = "docs/phase-9/k357-data/k357-monster-skills.csv"
OFFICIAL = "data/official-values"

COLUMNS = ("maximum_health", "damage", "defense")
COLUMN_NAME = {"maximum_health": "max HP", "damage": "attack", "defense": "defence"}
FIT_CONFIDENCE = ("good", "rough")  # measured-values.csv: "only seen" and "outdated" never enter a fit
WRITTEN = ("observed", "guessed", "confirmed")  # monster-values.csv statuses that stand in the database
MIN_POINTS = 1  # measured monsters a family needs for a factor of its own (the grid of the report, section 1a)
SHRINK = 1.0  # pseudo-points at factor 1: a family of n monsters gets exp(sum of log ratios / (n + SHRINK))
GRID = ((1, 0.0), (1, 0.5), (1, 1.0), (1, 2.0), (2, 0.0), (2, 1.0), (3, 1.0))  # (MIN_POINTS, SHRINK) compared
# The fill rule r2 of npc_stat.md section 7 (the stored HP of every unmeasured monster): exp(c0 + c1 x level).
MIN_SKILL_MONSTERS = 2  # one monster's skill hits cannot tell its skill from the character's resistance
R2 = (3.6048243724837485, 0.09567952811008364)
BOSS_RANK = 255  # EMonsterRankTypes::BossMonster (npc_template.md, npc_rank)
# K325 (content 0551, patch note 10.0.0 item 28): every Death Valley creature has + 20 % health; an estimate of the open
# world gets it on top, cut as 0551 cuts it (health x 6 / 5).
HEALTH_BONUS = (6, 5, "+ 20 % health of Death Valley (K325, content 0551)", "0551_*.sql")

# Not in any fit, with the reason. Training dummies never fight (rules.TRAINING_DUMMIES).
EXCLUDED = {
    62002: "event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken",
    62006: "event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman",
}

# MonstersFamilyGroup (crates/ro-protocol/src/generated/enums/group_05.rs, verified); 9, 180, 252 are not in it.
FAMILY = {0: "None", 11: "Arachnida", 12: "Beast", 13: "Demon", 14: "Dragon", 15: "ElementalFire",
          16: "ElementalIce", 17: "ElementalLight", 18: "FlyingCreature", 19: "Goblin", 20: "Harpy", 21: "Human",
          22: "Insectoid", 23: "Magical", 24: "Mythical", 25: "Nature", 26: "Orc", 27: "Poisonous", 28: "Rock",
          29: "SeaCreature", 30: "Troll", 31: "Undead", 32: "Zombie", 33: "Reptile"}

class InputError(Exception):
    """An input the tool refuses. Nothing is written."""


def family_label(family):
    return "%s (%d)" % (FAMILY.get(family, "not in the enum"), family)


# ---------------------------------------------------------------- inputs

def git_files(ref, paths, dest):
    """Writes `paths` (files or folders) as they stand at git `ref` under `dest`; the resolved commit."""
    commit = subprocess.run(["git", "-C", str(ROOT), "rev-parse", "--short", ref], capture_output=True, text=True)
    if commit.returncode:
        raise InputError("git ref %s: %s" % (ref, commit.stderr.strip()))
    archive = subprocess.run(["git", "-C", str(ROOT), "archive", "--format=tar", ref, *paths], capture_output=True)
    if archive.returncode:
        raise InputError("git archive %s %s: %s" % (ref, paths, archive.stderr.decode(errors="replace").strip()))
    with tarfile.open(fileobj=io.BytesIO(archive.stdout)) as tar:
        tar.extractall(dest, filter="data")
    return commit.stdout.strip()


def read_csv(path):
    if not Path(path).is_file():
        return []
    with open(path, encoding="utf8", newline="") as f:
        return list(csv.DictReader(f))


def templates(path):
    """{npc_id: {name, family, rank}} of MonsterInfoDb, by the row key (= the wire's SpawnSSid).

    A suffixed row key (`20005_0`) is a copy; it counts only for an id that has no plain row (5605 has only
    `5605_0`). The plain row 20005 is Bloodspiller, a boss; its copy `20005_0` is Cobrak."""
    out, plain = {}, set()
    for row in base.lines(path):
        npc, is_plain = row["id"], row["rowKey"] == str(row["id"])
        if is_plain or (npc not in plain and npc not in out):
            out[npc] = {"name": row["name"], "family": int(row["familyType"]), "rank": int(row["npcRank"])}
            if is_plain:
                plain.add(npc)
    return out


def with_catalog(tpl, catalog):
    """The templates with the RE family catalog (docs/phase-9/monster-family-catalog.csv, keyed by the row key):
    an id the snapshot lacks is taken from it; a plain id it holds differently is returned for the report."""
    out, disagree = dict(tpl), []
    for r in catalog:
        if not r["npc_id"].isdigit():
            continue  # a suffixed copy (`20005_0`)
        npc = int(r["npc_id"])
        row = {"name": r["name"], "family": int(r["family_type"]), "rank": int(r["npc_rank"])}
        if npc not in tpl:
            out[npc] = row
        elif tpl[npc] != row:
            disagree.append(npc)
    return out, sorted(disagree)


def magic_type3(path):
    return {row["iNum"]: row for row in base.lines(path)}


def health_bonus(migrations):
    """The monsters of HEALTH_BONUS's migration (its `(npc_id, health)` list); none without the file."""
    files = sorted(Path(migrations).glob(HEALTH_BONUS[3]))
    if not files:
        return set()
    text = files[0].read_text(encoding="utf8")
    start = text.index("UPDATE content.npc_stat")
    return {int(npc) for npc, _ in re.findall(r"\((\d+), (\d+)\)", text[start:text.index(";", start)])}


class Content:
    """The monster rows as the repository holds them: hand-written migrations and the generated overlay."""

    def __init__(self, folder):
        folder = Path(folder)
        self.hand = base.monster_stats(folder / "migrations/content")
        self.generated = {(int(r["npc_id"]), r["column_name"]): r for r in read_csv(folder / OFFICIAL / "monster-values.csv")}
        self.measured = read_csv(folder / OFFICIAL / "measured-values.csv")
        self.decided = {(int(r["npc_id"]), r["column_name"]): r for r in read_csv(folder / OFFICIAL / "decided-values.csv")}
        self.health_bonus = health_bonus(folder / "migrations/content")
        if not self.hand or not self.measured:
            raise InputError("%s holds no monster rows or no measurements" % folder)

    def current(self, npc, column):
        """(value, status, how) of a cell as the database holds it after every migration; None without one."""
        row = self.generated.get((npc, column))
        if row and row["status"] in WRITTEN and row["value"] != "":
            return int(float(row["value"])), row["status"], row["confidence"]
        cell = self.hand.get(npc, {}).get(column)
        if cell is None or cell[0] is None:
            return None
        return int(cell[0]), cell[1], "hand-written"


# ---------------------------------------------------------------- measured points

def measured_points(content, session_values, tpl):
    """{column: [point]} of every measured monster value that may enter a fit, and the list of refusals.

    `session_values`: the open-world values of `session.derive` (a dungeon row never enters a fit). A newer
    measurement replaces an older one of the same cell; a decided value (K268) stands in front of both."""
    level, best, refused = {}, {}, []
    for r in content.measured:
        npc, column = int(r["npc_id"]), r["column_name"]
        if column == "level" and r["confidence"] in FIT_CONFIDENCE:
            level[npc] = int(r["value"])
        if column not in COLUMNS:
            continue
        if r["confidence"] not in FIT_CONFIDENCE:
            refused.append((npc, column, r["value"], r["confidence"]))
            continue
        best[npc, column] = {"value": int(float(r["value"])), "dates": r["capture_dates"], "builds": r["builds"],
                             "source": "measured (%s, %s hits or sightings)" % (r["confidence"], r["observations"])}
    for v in session_values:
        npc, column = v["npc_id"], v["column"]
        if v["difficulty"]:
            continue
        if v["confidence"] not in FIT_CONFIDENCE:
            refused.append((npc, column, v["value"], v["confidence"]))
        elif column == "level":
            level[npc] = int(v["value"])
        elif column in COLUMNS:
            old = best.get((npc, column))
            if old is None or v["capture_dates"] >= old["dates"].split(";")[-1].split(" ")[-1]:
                best[npc, column] = {"value": int(v["value"]), "dates": v["capture_dates"], "builds": v["builds"],
                                     "source": "session (%s, %s hits)" % (v["confidence"], v["observations"])}
    for (npc, column), r in content.decided.items():
        if column in COLUMNS:
            old = best.get((npc, column), {})
            best[npc, column] = {"value": int(r["value"]), "dates": old.get("dates", ""), "builds": old.get("builds", ""),
                                 "source": "decided (%s)" % r["source"].split(":")[0]}
    for npc, _ in best:  # a level the database holds as observed counts as measured too
        cur = content.current(npc, "level")
        if npc not in level and cur and cur[1] in ("observed", "confirmed"):
            level[npc] = cur[0]
    points = collections.defaultdict(list)
    for (npc, column), m in sorted(best.items()):
        if npc in EXCLUDED or npc in rules.TRAINING_DUMMIES:
            continue
        if npc not in level:
            refused.append((npc, column, m["value"], "no measured level"))
            continue
        if npc not in tpl:
            raise InputError("measured monster %d is not in MonsterInfoDb" % npc)
        if m["value"] <= 0:
            refused.append((npc, column, m["value"], "not above 0"))
            continue
        value, source = m["value"], m["source"]
        if column == "maximum_health" and npc in content.health_bonus:  # back to the open world, as estimates add it
            value, source = value * HEALTH_BONUS[1] // HEALTH_BONUS[0], source + "; / 1.2 (K325, Death Valley type)"
        points[column].append({"npc": npc, "level": level[npc], "value": value, "family": tpl[npc]["family"],
                               "rank": tpl[npc]["rank"], "name": tpl[npc]["name"], "dates": m["dates"],
                               "source": source})
    return points, refused, level


# ---------------------------------------------------------------- the fit

def log_poly_fit(points, degree):
    """(c0, c1, ...) of ln(value) = c0 + c1 ln(level) + c2 ln(level)^2 ..., least squares."""
    xs = [math.log(p["level"]) for p in points]
    ys = [math.log(p["value"]) for p in points]
    if len(set(xs)) <= degree:
        raise InputError("a fit of degree %d needs %d levels" % (degree, degree + 1))
    size = degree + 1
    m = [[sum(x ** (i + j) for x in xs) for j in range(size)] + [sum(y * x ** i for x, y in zip(xs, ys))] for i in range(size)]
    for col in range(size):  # Gauss-Jordan with partial pivoting
        pivot = max(range(col, size), key=lambda r: abs(m[r][col]))
        m[col], m[pivot] = m[pivot], m[col]
        for r in range(size):
            if r != col:
                k = m[r][col] / m[col][col]
                m[r] = [a - k * b for a, b in zip(m[r], m[col])]
    return tuple(m[i][size] / m[i][i] for i in range(size))


def describe(curve):
    if len(curve) == 2:
        return "%.4g x level^%.3f" % (math.exp(curve[0]), curve[1])
    return "exp(" + " + ".join(["%.4f" % curve[0], "%.4f ln(level)" % curve[1]] +
                               ["%.4f ln(level)^%d" % (c, k) for k, c in enumerate(curve[2:], 2)]) + ")"


HP_FORMS = {1: "power fit", 2: "log-quadratic fit"}  # the forms of the HP base compared by leave-one-out


def base_curve(column, points, degree=1):
    """The base before the family factor: K244 (3) for attack and defence, a fit of `degree` for HP."""
    if column in rules.POWER:
        a, b = rules.POWER[column]
        return (math.log(a), b), "K244 (3)"
    return log_poly_fit(points, degree), "%s over %d measured" % (HP_FORMS[degree], len(points))


def base_value(curve, level):
    x = math.log(level)
    return math.exp(sum(c * x ** k for k, c in enumerate(curve)))


def family_factors(points, curve, minimum=None, shrink=None):
    """{family: (factor, n)}: the geometric mean of measured / base, pulled towards 1 by `shrink` pseudo-points."""
    minimum = MIN_POINTS if minimum is None else minimum
    shrink = SHRINK if shrink is None else shrink
    logs = collections.defaultdict(list)
    for p in points:
        logs[p["family"]].append(math.log(p["value"] / base_value(curve, p["level"])))
    return {f: (math.exp(sum(v) / (len(v) + shrink)) if len(v) >= minimum else 1.0, len(v)) for f, v in logs.items()}


def fit(column, points, by_family=True, minimum=None, shrink=None, degree=1):
    curve, curve_basis = base_curve(column, points, degree)
    factors = family_factors(points, curve, minimum, shrink) if by_family else {}
    return {"column": column, "curve": curve, "curve_basis": curve_basis, "factors": factors, "by_family": by_family,
            "degree": degree}


def factor_of(model, family):
    factor, n = model["factors"].get(family, (1.0, 0))
    return factor, n


def predict(model, level, family):
    return base_value(model["curve"], level) * factor_of(model, family)[0]


def leave_one_out(column, points, by_family, minimum=None, shrink=None, degree=1):
    """[log(measured / predicted)] with each point predicted by a fit without it."""
    errors = []
    for i, p in enumerate(points):
        rest = points[:i] + points[i + 1:]
        model = fit(column, rest, by_family, minimum, shrink, degree)
        errors.append(math.log(p["value"] / predict(model, p["level"], p["family"])))
    return errors


def judge(errors):
    """(n, middle factor, share within 1.5 x, largest factor, mean absolute log error) of log errors."""
    if not errors:
        return (0, None, None, None, None)
    off = [abs(e) for e in errors]
    return (len(off), math.exp(statistics.median(off)), sum(e <= math.log(1.5) for e in off) / len(off), math.exp(max(off)),
            statistics.fmean(off))


def grid(points, models):
    """{(minimum, shrink): {column: (mean, middle) absolute log error}} of the leave-one-out family model."""
    out = {}
    for minimum, shrink in GRID:
        out[minimum, shrink] = {}
        for c in COLUMNS:
            off = [abs(e) for e in leave_one_out(c, points[c], True, minimum, shrink, models[c]["degree"])]
            out[minimum, shrink][c] = (statistics.fmean(off), statistics.median(off))
    return out


def r2_errors(points):
    """log(measured / stored rule r2) of the measured HP: how far the HP every unmeasured monster has today is off."""
    return [math.log(p["value"] / math.trunc(math.exp(R2[0] + R2[1] * p["level"]))) for p in points]


def choose(column, points):
    """The model of a column, by the leave-one-out mean absolute log error: the base form (HP only) and whether the
    family factors are used.

    The mean, not the middle: a large miss (a monster two or five times too strong) is what a player feels."""
    degrees = (1,) if column in rules.POWER else tuple(HP_FORMS)
    forms = {}
    for degree in degrees:
        for by_family in (False, True):
            errors = leave_one_out(column, points, by_family, degree=degree)
            forms[degree, by_family] = (statistics.fmean(map(abs, errors)), errors)
    degree, by_family = min(forms, key=lambda k: forms[k][0])
    model = fit(column, points, by_family, degree=degree)
    model.update(loo_base=judge(forms[degree, False][1]), loo_family=judge(forms[degree, True][1]),
                 loo_errors={"base": forms[degree, False][1], "family": forms[degree, True][1]},
                 forms={k: v[0] for k, v in forms.items()})
    return model


# ---------------------------------------------------------------- targets and estimates

def targets(content, tpl, measured_cells):
    """[(npc, column, current, level, level_status)] of the cells marked guessed and never measured or decided."""
    out = []
    for npc in sorted(content.hand):
        if npc in rules.TRAINING_DUMMIES or npc in EXCLUDED:
            continue
        lv = content.current(npc, "level")
        if lv is None or lv[0] <= 0:
            continue
        for column in COLUMNS:
            cur = content.current(npc, column)
            if cur is None or cur[1] != "guessed":
                continue
            row = content.generated.get((npc, column))
            if (npc, column) in measured_cells or (npc, column) in content.decided:
                continue
            if row and row["confidence"] not in ("rule", "family", ""):
                continue  # a rough measurement stands as guessed with its interval: it is a measurement
            out.append((npc, column, cur, lv[0], lv[1]))
    return out


# K357 (2): the HP of a monster above this level waits for a recording that names it; it keeps the fill rule r2.
HP_HOLD_ABOVE_LEVEL = 72


def held(column, level, rank, top):
    """Why an estimate stays out of family-estimates.csv (listed in the report only), or "".

    Max HP only: its base is a fit of this tool (K244 (3) has none), so it is not stretched past what was measured,
    nor past level HP_HOLD_ABOVE_LEVEL (K357 (2)). Attack and defence already follow the K244 (3) curve at every
    level and for bosses (K245 (4))."""
    if column != "maximum_health":
        return ""
    if rank == BOSS_RANK:
        return "boss (rank 255): waits for a recording that names it (K357 (2))"
    if level > HP_HOLD_ABOVE_LEVEL:
        return "level %d above %d: waits for a recording that names it (K357 (2))" % (level, HP_HOLD_ABOVE_LEVEL)
    if level > top:
        return "level %d above the highest measured HP level %d" % (level, top)
    return ""


def estimates(content, tpl, models, points, measured_cells, levels=None):
    """The estimate of every target cell; a measured level (`levels`) stands in front of the level we hold."""
    levels = levels or {}
    dates = {c: sorted({d for p in points[c] for d in p["dates"].split(" ") if d}) for c in COLUMNS}
    top = {c: max(p["level"] for p in points[c]) for c in COLUMNS}
    out = []
    for npc, column, cur, level, level_status in targets(content, tpl, measured_cells):
        if npc in levels:
            level, level_status = levels[npc], "observed"
        t = tpl.get(npc, {"name": "", "family": 0, "rank": 0})
        model = models[column]
        factor, n = factor_of(model, t["family"])
        value = math.trunc(predict(model, level, t["family"]))
        bonus = column == "maximum_health" and npc in content.health_bonus
        if bonus:  # the official + 20 % of Death Valley's creatures, on top of the open-world estimate (K325)
            value = value * HEALTH_BONUS[0] // HEALTH_BONUS[1]
        if model["by_family"] and n >= MIN_POINTS:
            how = "K355 family %s x%.3f over %d measured" % (family_label(t["family"]), factor, n)
        else:
            how = "K355 base, family %s has no measured monster" % family_label(t["family"])
        basis = "%s, on %s %s at level %d%s; measured %s to %s" % (
            how, model["curve_basis"], describe(model["curve"]), level, "" if level_status != "guessed" else " (level guessed)",
            dates[column][0], dates[column][-1])
        if bonus:
            basis += "; then %s" % HEALTH_BONUS[2]
        out.append({"npc_id": npc, "name": t["name"], "family": t["family"], "rank": t["rank"], "level": level,
                    "held": held(column, level, t["rank"], top[column]),
                    "level_status": level_status, "column_name": column, "current": cur[0], "current_how": cur[2],
                    "estimate": value, "factor": round(factor, 4), "family_points": n, "basis": basis,
                    "k245": rules.value(column, level) if column in rules.POWER else None})
    return out


# ---------------------------------------------------------------- skills

def mid(text):
    """The middle of `a to b` (or of `a`), or None."""
    if not text:
        return None
    low, _, high = str(text).partition(" to ")
    return (int(low) + int(high or low)) / 2


def skill_points(skill_rows, type3, tpl):
    """Measured skill hits against the client's MAGIC_TYPE3: [point], one per hit kind.

    kind `first`: the first hit against `FirstDamage`; kind `tick`: one tick of a damage over time against
    `TimeDamage` (the whole amount of the table, so the ratio is small)."""
    out = []
    for r in skill_rows:
        if not r.get("skill_id"):
            continue
        row = type3.get(int(r["skill_id"]), {})
        npc = int(r["npc_id"])
        for kind, seen, table in (("first", mid(r.get("first_damage")), abs(int(row.get("FirstDamage", 0)))),
                                  ("tick", mid(r.get("tick_damage")), abs(int(row.get("TimeDamage", 0))))):
            if not seen or not table:
                continue
            out.append({"npc": npc, "name": tpl.get(npc, {}).get("name", ""), "family": tpl.get(npc, {}).get("family", 0),
                        "skill": int(r["skill_id"]), "kind": kind, "seen": seen, "table": table, "ratio": seen / table,
                        "confidence": r.get("confidence", ""), "dates": r.get("capture_dates", ""),
                        "difficulty": r.get("difficulty", "")})
    return out


def skill_factors(points):
    """{(family, kind): (factor, monsters)} where a family has MIN_SKILL_MONSTERS measured monsters of a kind: the
    geometric mean of the monsters' ratios (each monster's own mean first). Not pulled towards 1: a tick is a small
    part of the whole TimeDamage, so 1 is no neutral value here."""
    by = collections.defaultdict(dict)
    for p in points:
        if p["npc"] not in rules.TRAINING_DUMMIES and p["npc"] not in EXCLUDED:
            by[p["family"], p["kind"]].setdefault(p["npc"], []).append(math.log(p["ratio"]))
    out = {}
    for key, monsters in by.items():
        per_monster = [statistics.fmean(v) for v in monsters.values()]
        if len(per_monster) >= MIN_SKILL_MONSTERS:
            out[key] = (math.exp(statistics.fmean(per_monster)), len(per_monster))
    return out


# ---------------------------------------------------------------- outputs

def pct(new, old):
    return 100.0 * (new - old) / old if old else float("inf")


def fmt_pct(new, old, form="%+.0f %%"):
    return form % pct(new, old) if old else "from 0"


def fmt_factor(x):
    return "-" if x is None else "%.2f" % x


def fmt_share(x):
    return "-" if x is None else "%d %%" % round(100 * x)


def render_csv(rows):
    f = io.StringIO()
    w = csv.writer(f, lineterminator="\n")
    w.writerow(["npc_id", "name", "family", "rank", "level", "level_status", "column_name", "current", "current_how",
                "estimate", "change_percent", "k245_rule", "factor", "family_points", "held", "basis"])
    for r in rows:
        w.writerow([r["npc_id"], r["name"], r["family"], r["rank"], r["level"], r["level_status"], r["column_name"],
                    r["current"], r["current_how"], r["estimate"], fmt_pct(r["estimate"], r["current"], "%.1f"),
                    "" if r["k245"] is None else r["k245"], r["factor"], r["family_points"], r["held"], r["basis"]])
    return f.getvalue()


def accepted(row, models):
    """Whether an estimate goes to the generator: not held, and more than the K244 rule the generator applies itself
    (an HP estimate, or a factor fitted on the family's own measured monsters)."""
    if row["held"]:
        return False
    model = models[row["column_name"]]
    return row["column_name"] not in rules.POWER or (model["by_family"] and row["family_points"] >= MIN_POINTS)


def render_estimates(rows, models):
    """family-estimates.csv: every accepted estimate, also one that equals today's value, so that a later run of the
    generator keeps it (the generator compares, writes only the differences and never overwrites a measurement)."""
    f = io.StringIO()
    w = csv.writer(f, lineterminator="\n")
    w.writerow(["npc_id", "column_name", "value", "level", "basis"])
    for r in rows:
        if accepted(r, models):
            w.writerow([r["npc_id"], r["column_name"], r["estimate"], r["level"], r["basis"]])
    return f.getvalue()


def table(head, rows):
    out = ["| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    out += ["| " + " | ".join(str(c) for c in row) + " |" for row in rows]
    return "\n".join(out)


def render_report(models, points, refused, rows, skills, skill_fam, tpl, content, refs, grid_result):
    md = ["# K355 family estimates: the generated tables",
          "",
          "Written by `tools/monster-family/estimate.py`; never edited by hand. Method and judgement: "
          "[2026-12-26-family-estimates.md](2026-12-26-family-estimates.md). Inputs: content `%s`, skills `%s`, "
          "client build 2026-12-17, measured files: %s, session files: %s." % (
              refs["content"], refs["skills"], refs.get("measured", "none"), refs["session"] or "none"),
          ""]

    md += ["## 1. The fit per column", "",
           "Leave-one-out: each measured monster predicted by a fit without it. Factor = how many times off, up or down; "
           "the model is chosen by the mean absolute log error.", ""]
    head = ["Column", "Measured", "Base", "LOO base: mean log error", "middle", "within 1.5 x", "largest",
            "LOO family: mean log error", "middle", "within 1.5 x", "largest", "Used"]
    body = []
    for c in COLUMNS:
        m = models[c]
        jb, jf = m["loo_base"], m["loo_family"]
        body.append([COLUMN_NAME[c], jb[0], "%s (%s)" % (describe(m["curve"]), m["curve_basis"]), "%.3f" % jb[4], fmt_factor(jb[1]),
                     fmt_share(jb[2]), fmt_factor(jb[3]), "%.3f" % jf[4], fmt_factor(jf[1]), fmt_share(jf[2]), fmt_factor(jf[3]),
                     "family factors" if m["by_family"] else "base only"])
    md += [table(head, body), ""]
    forms = models["maximum_health"]["forms"]
    md += ["Max HP base forms, leave-one-out mean absolute log error: " + "; ".join(
        "%s %s %.3f" % (HP_FORMS[d], "with family factors" if f else "alone", e) for (d, f), e in sorted(forms.items())) +
        ". Used: the smallest.", ""]
    hp = judge(r2_errors(points["maximum_health"]))
    md += ["The HP every unmeasured monster holds today (fill rule r2, exp(%.4f + %.5f x L)), on the same %d measured "
           "monsters (not left out: r2 was fitted on 22 of them, so this flatters it): middle %s, within 1.5 x %s, "
           "largest %s." % (R2[0], R2[1], hp[0], fmt_factor(hp[1]), fmt_share(hp[2]), fmt_factor(hp[3])), ""]
    md += ["### 1a. The two settings, by leave-one-out", "",
           "Mean and middle absolute log error of the family model for each (minimum monsters, pseudo-points); smaller "
           "is better. Used: minimum %d, pseudo-points %g." % (MIN_POINTS, SHRINK), ""]
    head = ["Minimum", "Pseudo-points"] + ["%s mean / middle" % COLUMN_NAME[c] for c in COLUMNS]
    body = [[mn, "%g" % sh] + ["%.3f / %.3f" % g[c] for c in COLUMNS] for (mn, sh), g in sorted(grid_result.items())]
    body.append(["base only", "-"] + ["%.3f / %.3f" % (statistics.fmean(map(abs, models[c]["loo_errors"]["base"])),
                                                       statistics.median(map(abs, models[c]["loo_errors"]["base"])))
                                      for c in COLUMNS])
    md += [table(head, body), ""]

    md += ["## 2. The fit per family", "",
           "Factor = exp(sum of log(measured / base) / (n + %g)); a family with fewer than %d measured monster(s) keeps 1: "
           "the K244 (3) curve for attack and defence, the HP base for max HP. "
           "Error = the leave-one-out middle factor of the family's own monsters, base / family model." % (SHRINK, MIN_POINTS),
           ""]
    head = ["Family", "Column", "Measured monsters", "Levels", "Factor", "Error base", "Error family", "Monsters"]
    body = []
    for c in COLUMNS:
        m = models[c]
        index = {id(p): i for i, p in enumerate(points[c])}
        by = collections.defaultdict(list)
        for p in points[c]:
            by[p["family"]].append(p)
        for f in sorted(by):
            ps = by[f]
            eb = [m["loo_errors"]["base"][index[id(p)]] for p in ps]
            ef = [m["loo_errors"]["family"][index[id(p)]] for p in ps]
            factor, n = family_factors(points[c], m["curve"])[f]
            body.append([family_label(f), COLUMN_NAME[c], n, "%d to %d" % (min(p["level"] for p in ps), max(p["level"] for p in ps)),
                         "%.2f" % factor, fmt_factor(judge(eb)[1]),
                         fmt_factor(judge(ef)[1]), ", ".join("%s %d" % (p["name"], p["npc"]) for p in ps)])
    md += [table(head, body), ""]

    md += ["## 3. The measured points", ""]
    head = ["Id", "Monster", "Family", "Rank", "Column", "Level", "Measured", "Base", "Ratio", "Source", "Dates"]
    body = []
    for c in COLUMNS:
        for p in points[c]:
            bv = base_value(models[c]["curve"], p["level"])
            body.append([p["npc"], p["name"], family_label(p["family"]), p["rank"], COLUMN_NAME[c], p["level"], p["value"],
                         math.trunc(bv), "%.2f" % (p["value"] / bv), p["source"], p["dates"]])
    md += [table(head, body), ""]
    if refused:
        md += ["Not in the fit: " + "; ".join("%d %s %s (%s)" % r for r in sorted(refused, key=lambda r: (r[0], r[1], str(r[2]), r[3]))) + ". Excluded monsters: " +
               "; ".join("%d %s" % kv for kv in sorted(EXCLUDED.items())) + ".", ""]

    md += ["## 4. What changes for the guessed rows, per family", "",
           "Change = (estimate - current) / current over the guessed, never-measured cells. A cell whose estimate equals "
           "its current value is counted; \"changed\" counts what the generator changes (family-estimates.csv).", ""]
    head = ["Family", "Column", "Guessed cells", "Changed", "Middle change", "Largest change (monster)", "Held"]
    body = []
    by = collections.defaultdict(list)
    for r in rows:
        by[r["family"], r["column_name"]].append(r)
    for (f, c) in sorted(by, key=lambda k: (k[0], COLUMNS.index(k[1]))):
        rs = [r for r in by[f, c] if not r["held"]]
        hold = len(by[f, c]) - len(rs)
        if rs:
            ch = [r for r in rs if r["estimate"] != r["current"] and accepted(r, models)]
            changes = [pct(r["estimate"], r["current"]) for r in rs if r["current"]]
            worst = max(rs, key=lambda r: abs(pct(r["estimate"], r["current"])) if r["current"] else 0)
            body.append([family_label(f), COLUMN_NAME[c], len(by[f, c]), len(ch),
                         "%+.0f %%" % statistics.median(changes) if changes else "-",
                         "%s (%s %d, %d to %d)" % (fmt_pct(worst["estimate"], worst["current"]), worst["name"],
                                                   worst["npc_id"], worst["current"], worst["estimate"]), hold])
        else:
            body.append([family_label(f), COLUMN_NAME[c], len(by[f, c]), 0, "-", "-", hold])
    md += [table(head, body), ""]
    hold = [r for r in rows if r["held"]]
    md += ["Held, listed only (%d cells): estimates family-estimates.csv does not carry." % len(hold), ""]
    md += [table(["Id", "Monster", "Family", "Rank", "Level", "Column", "Current", "Estimate", "Change", "Why held"],
                 [[r["npc_id"], r["name"], family_label(r["family"]), r["rank"], r["level"], COLUMN_NAME[r["column_name"]],
                   r["current"], r["estimate"], fmt_pct(r["estimate"], r["current"]), r["held"]] for r in hold]), ""]

    md += ["## 5. Bosses against the standard formula of K245", "",
           "Bosses are the rows of rank %d (EMonsterRankTypes::BossMonster). For attack and defence the K245 standard is "
           "the rule of K244 (3); for max HP there is no standard formula, so the stored value (the fill rule r2) is the "
           "comparison." % BOSS_RANK, ""]
    head = ["Id", "Boss", "Family", "Level", "Column", "K245 / stored", "Estimate", "Difference", "%"]
    body = []
    bosses = [r for r in rows if r["rank"] == BOSS_RANK]
    for r in sorted(bosses, key=lambda r: (-abs(r["estimate"] - (r["k245"] if r["k245"] is not None else r["current"])))):
        ref = r["k245"] if r["k245"] is not None else r["current"]
        body.append([r["npc_id"], r["name"], family_label(r["family"]), "%d%s" % (r["level"], "" if r["level_status"] != "guessed" else " g"),
                     COLUMN_NAME[r["column_name"]], ref, r["estimate"], "%+d" % (r["estimate"] - ref), fmt_pct(r["estimate"], ref)])
    md += [table(head, body) if body else "No boss row is a target.", "",
           "`g`: the level itself is guessed (fill rule r1b: the highest level of its map + 5).", ""]

    md += ["## 6. Monster skills", "",
           "Measured skill hits on the character against the client's `MAGIC_TYPE3` (the value the server lands before "
           "resistance): a first hit against `FirstDamage`, one tick against the whole `TimeDamage`. A family gets a factor "
           "of a kind only with %d measured monsters that are not event monsters (their geometric mean); "
           "nothing is applied (K357 (3))." % MIN_SKILL_MONSTERS, ""]
    head = ["Id", "Monster", "Family", "Skill", "Kind", "Seen", "Table", "Ratio", "Confidence", "Dates"]
    body = [[p["npc"], p["name"], family_label(p["family"]), p["skill"], p["kind"], "%g" % p["seen"], p["table"],
             "%.4f" % p["ratio"], p["confidence"], p["dates"]] for p in skills]
    md += [table(head, body) if body else "No measured skill hit.", ""]
    md += ["Skill factors: " + ("; ".join("%s %s x%.4f over %d monsters" % (family_label(f), k, v, n)
                                           for (f, k), (v, n) in sorted(skill_fam.items()))
                                if skill_fam else "none (no family has %d measured monsters of one kind)." % MIN_SKILL_MONSTERS), ""]

    md += ["## 7. What the measurements say about the values we held", "",
           "Every open-world value of the fit that was a guess in our content before (the pinned content ref). A Death "
           "Valley type's HP is shown divided by 1.2, as it enters the fit (K325).", ""]
    head = ["Id", "Monster", "Family", "Rank", "Level", "Column", "Held before", "Measured", "Ratio"]
    body = []
    for c in COLUMNS:
        for p in points[c]:
            cur = content.current(p["npc"], c)
            if cur is None or cur[1] != "guessed" or cur[2] not in ("rule", "family", "hand-written"):
                continue  # a measured value (rough measurements stand as guessed too)
            body.append([p["npc"], p["name"], family_label(p["family"]), p["rank"], p["level"], COLUMN_NAME[c], cur[0],
                         p["value"], "%.2f" % (p["value"] / cur[0]) if cur[0] else "-"])
    md += [table(head, body) if body else "No guessed value was measured.", ""]

    n_monsters = len({r["npc_id"] for r in rows})
    n_bosses = len({r["npc_id"] for r in bosses})
    n_rows = len({npc for npc in content.hand})
    no_row = sorted(n for n, t in tpl.items() if n not in content.hand and (t["family"] or t["rank"] == BOSS_RANK))
    md += ["## 8. Counts", "",
           "- monsters with an `npc_stat` row on the content ref: %d; with at least one estimated cell: %d (bosses: %d)" % (n_rows, n_monsters, n_bosses),
           "- estimated cells: %d (different from today: %d; held: %d)" % (
               len(rows), sum(r["estimate"] != r["current"] and accepted(r, models) for r in rows), sum(bool(r["held"]) for r in rows)),
           "- client templates with a family or the boss rank but no `npc_stat` row (no level, so no estimate): %d" % len(no_row),
           ""]
    return "\n".join(md)


def render_difficulty(values, skills, listed, models, content, tpl, levels):
    """Section 9: the rows of a dungeon by difficulty (never fitted with the open world) and the open-world values the
    fit could not take (too few hits)."""
    md = ["", "## 9. Recordings: dungeon rows by difficulty, and open-world values seen too rarely", ""]
    if not values and not skills and not listed:
        return "\n".join(md + ["No recording was given.", ""])
    head = ["Difficulty", "Id", "Monster", "Level", "Column", "Value", "Interval", "Hits", "Confidence", "Open-world model",
            "Ratio"]
    body = []
    shown = [v for v in values if v["column"] in COLUMNS and (v["difficulty"] or v["confidence"] not in FIT_CONFIDENCE)]
    own = {(v["npc_id"], v["difficulty"]): v["value"] for v in values if v["column"] == "level"}  # a dungeon's own level
    for v in sorted(shown, key=lambda v: (v["difficulty"] or "~", v["npc_id"], v["column"])):
        cur = content.current(v["npc_id"], "level")
        level = own.get((v["npc_id"], v["difficulty"])) or levels.get(v["npc_id"]) or (cur[0] if cur else 0)
        t = tpl.get(v["npc_id"], {"name": "", "family": 0})
        pred = math.trunc(predict(models[v["column"]], level, t["family"])) if level > 0 else None
        body.append([v["difficulty"] or "open world", v["npc_id"], t["name"], level or "-", COLUMN_NAME[v["column"]], v["value"],
                     "%s to %s" % (v["low"], v["high"]), v["observations"], v["confidence"], pred if pred is not None else "-",
                     "%.2f" % (v["value"] / pred) if pred else "-"])
    scales = collections.defaultdict(list)
    for row in body:
        if row[0] != "open world" and row[-1] != "-":
            scales[row[0], row[4]].append(float(row[-1]))
    md += [table(head, body) if body else "None.", ""]
    if scales:
        md += ["Scale of a difficulty (middle ratio to the open-world model, monsters): " + "; ".join(
            "%s %s %.2f (%d)" % (d, c, statistics.median(v), len(v)) for (d, c), v in sorted(scales.items())) + ".", ""]
    md += ["A dungeon row keeps its difficulty: it enters no fit and no migration (one `npc_stat` row cannot hold an easy "
           "and a medium value); its ratio to the open-world model is the difficulty's scale. An open-world value seen "
           "under 5 times (`only seen`) is shown against the estimate the cell gets.", ""]
    head = ["Difficulty", "Id", "Monster", "Skill", "Kind", "Seen", "Table", "Ratio"]
    body = [[p["difficulty"], p["npc"], p["name"], p["skill"], p["kind"], "%g" % p["seen"], p["table"], "%.4f" % p["ratio"]]
            for p in skills]
    md += [table(head, body) if body else "No dungeon skill hit.", ""]
    if listed:
        md += ["Listed only: " + "; ".join("%d %s (%s)" % row for row in listed) + ".", ""]
    return "\n".join(md)


# ---------------------------------------------------------------- the run

def label(ref, commit):
    return commit if ref.startswith(commit) else "%s %s" % (ref, commit)


def run(content_folder, skills_rows, session_rows, players, tpl, type3, refs, measured_rows=(), measured_skills=()):
    content = Content(content_folder)
    session_values, session_skills, session_listed = session.derive(session_rows, players)
    session_values = session.native(measured_rows) + session_values
    session_skills = [dict(r, npc_id=int(r["npc_id"]), range=r.get("first_damage", ""),
                           difficulty="" if (r.get("difficulty") or "").lower() in session.OPEN_WORLD else r["difficulty"].lower())
                      for r in measured_skills] + session_skills
    points, refused, levels = measured_points(content, session_values, tpl)
    for c in COLUMNS:
        if len(points[c]) < 10:
            raise InputError("only %d measured %s values: too few for any fit" % (len(points[c]), c))
    models = {c: choose(c, points[c]) for c in COLUMNS}
    measured_cells = {(p["npc"], c) for c in COLUMNS for p in points[c]}
    # a cell counts as measured where the generator writes the measurement (good, rough) or a decision stands
    measured_cells |= {(int(r["npc_id"]), r["column_name"]) for r in content.measured if r["confidence"] in FIT_CONFIDENCE}
    measured_cells |= {(v["npc_id"], v["column"]) for v in session_values
                       if not v["difficulty"] and v["confidence"] in FIT_CONFIDENCE}
    rows = estimates(content, tpl, models, points, measured_cells, levels)
    skills = skill_points(skills_rows + [s for s in session_skills if not s["difficulty"]], type3, tpl)
    skills_dungeon = skill_points([s for s in session_skills if s["difficulty"]], type3, tpl)
    skill_fam = skill_factors(skills)
    report = render_report(models, points, refused, rows, skills, skill_fam, tpl, content, refs, grid(points, models))
    report += render_difficulty(session_values, skills_dungeon, session_listed, models, content, tpl, levels)
    return {"measured": session.measured_rows(session_values), "csv": render_csv(rows), "report": report, "estimates": render_estimates(rows, models), "rows": rows, "models": models,
            "points": points, "skills": skills, "skill_factors": skill_fam}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--content-ref", default=CONTENT_REF)
    ap.add_argument("--skills-ref", default=SKILLS_REF)
    ap.add_argument("--session", action="append", default=[], help="the per-monster file of a recording (session.py)")
    ap.add_argument("--player-stats", action="append", default=[], help="the recording character's stats")
    ap.add_argument("--write-measured", type=Path, help="write the open-world values for generate.py --monsters")
    ap.add_argument("--measured", action="append", help="a tools/monster-stats measured file (default: K357's)")
    ap.add_argument("--measured-skills", action="append", help="a tools/monster-stats skills file (default: K357's)")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args(argv)
    try:
        tpl, disagree = with_catalog(templates(base.find_up(ROOT, MONSTER_INFO)), read_csv(ROOT / CATALOG))
        if disagree:
            raise InputError("the family catalog and the snapshot disagree on %s" % disagree)
        type3 = magic_type3(base.find_up(ROOT, MAGIC_TYPE3))
        with tempfile.TemporaryDirectory() as tmp:
            content_dir, skills_dir = Path(tmp) / "content", Path(tmp) / "skills"
            refs = {"content": label(args.content_ref, git_files(args.content_ref, ["migrations/content", OFFICIAL], content_dir)),
                    "skills": label(args.skills_ref, git_files(args.skills_ref, [SKILLS_CSV], skills_dir)),
                    "session": ", ".join(Path(p).name for p in args.session)}
            rows = [r for p in args.session for r in read_csv(p)]
            players = [r for p in args.player_stats for r in read_csv(p)]
            measured = [r for p in (args.measured or [ROOT / K357_VALUES]) for r in read_csv(p)]
            skills = [r for p in (args.measured_skills or [ROOT / K357_SKILLS]) for r in read_csv(p)]
            refs["measured"] = ", ".join(Path(p).name for p in (args.measured or [K357_VALUES]))
            result = run(content_dir, read_csv(skills_dir / SKILLS_CSV), rows, players, tpl, type3, refs, measured, skills)
    except (InputError, base.InputError, session.SessionError) as e:
        print("refused: %s" % e, file=sys.stderr)
        return 2
    if args.write_measured:
        with open(args.write_measured, "w", encoding="utf8", newline="") as f:
            w = csv.DictWriter(f, session.MEASURED_COLUMNS, lineterminator="\n")
            w.writeheader()
            w.writerows(result["measured"])
    outputs = {OUT_CSV: result["csv"], OUT_REPORT: result["report"], OUT_ESTIMATES: result["estimates"]}
    stale = [p for p, text in outputs.items() if not p.is_file() or p.read_text(encoding="utf8") != text]
    if args.check:
        for p in stale:
            print("would change: %s" % p.relative_to(ROOT))
        return 1 if stale else 0
    OUT.mkdir(parents=True, exist_ok=True)
    for p, text in outputs.items():
        p.write_text(text, encoding="utf8", newline="\n")
    rows = result["rows"]
    print("%d estimated cells of %d monsters, %d different from today, %d held; written: %s" % (
        len(rows), len({r["npc_id"] for r in rows}), sum(r["estimate"] != r["current"] and accepted(r, result["models"]) for r in rows),
        sum(bool(r["held"]) for r in rows),
        ", ".join(str(p.relative_to(ROOT)) for p in outputs)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

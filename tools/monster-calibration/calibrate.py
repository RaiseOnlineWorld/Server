"""K400: every monster nobody measured gets its combat values and its drop chances from a fit over every measurement.

    python tools/monster-calibration/calibrate.py            # refits and writes the files and ONE new migration
    python tools/monster-calibration/calibrate.py --check    # writes nothing; exit 1 when a run would change something
        --root     the checkout that is written (default: the one this file is in)
        --number   the migration's number (default: the next free one of the block 9000 to 9999)

Run it after every official recording, once the capture tools and their generators have taken the recording in
(docs/tools/monster-calibration.md). It never touches a database and never edits an older migration.

Inputs (repository files only): the hand-written npc_stat migrations (tools/capture-content/base.py) and
data/official-values/ (monster-values.csv, measured-values.csv, decided-values.csv, the chance file of the served
lists build-2026-12-17/drop-chances.csv), the K357 per-monster values (docs/phase-9/k357-data), and of the served
client build's snapshot the monster table (family, rank), the drop lists and the item kinds.

Outputs:
    data/official-values/calibrated-values.csv                 combat values of the fit, read by tools/capture-content
    data/official-values/calibration/floors.csv                 the floor of HP and attack per monster (the heavy test)
    data/official-values/calibration/last-run.md                the fit: curves, factors, outliers, bosses (K245)
    data/official-values/build-2026-12-17/fitted-chances.csv    the chances the fit gave unmeasured slots
    data/official-values/build-2026-12-17/drop-chances.csv      the copy's chance file, the fitted rows merged in
    data/official-values/{monster-values,measured-values}.csv   and last-run.md, through tools/capture-content
    migrations/content/9NNN_monster_calibration.sql             the differences, guarded like the other generators'

Rules: a measured, decided or sourced value always wins and is never a target; every value of the fit is `guessed`
with a basis that names the fit and the day of the newest measurement it used (K238, K239, K400).
"""

import argparse
import collections
import csv
import importlib.util
import io
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools/capture-content"))
sys.path.insert(0, str(HERE))

import base  # noqa: E402  (tools/capture-content)
import generate  # noqa: E402  (tools/capture-content: the npc_stat values go through its tracked files)
import report  # noqa: E402
import sql  # noqa: E402
from base import InputError  # noqa: E402

import fit  # noqa: E402  (this folder)


def _load_lists_module():
    spec = importlib.util.spec_from_file_location("drop_lists", ROOT / "tools/drop-list-chances/lists.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


lists_mod = _load_lists_module()

FOLDER = "data/official-values"
CALIBRATION = FOLDER + "/calibration"
CHANCES = FOLDER + "/build-2026-12-17/drop-chances.csv"  # the copy's file of the served lists (ro-import official.rs)
FITTED_CHANCES = FOLDER + "/build-2026-12-17/fitted-chances.csv"
LIST_BUILD = "2026-12-23"  # the served client build (config/production.toml); its lists name the slots
SHARED_BUILDS = ("2026-12-17",)  # builds whose copy reads the same chance file (ro-import official.rs)
K357_VALUES = "docs/phase-9/k357-data/k357-monster-values.csv"
MIGRATIONS = "migrations/content"
MARK = "K400 "  # every basis of the fit starts with it

# Hit and evade rates are not here: no recording measures them (they keep the rule of npc_stat.md section 7).
COLUMNS = ("maximum_health", "damage", "defense", "attack_delay", "maximum_mana", "experience", "money")
FORMS = {"maximum_health": ("power", "logquad"), "damage": ("power", "logquad"), "defense": ("power", "logquad"),
         "attack_delay": ("constant", "power"), "maximum_mana": ("constant", "power", "logquad"),
         "experience": ("constant", "power"), "money": ("power", "logquad")}
NAME = {"maximum_health": "HP", "damage": "attack", "defense": "defence", "attack_delay": "attack delay",
        "maximum_mana": "MP", "experience": "experience", "money": "gold"}
# A reward of 0 written by hand is a decision (the training dummies, the seasonal Santa Claus: K161's approval table),
# never a target of the fit.
ZERO_IS_DECIDED = ("experience", "money")
# Experience is fitted as a share of the monster's own HP (the shape of the fill rule r9, 0.349 x HP): the recordings
# measure it only up to level 26, and a share of the HP carries it to every level the HP fit reaches.
RELATIVE = {"experience": "maximum_health"}
WEIGHT = {"good": 1.0, "rough": 0.7, "only seen": 0.4}  # a measurement's weight in a fit by its confidence
DECIDED_WEIGHT = 1.0
WRITTEN = ("observed", "guessed", "confirmed")  # monster-values.csv statuses that stand in the database
ESTIMATED = ("rule", "family", "calibrated", "")  # monster-values.csv confidences that are no measurement
DEFENCE_BOUND = 1500  # the defence solver's upper bound (re-k357): a value at it is no measurement
FLOOR_SHARE = 0.5  # a monster's floor of HP and attack: this share of its fitted value
HEALTH_BONUS = (6, 5, "+ 20 % health of Death Valley (K325, content 0551)")
BOSS_RANK = 255  # EMonsterRankTypes::BossMonster
K244 = {"damage": (0.227, 2.10), "defense": (7.99, 0.98)}  # the standard rule (K244 (3), K245 (4))
# Never in a fit and never a target, with the reason. Training dummies never fight.
EXCLUDED = {
    62002: "event monster (Snowman): a fixed 200 HP at level 70 and a fixed 20 per hit taken",
    62006: "event monster (Chestmunch): a fixed 200 HP at level 70, as the Snowman",
    505050: "training dummy", 505051: "training dummy", 505052: "training dummy",
}
# Seasonal monsters whose lists carry the publisher's own event chances: no evidence for field monsters.
EVENT_LISTS = {62001: "Santa Claus", 62002: "Snowman", 62006: "Chestmunch", 62018: "Ayaz Ata", 62020: "Santa Claus"}
# K410 (14): a boss whose lists carry a decided chance of their own (forum thread 20957: 50 % without Farm Premium): no
# evidence for field monsters either.
OWN_LISTS = {21005: "Balrog of Titan's Arena"}
# K404 (4): a sourced chance that holds for the named monsters only: no evidence for any other monster's slot.
OWN_ONLY = {("item", 389044000): ({62010, 62011, 62012, 62013},
                                  "K404 (4): the 15 % of K236 holds for the four Death Valley mini bosses only")}
# K404 (4): the Skill Book is of kind 97 (a potion) in ITEMBASE, but it teaches a skill as a scroll upgrades an item;
# its slots on other monsters take the scroll class's rate (a lower fitted rate, guessed), not the potions'.
CLASS_OVERRIDE = {389044000: ("scroll item", "scroll")}
# K402 (1): the butchery (skinning) animals drop a box now and then, not every kill: their fitted chances take this share
# (guessed) until a drop tally measures them.
BUTCHERY_ANIMALS = {55001: "Wolf", 55002: "Zebra", 55003: "Bear", 55004: "Elephant", 55005: "Boar", 55006: "Chicken",
                    55007: "Stag", 55008: "Leopard", 55009: "Tiger"}
BUTCHERY_SHARE = 0.5
NO_BOX_FAMILIES = (180, 181, 252)  # the client never drops a box for them (npc_stat.md, family_type)
# EItemClass weapons, armour and jewellery. Not 100 (`ItemClassLauncher` in the enum): in Rise's ITEMBASE kind 100 is
# the gathering materials (Oak Wood, Copper Ore, Raw Meat ...), so they count as "other".
EQUIPMENT_KINDS = {11, 21, 22, 31, 32, 41, 42, 51, 52, 60, 70, 71, 80, 91, 92, 93, 94, 95, 96, 110, 120, 130, 172,
                   173, 181, 210, 220, 230, 240}
POTION_KIND, SCROLL_KIND = 97, 98
CHANCE_COLUMNS = ["drop_table_id", "slot_number", "item_id", "drop_group_id", "list_entry_id", "chance", "class", "rule",
                  "basis"]
FLOOR_COLUMNS = ["npc_id", "level", "family", "maximum_health_floor", "damage_floor", "exempt"]
VALUE_COLUMNS = ["npc_id", "column_name", "value", "level", "day", "basis"]
# MonstersFamilyGroup (crates/ro-protocol/src/generated/enums/group_05.rs); 9 is not in it.
FAMILY = {0: "None", 11: "Arachnida", 12: "Beast", 13: "Demon", 14: "Dragon", 15: "ElementalFire",
          16: "ElementalIce", 17: "ElementalLight", 18: "FlyingCreature", 19: "Goblin", 20: "Harpy", 21: "Human",
          22: "Insectoid", 23: "Magical", 24: "Mythical", 25: "Nature", 26: "Orc", 27: "Poisonous", 28: "Rock",
          29: "SeaCreature", 30: "Troll", 31: "Undead", 32: "Zombie", 33: "Reptile"}


def family_label(family):
    return "%s (%d)" % (FAMILY.get(family, "not in the enum"), family)


def read_csv(path):
    path = Path(path)
    if not path.is_file():
        return []
    with open(path, encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def csv_text(columns, rows):
    out = io.StringIO()
    writer = csv.DictWriter(out, columns, extrasaction="ignore", lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return out.getvalue()


def number(text):
    return None if text in ("", None) else int(float(text))


def dates_of(text):
    return [d for d in (text or "").replace(" ", ";").split(";") if d]


# ---------------------------------------------------------------- inputs

class Inputs:
    """Everything the fit reads, from the repository at `root` and the snapshot of the served build."""

    def __init__(self, root):
        root = Path(root)
        self.root = root
        self.fitted = set()
        self.hand = base.monster_stats(root / MIGRATIONS, None, self.fitted)
        self.written = {(int(r["npc_id"]), r["column_name"]): r for r in read_csv(root / FOLDER / "monster-values.csv")}
        self.measured = read_csv(root / FOLDER / "measured-values.csv")
        self.k357 = read_csv(root / K357_VALUES)
        self.decided = {(int(r["npc_id"]), r["column_name"]): r for r in read_csv(root / FOLDER / "decided-values.csv")}
        self.chances = read_csv(root / CHANCES)
        self.previous = {(int(r["drop_table_id"]), int(r["slot_number"])): r for r in read_csv(root / FITTED_CHANCES)}
        if not self.hand or not self.measured or not self.chances:
            raise InputError("%s holds no monster rows, no measurements or no chance file" % root)
        snapshot = base.find_up(root, "data/builds/%s/dump_ram_RATE_INFO_MONSTER.jsonl" % LIST_BUILD).parent
        self.templates = templates(snapshot / "data/database/monster-info.jsonl")
        self.lists = lists_mod.load(snapshot)
        self.shared = [lists_mod.load(base.find_up(root, "data/builds/%s/%s" % (b, lists_mod.MONSTER_LIST)).parent)
                       for b in SHARED_BUILDS]
        self.kinds = {row["Num"]: row["Kind"] for row in base.lines(snapshot / "dump_ram_ITEMBASE.jsonl")}
        self.health_bonus = health_bonus(root / MIGRATIONS)
        self.difficulty = {int(r["npc_id"]): r["difficulty"] for r in self.k357 if r.get("difficulty")}

    def family(self, npc):
        t = self.templates.get(npc)
        if t is not None:
            return t["family"]
        cell = self.hand.get(npc, {}).get("family_type")
        return int(cell[0]) if cell and cell[0] is not None else 0

    def rank(self, npc):
        t = self.templates.get(npc)
        if t is not None:
            return t["rank"]
        cell = self.hand.get(npc, {}).get("npc_rank")
        return int(cell[0]) if cell and cell[0] is not None else 0

    def current(self, npc, column):
        """(value, status, how) of a cell as the database holds it after every migration; None without one."""
        row = self.written.get((npc, column))
        if row and row["status"] in WRITTEN and row["value"] != "":
            return number(row["value"]), row["status"], row["confidence"]
        cell = self.hand.get(npc, {}).get(column)
        if cell is None or cell[0] is None:
            return None
        return int(cell[0]), cell[1], "hand-written"


def templates(path):
    """{npc: {name, family, rank}} of MonsterInfoDb by the row key; a suffixed copy counts only without a plain row."""
    out, plain = {}, set()
    for row in base.lines(path):
        npc, is_plain = row["id"], row["rowKey"] == str(row["id"])
        if is_plain or (npc not in plain and npc not in out):
            out[npc] = {"name": row["name"], "family": int(row["familyType"]), "rank": int(row["npcRank"])}
            if is_plain:
                plain.add(npc)
    return out


def health_bonus(migrations):
    """The monsters whose HP content 0551 raised by 20 % (K325)."""
    files = sorted(Path(migrations).glob("0551_*.sql"))
    if not files:
        return set()
    text = files[0].read_text(encoding="utf8")
    start = text.index("UPDATE content.npc_stat")
    body = text[start:text.index(";", start)]
    out = set()
    for line in body.splitlines():
        line = line.strip().rstrip(",")
        if line.startswith("(") and line.endswith(")"):
            npc = line[1:-1].split(",")[0].strip()
            if npc.isdigit():
                out.add(int(npc))
    return out


# ---------------------------------------------------------------- monster values

def measured_points(inp):
    """({column: [point]}, [refused]) of every measurement that may enter a fit."""
    best = {}
    for r in inp.measured:
        best[int(r["npc_id"]), r["column_name"]] = dict(r, weight=WEIGHT.get(r["confidence"]))
    for r in inp.k357:
        key = (int(r["npc_id"]), r["column"])
        if key not in best:
            best[key] = dict(r, column_name=r["column"], weight=WEIGHT.get(r["confidence"]))
    levels = {npc: int(float(r["value"])) for (npc, column), r in best.items()
              if column == "level" and r["confidence"] in ("good", "rough")}
    for (npc, column), r in inp.decided.items():
        if column in COLUMNS:
            old = best.get((npc, column), {})
            best[npc, column] = {"value": r["value"], "low": "", "high": "", "confidence": "decided",
                                 "capture_dates": old.get("capture_dates", ""), "weight": DECIDED_WEIGHT,
                                 "source": r["source"].split(":")[0]}
    points, refused = collections.defaultdict(list), []
    for (npc, column), r in sorted(best.items()):
        if column not in COLUMNS:
            continue
        why = None
        value = number(r["value"])
        level = levels.get(npc)
        if level is None:
            cur = inp.current(npc, "level")
            level = cur[0] if cur else None
        if r["weight"] is None:
            why = "confidence %s" % r["confidence"]
        elif npc in EXCLUDED:
            why = EXCLUDED[npc]
        elif inp.difficulty.get(npc) == "easy":
            why = "a dungeon monster of the EASY mode (K357 (9)): reported, not fitted"
        elif value is None or value <= 0:
            why = "not above 0"
        elif level is None or level <= 0:
            why = "no level"
        elif column in ("damage", "defense") and r["confidence"] != "decided" and (
                number(r["low"]) == 0 or (column == "defense" and (number(r["high"]) or 0) >= DEFENCE_BOUND)):
            why = "at the bound of the solver (re-k357): no measurement"
        if why:
            refused.append((npc, column, r["value"], why))
            continue
        if column == "maximum_health" and npc in inp.health_bonus:
            value = value * HEALTH_BONUS[1] // HEALTH_BONUS[0]  # back to the open world (K325)
        if column in RELATIVE:
            whole = best.get((npc, RELATIVE[column]))
            whole = number(whole["value"]) if whole and whole.get("weight") else None
            if whole is None:
                cur = inp.current(npc, RELATIVE[column])
                whole = cur[0] if cur else None
            if not whole:
                refused.append((npc, column, r["value"], "no %s to share" % NAME[RELATIVE[column]]))
                continue
            value = value / whole
        points[column].append({"npc": npc, "level": level, "value": value, "family": inp.family(npc),
                               "rank": inp.rank(npc), "weight": r["weight"], "confidence": r["confidence"],
                               "dates": dates_of(r.get("capture_dates")), "measured": number(r["value"]),
                               "level_measured": npc in levels})
    return points, refused


def stat_models(points):
    models = {}
    for column in COLUMNS:
        if not points.get(column):
            raise InputError("no measurement of %s enters the fit" % column)
        models[column] = fit.choose(points[column], FORMS[column])
        models[column]["day"] = max(d for p in points[column] for d in p["dates"]) if any(
            p["dates"] for p in points[column]) else ""
        models[column]["first"] = min((d for p in points[column] for d in p["dates"]), default="")
    return models


def is_target(inp, npc, column):
    """Whether the cell is guessed and nobody measured, decided or fitted it to recorded hits."""
    cell = inp.hand.get(npc, {}).get(column)
    if cell is None or cell[1] != "guessed" or (npc, column) in inp.fitted or (npc, column) in inp.decided:
        return False
    if column in ZERO_IS_DECIDED and cell[0] == 0:
        return False
    row = inp.written.get((npc, column))
    return not (row and row["status"] in WRITTEN and row["confidence"] not in ESTIMATED)


def estimate(inp, models, npc, column, level, whole=None):
    """(value, basis) of the fit for one monster value; `whole`: the monster's own value a RELATIVE column is a
    share of."""
    model = models[column]
    family = inp.family(npc)
    value, ff, fn, band, bf, bn = fit.predict(model, level, family)
    share = value
    if column in RELATIVE:
        value = share * whole
    bonus = column == "maximum_health" and npc in inp.health_bonus
    if bonus:
        value = value * HEALTH_BONUS[0] / HEALTH_BONUS[1]
    lv = inp.current(npc, "level")
    basis = "%sfit to %s: %s %s at level %d%s x family %s %.3f over %d x band %s %.3f over %d; %d measured, recorded %s to %s" % (
        MARK, model["day"], NAME[column], fit.describe_curve(model["kind"], model["coefficients"]), level,
        " (level guessed)" if lv and lv[1] == "guessed" else "", family_label(family), ff, fn, fit.band_label(band),
        bf, bn, model["points"], model["first"], model["day"])
    if bonus:
        basis += "; then %s" % HEALTH_BONUS[2]
    if column in RELATIVE:
        basis = basis.replace("%s %s at level" % (NAME[column], fit.describe_curve(model["kind"], model["coefficients"])),
                              "%s %.4g x %s %d (share %s) at level" % (
                                  NAME[column], share, NAME[RELATIVE[column]], whole,
                                  fit.describe_curve(model["kind"], model["coefficients"])), 1)
    return max(1, math.trunc(value)), basis


def stat_rows(inp, models):
    """(calibrated rows, floor rows) of every monster with a row of ours."""
    values, floors = [], []
    for npc in sorted(inp.hand):
        lv = inp.current(npc, "level")
        if npc in EXCLUDED or lv is None or lv[0] <= 0:
            floors.append({"npc_id": npc, "level": lv[0] if lv else "", "family": inp.family(npc),
                           "exempt": EXCLUDED.get(npc, "no level")})
            continue
        level = lv[0]
        floor = {"npc_id": npc, "level": level, "family": inp.family(npc), "exempt": ""}
        final = {}  # the value each column holds after this run: the fit's for a target, else the current one
        for column in COLUMNS:
            whole = final.get(RELATIVE.get(column))
            value, basis = estimate(inp, models, npc, column, level, whole)
            cur = inp.current(npc, column)
            final[column] = value if is_target(inp, npc, column) else (cur[0] if cur else value)
            if column in ("maximum_health", "damage"):
                floor[column + "_floor"] = max(1, math.trunc(value * FLOOR_SHARE))
            if is_target(inp, npc, column):
                values.append({"npc_id": npc, "column_name": column, "value": value, "level": level,
                               "day": models[column]["day"], "basis": basis})
        floors.append(floor)
    return values, floors


# ---------------------------------------------------------------- drop chances

def category(kind):
    if kind in EQUIPMENT_KINDS:
        return "equipment"
    return {POTION_KIND: "potion", SCROLL_KIND: "scroll"}.get(kind, "other")


def item_category(inp, item):
    kind = inp.kinds.get(item, inp.kinds.get(item // 1000 * 1000))
    return category(kind)


def target_class(inp, entry):
    """(class, category) of what a list entry gives; None for a group without members (it gives nothing)."""
    if entry.item_id is not None:
        if entry.item_id in CLASS_OVERRIDE:
            return CLASS_OVERRIDE[entry.item_id]
        cat = item_category(inp, entry.item_id)
        return "%s item" % cat, cat
    members = inp.lists.members.get(entry.group_id, [])
    if not members:
        return None
    counts = collections.Counter(item_category(inp, m.item_id) for m in members)
    cat = sorted(counts.items(), key=lambda kv: (-kv[1], kv[0]))[0][0]
    return "%s group" % cat, cat


def same_slot(other, npc, entry):
    """Whether another build's list (sharing the chance file) names the same thing in this slot, or has no such slot."""
    entries = other.entries.get(npc, [])
    return entry.slot > len(entries) or entries[entry.slot - 1].names() == entry.names()


def target_name(entry):
    return ("item", entry.item_id) if entry.item_id is not None else ("group", entry.group_id)


def level_band(inp, npc):
    lv = inp.current(npc, "level")
    return fit.band_of(lv[0]) if lv and lv[0] > 0 else None


OWN_COUNT = "; own count: "  # a fitted row over a listed count keeps the count's evidence and basis behind this


def own_rows(inp):
    """{(table, slot): row} of the chance file without the rows of an earlier fit; a fitted row that stood over a
    listed count (seen once or never) gives that count back."""
    out = {}
    for r in inp.chances:
        key = (int(r["drop_table_id"]), int(r["slot_number"]))
        if not r["basis"].startswith(MARK):
            out[key] = r
        elif OWN_COUNT in r["basis"]:
            out[key] = dict(r, chance="0", verified_on="", status="listed", basis=r["basis"].split(OWN_COUNT, 1)[1])
    return out


def evidence(inp, rows):
    """The measured or sourced chances above 0 of the served lists (no event list, no placeholder)."""
    out = []
    for (npc, slot), r in sorted(rows.items()):
        if r["status"] not in ("observed", "guessed", "verified") or not number(r["chance"]) or npc in EVENT_LISTS \
                or npc in OWN_LISTS:
            continue
        if inp.difficulty.get(npc) == "easy":
            continue  # a dungeon's boxes (EASY mode, K357 (9)) are no evidence for the open world: reported only
        entries = inp.lists.entries.get(npc, [])
        if not 0 < slot <= len(entries):
            continue
        entry = entries[slot - 1]
        if entry.names() != (number(r["item_id"]) or number(r["drop_group_id"])):
            continue
        klass = target_class(inp, entry)
        if klass is None or npc in OWN_ONLY.get(target_name(entry), ((), ""))[0]:
            continue
        source = "recorded %s" % r["verified_on"] if r["verified_on"] else r["basis"].split(":")[0]
        out.append({"target": target_name(entry), "class": klass[0], "category": klass[1], "family": inp.family(npc),
                    "band": level_band(inp, npc), "chance": number(r["chance"]),
                    "dates": dates_of(r["capture_dates"]) if r["verified_on"] else [], "source": source,
                    "monster": npc})
    return out


def describe_target(target):
    return "%s %d" % target


def chance_basis(day, chance, how, key, entries, cap, butchery=False):
    if how == "target":
        text = "the same %s measured or sourced on other monsters (%s)" % (
            describe_target(key), "; ".join(sorted({s for e in entries for s in e[3]})))
    else:
        text = "median of %d measured or sourced target(s) of %s %s (%s)" % (
            len(entries), how, key if isinstance(key, str) else " / ".join(
                fit.band_label(k) if isinstance(k, tuple) else str(k) for k in key),
            ", ".join("%s %.4g %%" % (describe_target(e[0]), e[1] / 100) for e in entries[:6]) + (
                ", ..." if len(entries) > 6 else ""))
    dates = sorted({d for e in entries for d in e[2]})
    out = "%sfit to %s: %.4g %%, %s" % (MARK, day, chance / 100, text)
    if dates:
        out += "; recorded %s to %s" % (dates[0], dates[-1])
    if butchery:
        out += "; then x %g: a butchery animal drops a box now and then, not every kill (K402 (1))" % BUTCHERY_SHARE
    if cap is not None:
        out += "; capped at %.4g %%, the upper bound of this slot's own count" % (cap / 100)
    return out


def chance_rows(inp):
    """(fitted rows, report lines) for every slot of the served lists that has neither a measured nor a sourced
    chance; a slot whose own count saw it once or never keeps the fit under its count's upper bound."""
    rows = own_rows(inp)
    ev = evidence(inp, rows)
    model = fit.chance_model(ev)
    day = max((d for e in ev for d in e["dates"]), default="")
    fitted, skipped = [], collections.Counter()
    for npc in sorted(inp.lists.entries):
        if inp.family(npc) in NO_BOX_FAMILIES:
            skipped["a family that never drops a box"] += len(inp.lists.entries[npc])
            continue
        box = inp.hand.get(npc, {}).get("item")
        if box and box[0] is not None and box[0] < 0:
            skipped["box mode: no drops"] += len(inp.lists.entries[npc])
            continue
        for entry in inp.lists.entries[npc]:
            own = rows.get((npc, entry.slot))
            if own is not None and own["status"] != "listed":
                continue
            if any(not same_slot(other, npc, entry) for other in inp.shared):
                skipped["a slot number that names something else in the lists of %s" % ", ".join(SHARED_BUILDS)] += 1
                continue
            klass = target_class(inp, entry)
            if klass is None:
                skipped["a group without members"] += 1
                continue
            slot = {"target": target_name(entry), "class": klass[0], "category": klass[1], "family": inp.family(npc),
                    "band": level_band(inp, npc)}
            got = fit.fitted_chance(model, slot)
            if got is None:
                skipped["nothing measured yet"] += 1
                continue
            chance, how, key, entries = got
            butchery = npc in BUTCHERY_ANIMALS
            if butchery:
                chance = max(1, int(round(chance * BUTCHERY_SHARE)))
            cap = number(own["high"]) if own is not None and own.get("high") not in ("", None) else None
            if cap is not None and cap < chance:
                chance = max(1, cap)
            else:
                cap = None
            fitted.append({"drop_table_id": npc, "slot_number": entry.slot, "item_id": entry.item_id or "",
                           "drop_group_id": entry.group_id if entry.item_id is None else "",
                           "list_entry_id": entry.entry_id, "chance": chance, "class": klass[0], "rule": how,
                           "basis": chance_basis(day, chance, how, key, entries, cap, butchery), "own": own})
    return fitted, skipped, ev, model, day


def merged_chance_file(inp, fitted):
    """The copy's chance file with the fitted rows in place of an earlier fit's rows and of a listed count's 0."""
    columns = list(inp.chances[0].keys())
    rows = own_rows(inp)
    for f in fitted:
        own = f["own"] or {}
        rows[f["drop_table_id"], f["slot_number"]] = {
            **{c: own.get(c, "") for c in columns}, "drop_table_id": f["drop_table_id"],
            "slot_number": f["slot_number"], "item_id": f["item_id"], "drop_group_id": f["drop_group_id"],
            "chance": f["chance"], "verified_on": "", "status": "guessed", "confidence": own.get("confidence") or "fit",
            "builds": own.get("builds", ""),
            "basis": f["basis"] + (OWN_COUNT + own["basis"] if own.get("basis") else "")}
    return csv_text(columns, [rows[k] for k in sorted(rows)])


def chance_changes(inp, fitted):
    """[(row, old, new, verified_on)] of every slot whose chance a database copied before must change."""
    rows = own_rows(inp)
    new = {(f["drop_table_id"], f["slot_number"]): f for f in fitted}
    out = []
    for key in sorted(set(new) | set(inp.previous)):
        npc, slot = key
        entries = inp.lists.entries.get(npc, [])
        if not 0 < slot <= len(entries):
            continue
        entry = entries[slot - 1]
        own = rows.get(key)
        own_chance = number(own["chance"]) if own is not None and own["status"] != "listed" else 0
        old = number(inp.previous[key]["chance"]) if key in inp.previous else own_chance
        if key in new:
            chance, verified = new[key]["chance"], None
        else:
            chance, verified = own_chance or 0, (own["verified_on"] or None) if own is not None else None
        if old != chance:
            out.append((entry, old or 0, chance, verified))
    return out


CHANCE_SQL = """\
-- Drop chances of the lists of client build {build} (ro-import copy-drops, build-2026-12-17/drop-chances.csv): only a
-- slot whose list row is the build's own (id, monster and item of RATE_INFO_MONSTER) and that still holds what the copy
-- or the calibration before gave it; any other value is an operator's own, stays, and is named in a WARNING.
CREATE TEMPORARY TABLE calibrated_chance (
    drop_table_id integer, slot_number smallint, item_id integer, drop_group_id integer, list_entry_id integer,
    old_rate integer, new_rate integer, verified_on date
) ON COMMIT DROP;
INSERT INTO calibrated_chance VALUES
{rows};

UPDATE content.monster_drop_slot AS s SET drop_rate = v.new_rate, verified_on = v.verified_on
FROM calibrated_chance AS v
JOIN content.monster_drop_info AS i
  ON i.monster_drop_info_id = v.list_entry_id AND i.npc_id = v.drop_table_id
 AND i.item_or_pool_id = coalesce(v.item_id, v.drop_group_id)
WHERE s.drop_table_id = v.drop_table_id AND s.slot_number = v.slot_number
  AND s.item_id IS NOT DISTINCT FROM v.item_id AND s.drop_group_id IS NOT DISTINCT FROM v.drop_group_id
  AND s.drop_rate IN (v.old_rate, v.new_rate);

DO $$
DECLARE r record;
BEGIN
    FOR r IN SELECT v.drop_table_id, v.slot_number, s.drop_rate, v.new_rate
             FROM calibrated_chance AS v
             JOIN content.monster_drop_info AS i
               ON i.monster_drop_info_id = v.list_entry_id AND i.npc_id = v.drop_table_id
              AND i.item_or_pool_id = coalesce(v.item_id, v.drop_group_id)
             JOIN content.monster_drop_slot AS s USING (drop_table_id, slot_number)
             WHERE s.drop_rate IS DISTINCT FROM v.new_rate ORDER BY 1, 2
    LOOP
        RAISE WARNING 'drop table % slot %: keeps its own chance % (calibrated: %)', r.drop_table_id, r.slot_number, r.drop_rate, r.new_rate;
    END LOOP;
END $$;
"""


def chance_sql(changes):
    rows = ",\n".join("    (%d, %d, %s, %s, %d, %d, %d, %s)" % (
        e.monster, e.slot, sql.cell(e.item_id), sql.cell(e.group_id if e.item_id is None else None), e.entry_id, old, new,
        sql.cell(verified)) for e, old, new, verified in changes)
    return CHANCE_SQL.format(build=LIST_BUILD, rows=rows)


# ---------------------------------------------------------------- the report

def boss_lines(points, models):
    """K245 (4): every measured boss against the standard formula (K244 (3)) and the fit's base."""
    out = []
    for column in COLUMNS:
        model = models[column]
        for p in points[column]:
            if p["rank"] != BOSS_RANK:
                continue
            standard = (lambda f, e: f * p["level"] ** e)(*K244[column]) if column in K244 else None
            base_value = fit.curve_value(model["kind"], model["coefficients"], p["level"])
            out.append("| %d | %s | %d | %s | %s | %.0f | %.2f |" % (
                p["npc"], NAME[column], p["level"], p["measured"],
                "%.0f (x%.2f)" % (standard, p["value"] / standard) if standard else "none (no rule)",
                base_value, p["value"] / base_value))
    return out


def outlier_lines(points, models, inp):
    out = []
    for column in COLUMNS:
        for p in points[column]:
            pred = fit.predict(models[column], p["level"], p["family"])[0]
            off = p["value"] / pred
            if off > 2 or off < 0.5:
                name = inp.templates.get(p["npc"], {}).get("name", "")
                out.append("| %d %s | %s | %d | %s | %.0f | %.2f | %s |" % (
                    p["npc"], name, NAME[column], p["level"], p["measured"], pred, off, p["confidence"]))
    return out


def report_page(inp, points, refused, models, values, floors, fitted, skipped, ev, chance_model, number_, chances_changed,
                value_changes):
    out = ["# K400 monster calibration: the last run", "",
           "Written by `tools/monster-calibration/calibrate.py`; never edited by hand. Migration: %s." % (
               "`%s`" % number_ if number_ else "none"), "",
           "## Monster values", "",
           "value = base(level) x family factor x band factor; weights: good 1, rough 0.7, only seen 0.4, decided 1;"
           " factors shrunk towards 1 by %g pseudo-point(s), kept inside %g to %g." % (fit.SHRINK, *fit.FACTOR_RANGE), "",
           "| Value | Points | Base | Leave-one-out error of each form | Error of K244 (3) | Measured |",
           "|---|---|---|---|---|---|"]
    for column in COLUMNS:
        m = models[column]
        rule = ("%.3f" % fit.rule_error(points[column], lambda L, a=K244[column]: a[0] * L ** a[1])
                if column in K244 else "none")
        out.append("| %s | %d | %s %s | %s | %s | %s to %s |" % (
            NAME[column], m["points"], m["kind"], fit.describe_curve(m["kind"], m["coefficients"]),
            ", ".join("%s %.3f" % kv for kv in sorted(m["loo"].items())), rule, m["first"], m["day"]))
    out += ["", "Errors are mean absolute natural-log errors (0.405 = off by a factor 1.5).", ""]
    for column in COLUMNS:
        m = models[column]
        out += ["### %s: family and band factors" % NAME[column], "", "| Family or band | Factor | Points |", "|---|---|---|"]
        out += ["| %s | %.3f | %d |" % (family_label(f), v[0], v[1]) for f, v in sorted(m["families"].items())]
        out += ["| band %s | %.3f | %d |" % (fit.band_label(b), v[0], v[1]) for b, v in sorted(m["bands"].items())]
        out.append("")
    out += ["### Measured bosses against the standard formula (K245 (4))", "",
            "| Monster | Value | Level | Measured | K244 (3) | Fit's base | Measured / base |", "|---|---|---|---|---|---|---|"]
    out += boss_lines(points, models) or ["| none | | | | | | |"]
    out += ["", "### Outliers: measured more than twice or less than half the fit", "",
            "| Monster | Value | Level | Measured | Fit | Measured / fit | Confidence |", "|---|---|---|---|---|---|---|"]
    out += outlier_lines(points, models, inp) or ["| none | | | | | | |"]
    out += ["", "### Not in the fit", "", "| Monster | Value | Measured | Why |", "|---|---|---|---|"]
    out += ["| %d | %s | %s | %s |" % r for r in refused]
    by_column = collections.Counter(v["column_name"] for v in values)
    out += ["", "### Guessed values of the fit", "",
            "%d value(s) of %d monster(s): %s. Changed in the database by this run: %d." % (
                len(values), len({v["npc_id"] for v in values}),
                ", ".join("%s %d" % (NAME[c], by_column[c]) for c in COLUMNS), len(value_changes)),
            "Floors (`floors.csv`): %g of the fitted HP and attack of each of the %d monsters with a level." % (
                FLOOR_SHARE, sum(1 for f in floors if not f["exempt"])), ""]
    out += ["## Drop chances", "",
            "Evidence: %d measured or sourced slot(s) of %d target(s) (event lists left out: %s; lists with chances of "
            "their own left out: %s)." % (
                len(ev), len({e["target"] for e in ev}), ", ".join("%d %s" % kv for kv in sorted(EVENT_LISTS.items())),
                ", ".join("%d %s" % kv for kv in sorted(OWN_LISTS.items()))), "",
            "| Class | Targets | Median chance | Targets and chances |", "|---|---|---|---|"]
    for key, entries in sorted(chance_model["class"].items()):
        med = sorted(e[1] for e in entries)
        out.append("| %s | %d | %.4g %% | %s |" % (key, len(entries), fit.statistics.median(med) / 100, ", ".join(
            "%s %.4g %%" % (describe_target(e[0]), e[1] / 100) for e in entries)))
    rules = collections.Counter(f["rule"] for f in fitted)
    monsters = {f["drop_table_id"] for f in fitted}
    out += ["", "Fitted: %d slot(s) of %d monster(s), by level of the fit: %s. Changed in the database by this run: %d." % (
        len(fitted), len(monsters), ", ".join("%s %d" % kv for kv in sorted(rules.items())), len(chances_changed)), "",
        "Left without a fit: %s." % (", ".join("%s %d" % kv for kv in sorted(skipped.items())) or "none"), ""]
    without = sorted(npc for npc in inp.hand if npc not in inp.lists.entries and npc not in EXCLUDED)
    out += ["Monsters of ours without any list in the client (nothing can drop; no list is made up): %s." % (
        ", ".join(str(n) for n in without) or "none"), ""]
    return "\n".join(out).rstrip("\n") + "\n"


# ---------------------------------------------------------------- plan and run

def header_lines(models, values, fitted, chances_changed, value_changes):
    out = ["K400 monster calibration (2026-12-28, user): every monster value and drop chance nobody measured, from a fit",
           "over every measurement; all of them guessed. A measured, decided or sourced value is never touched."]
    for column in COLUMNS:
        m = models[column]
        out.append("%s: %s %s over %d measured (recorded %s to %s)." % (
            NAME[column], m["kind"], fit.describe_curve(m["kind"], m["coefficients"]), m["points"], m["first"], m["day"]))
    out.append("Monster values: %d of the fit, %d changed here; drop chances: %d slot(s) of the fit, %d changed here." % (
        len(values), len(value_changes), len(fitted), len(chances_changed)))
    out.append("The fit and its evidence: data/official-values/calibration/last-run.md.")
    return out


def plan(root):
    """{"files": {path: text}, "migration": text or None, ...}; the migration is None when nothing changes."""
    root = Path(root)
    inp = Inputs(root)
    points, refused = measured_points(inp)
    models = stat_models(points)
    values, floors = stat_rows(inp, models)
    calibrated = {(v["npc_id"], v["column_name"]): (v["value"], v["basis"], v["day"]) for v in values}
    work = generate.plan(root, calibrated=calibrated)
    if work and work["changes"]["chances"]:
        raise InputError("tools/capture-content/generate.py has drop chances to write first; run it, then this")
    value_changes = work["changes"]["values"] if work else []
    fitted, skipped, ev, chance_model, _ = chance_rows(inp)
    changed = chance_changes(inp, fitted)
    files = {
        root / FOLDER / "calibrated-values.csv": csv_text(VALUE_COLUMNS, values),
        root / CALIBRATION / "floors.csv": csv_text(FLOOR_COLUMNS, floors),
        root / FITTED_CHANCES: csv_text(CHANCE_COLUMNS, fitted),
        root / CHANCES: merged_chance_file(inp, fitted),
    }
    if work:
        files.update(work["files"])
    migration = None
    if value_changes or changed:
        out = []
        if value_changes:
            out.append(sql.migration([], value_changes, False, header_lines(models, values, fitted, changed, value_changes),
                                     marker=base.CALIBRATED))
        else:
            out.append(base.CALIBRATED + "; not edited by hand (data/official-values/README.md).\n--\n" + "".join(
                "-- %s\n" % line for line in header_lines(models, values, fitted, changed, value_changes)) + "\n")
        if changed:
            out.append("\n" + chance_sql(changed))
        migration = "".join(out).rstrip("\n") + "\n"
    return {"files": files, "migration": migration, "inputs": inp, "points": points, "refused": refused,
            "models": models, "values": values, "floors": floors, "fitted": fitted, "skipped": skipped, "evidence": ev,
            "chance_model": chance_model, "chances_changed": changed, "value_changes": value_changes, "work": work}


def run(root, number=None, check=False):
    """The written paths, in order; [] when nothing would change. `check`: writes nothing."""
    root = Path(root)
    p = plan(root)
    files = {path: text for path, text in p["files"].items()
             if not path.is_file() or path.read_text(encoding="utf8") != text}
    if not files and p["migration"] is None:
        return []
    if check:
        return ["(not written)"]
    name = None
    if p["migration"] is not None:
        number = number or generate.next_number(root)
        name = "%04d_monster_calibration.sql" % number
        if number not in generate.BLOCK or list((root / MIGRATIONS).glob("%04d_*.sql" % number)):
            raise InputError("migration number %d is taken or outside the block" % number)
        files[root / MIGRATIONS / name] = p["migration"]
        if p["work"]:
            files[root / FOLDER / "last-run.md"] = report.page(p["work"]["changes"], name)
    files[root / CALIBRATION / "last-run.md"] = report_page(
        p["inputs"], p["points"], p["refused"], p["models"], p["values"], p["floors"], p["fitted"], p["skipped"],
        p["evidence"], p["chance_model"], name, p["chances_changed"], p["value_changes"])
    for path, text in files.items():
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf8", newline="\n")
    return [str(path.relative_to(root)).replace("\\", "/") for path in files]


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=Path, default=ROOT)
    p.add_argument("--number", type=int)
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    try:
        written = run(a.root, a.number, a.check)
    except (InputError, fit.FitError, lists_mod.ListError) as e:
        sys.exit("refused: %s. Nothing was written." % e)
    print("\n".join(written) or "no difference, nothing written")
    if a.check and written:
        sys.exit(1)


if __name__ == "__main__":
    main()

"""The npc_stat rows of the dungeon monsters (P11, user report 2026-12-30): every monster a dungeon of the dungeon window
can spawn gets the row of npc_stat.md section 7, so the room spawns it and the K400 calibration can fit it.

    python tools/monster-calibration/dungeon_rows.py           # writes migrations/content/0927_dungeon_monster_rows.sql
    python tools/monster-calibration/dungeon_rows.py --check   # writes nothing; exit 1 when the file differs

Land of Despair (zone 15000, L_SoloDungeon) opened without a monster: no monster of a dungeon spawner had an npc_stat
row (content 0311 left them to "the difficulty rule of Phase 7 Task 11a", gap G-P5-20), and a room leaves out every
monster without combat values. The rows here are hand-written rows in the sense of tools/capture-content (base.py):
the generators then put the measured values over them (capture-content: the EASY run of 2026-12-26, K357) and the
calibration fits every value nobody measured (K400). Run this, then `tools/capture-content/generate.py`, then
`calibrate.py`. It never touches a database.

Inputs: the snapshot of the served build (looked for upwards): the dungeon spawners of the level export
(`dungeonSpawner_C` lists, the index is the difficulty; the wave lists of `EgyptionEventSpawner_C`), the dungeon table
`DT_DungeonInfoDB` (the entry levels of each difficulty) and MonsterInfoDb (title, family, rank); the levels the
official server sent for the EASY monsters of Land of Despair (docs/phase-9/k357-data, recorded 2026-12-26).

The level rule r1d (npc_stat.md section 11, every value guessed but the measured levels):
- the base level of a difficulty is the lowest entry level of its DT_DungeonInfoDB range; where anyone may enter
  (`1-85`) the top of the range; a `NOT ACTIVE` difficulty, or one past the table's list, spawns nothing and counts not;
- Land of Despair EASY: the level the official server sent (observed);
- Land of Despair's other difficulties: the EASY level of the same slot + the difference of the base levels;
- every other dungeon: the base level + the offset its rank has in Land of Despair EASY (the mean of level - base
  over the measured monsters of that rank, rounded: regular -3, boss (rank 255) +9);
- a monster that several difficulties or slots name takes the lowest level they give.
The other values follow section 7 with attack and defence by K244 (3) and both drop level limits 0 (K242 (5)), as the
Sevenfold rows of content 0304.

K414 (6) (user, 2026-12-30): a HARD, HELL or DEATH monster of Land of Despair takes the measured value of its EASY twin
(the EASY monster of the same slot; K357, recorded 2026-12-26) times the ratio of the K400 fit's curve between the two
levels, for HP, MP, attack and defence (TWIN_CURVES), and the twin's swing interval; so a harder difficulty is never
weaker than EASY. A twin value only seen (Ogre 91001's attack) is no input: that cell keeps the rule and the fit.
Every derived cell is `guessed`, carries "K414 (6)" in its basis and is kept out of the K400 fit (base.DERIVED).
"""

import argparse
import collections
import csv
import json
import math
import re
import shutil
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1] / "tools/capture-content"))

import base  # noqa: E402  (tools/capture-content)

BUILD = "2026-12-23"  # the served client build (config/production.toml)
LEVEL_EXPORT = "data/builds/%s/data/levels/level-actors.jsonl" % BUILD
MONSTER_INFO = "data/builds/%s/data/database/monster-info.jsonl" % BUILD
DATATABLES = "data/builds/%s/data/database/pak_mmo_datatables.jsonl" % BUILD
DUNGEON_TABLE = "DT_DungeonInfoDB.uasset"
K357_VALUES = "docs/phase-9/k357-data/k357-monster-values.csv"
MIGRATION = "migrations/content/0927_dungeon_monster_rows.sql"
MIGRATIONS = "migrations/content"

# The level each dungeon zone loads (content.zone_map: content 0000, 0311, K316 content 0550); the heavy test
# ro-content phase7_events_real::dungeon_monsters reads the same through the content.
DUNGEON_LEVELS = {
    2500: "/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5",
    8000: "/Game/Maps/ClanBoss/L_ClanBoss",
    8500: "/Game/Maps/Svaland/L_Svaland",
    9000: "/Game/Maps/KalebDungeon/L_KalebDungeon",
    15000: "/Game/Maps/L_SoloDungeon",
    15500: "/Game/Maps/ClanDungeon/L_ClanDungeon",
    16500: "/Game/Maps/LavaDungeon/L_LavaDungeon",
    17000: "/Game/Maps/SwampDungeon/L_SwampDungeon",
    17500: "/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon",
}
SOLO_ZONE = 15000
SOLO_LEVEL = DUNGEON_LEVELS[SOLO_ZONE]
NOT_ACTIVE = "NOT ACTIVE"
ANYONE = 1  # a range from level 1: anyone enters, the top of the range is the base
BOSS_RANK = 255  # EMonsterRankTypes::BossMonster
HELD_SLOTS = ("2ndBoss", "2ndBoss2")  # switched off, brought by the room (RE P9-015, ro-content HELD_BOSS_SLOTS)
WAVE_LISTS = ("SIDSlotAIList", "SIDSlotAIList_Hard", "SIDSlotAIList_Hell", "SIDSlotAIList_Death", "SIDSlotAIList_Hero")
DUNGEON_CLASS, WAVE_CLASS = "dungeonSpawner_C", "EgyptionEventSpawner_C"
MEASURED_DAY = "2026-12-26"
RULE_DAY = "2026-12-30"

# K414 (6): the curves of the K400 fit to 2026-12-26 (content 9010 to 9019, data/official-values/calibration/last-run.md)
# whose ratio between two levels scales an EASY twin's value; only the level terms count (the constant, the family and
# the band factors cancel). (form, coefficients): logquad exp(a + b ln L + c ln^2 L) -> (b, c); power k L^p -> (p,).
TWIN_CURVES = {
    "maximum_health": ("logquad", (-1.0407, 0.5996)),
    "maximum_mana": ("power", (1.265,)),
    "damage": ("logquad", (0.5662, 0.2745)),
    "defense": ("power", (1.150,)),
}
TWIN_SWING = "attack_delay"  # the twin's own interval: the same monster, the same animation
TWIN_CONFIDENCE = ("good", "rough")  # a K357 value only seen is no twin input (README of data/official-values)
TWIN_CURVE_TEXT = {
    "maximum_health": "HP curve exp(-1.0407 ln L + 0.5996 ln^2 L)",
    "maximum_mana": "MP curve L^1.265",
    "damage": "attack curve exp(0.5662 ln L + 0.2745 ln^2 L)",
    "defense": "defence curve L^1.150",
}

COLUMNS = ["level", "maximum_health", "maximum_mana", "damage", "defense", "hit_rate", "evade_rate",
           "fire_resistance", "cold_resistance", "lightning_resistance", "magic_resistance", "disease_resistance",
           "poison_resistance", "dagger_resistance", "sword_resistance", "axe_resistance", "mace_resistance",
           "spear_resistance", "bow_resistance", "jamadar_resistance", "mage_magic_resistance", "experience", "money",
           "item", "title", "family_type", "npc_rank", "maximum_gold_drop_level", "maximum_experience_drop_level",
           "box_drop_type", "attack_delay"]
ELEMENTAL = COLUMNS[7:13]
WEAPON = COLUMNS[13:21]
REALS = ("experience", "money", "attack_delay")

LEVEL_CODES = {
    "measured": ("d01", "observed", "K357 observed: the level the official zone 15000 server sent in the spawn entries "
                                    "of Land of Despair EASY (tools/monster-stats, docs/phase-9/k357-data), recorded "
                                    + MEASURED_DAY, MEASURED_DAY),
    "step": ("d02", "guessed", "rule r1d (npc_stat.md section 11): the EASY level of the same slot (observed "
                               + MEASURED_DAY + ") + the lowest entry level of the difficulty - that of EASY "
                               "(DT_DungeonInfoDB: 55, 60, 65, 70)", RULE_DAY),
    "regular": ("d03", "guessed", "rule r1d (npc_stat.md section 11): the lowest entry level of the difficulty "
                                  "(DT_DungeonInfoDB; the top where anyone enters) + %d, the mean offset of the "
                                  "measured regular monsters of Land of Despair EASY", RULE_DAY),
    "boss": ("d04", "guessed", "rule r1d (npc_stat.md section 11): the lowest entry level of the difficulty "
                               "(DT_DungeonInfoDB; the top where anyone enters) + %d, the offset of the measured "
                               "boss of Land of Despair EASY", RULE_DAY),
}
VALUE_CODES = [
    ("d05", "maximum_health", "K161 guessed, rule r2 (npc_stat.md section 7): trunc(exp(3.6048243724837485 + "
                              "0.09567952811008364 x level)) in f64"),
    ("d06", "maximum_mana", "K161 guessed, rule r3 (npc_stat.md section 7): trunc(exp(5.93664539759547 + "
                            "0.039707730391456114 x level)) in f64"),
    ("d07", "damage", "K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(0.227 x "
                      "level^2.10), never measured; K245 (4): a boss takes the standard rule"),
    ("d08", "defense", "K244 (3) guessed (npc_stat.md section 7, tools/capture-content/rules.py): trunc(7.99 x "
                       "level^0.98), never measured; K245 (4): a boss takes the standard rule"),
    ("d09", "hit_rate", "K161 guessed, rule r7 (npc_stat.md section 7): max(1, round(e^-2.842 x level^1.874)), "
                        "HDKO level pattern"),
    ("d10", "evade_rate", "K161 guessed, rule r8 (npc_stat.md section 7): max(1, round(e^-1.291 x level^1.652)), "
                          "HDKO level pattern"),
    ("d11", "elemental", "K161 guessed, rule r6 (npc_stat.md section 7): trunc(233 x level / 60)"),
    ("d12", "weapon", "K161 guessed, rule r6w (npc_stat.md section 7): 0, neutral"),
    ("d13", "experience", "K161 guessed, rule r9 (npc_stat.md section 7): trunc(maximum_health x 0.349)"),
    ("d14", "money", "K161 guessed, rule r10 (npc_stat.md section 7): trunc(27.55 x level)"),
    ("d15", "item", "K161 guessed, rule r11 (npc_stat.md section 7): 0: one roll shared by the loot owner"),
    ("d16", "template", "K161 guessed, rule r14 (npc_stat.md section 7): the client template's value "
                        "(content.npc_template, MonsterInfoDb of build " + BUILD + ")"),
    ("d17", "limit", "K242 (5) guessed (npc_stat.md section 7, content 0161): 0, no limit; the rules by level "
                     "difference are in code"),
    ("d18", "box_drop_type", "K161 guessed, rule r13 (npc_stat.md section 7): 0: the client derives it from title "
                             "only with a runtime switch that is off"),
    ("d19", "attack_delay", "K162 guessed, rule r15 (npc_stat.md section 7): 1240 ms, Mountain Harpie's observed "
                            "interval"),
]
CODE_OF = {"maximum_health": "d05", "maximum_mana": "d06", "damage": "d07", "defense": "d08", "hit_rate": "d09",
           "evade_rate": "d10", "experience": "d13", "money": "d14", "item": "d15", "title": "d16",
           "family_type": "d16", "npc_rank": "d16", "maximum_gold_drop_level": "d17",
           "maximum_experience_drop_level": "d17", "box_drop_type": "d18", "attack_delay": "d19",
           **{c: "d11" for c in ELEMENTAL}, **{c: "d12" for c in WEAPON}}


@dataclass(frozen=True)
class Entry:
    """One monster one dungeon slot (or wave list) spawns in one difficulty."""
    npc: int
    slot: str
    difficulty: int
    rank: int
    is_final_boss: bool


@dataclass
class Run:
    entries: dict = field(default_factory=dict)      # level path -> [Entry]
    selectable: dict = field(default_factory=dict)   # zone -> {difficulty: base level}
    rows: dict = field(default_factory=dict)         # npc -> {column: value}
    level_basis: dict = field(default_factory=dict)  # npc -> measured / step / regular / boss
    offsets: tuple = (0, 0)
    elsewhere: set = field(default_factory=set)      # monsters of the field and boss points of any level
    hand: dict = field(default_factory=dict)         # the hand-written monster rows of the other migrations
    twins: dict = field(default_factory=dict)        # harder Land of Despair monster -> its EASY twin (K414 (6))
    easy: dict = field(default_factory=dict)         # EASY monster -> {column: measured value}
    derived: dict = field(default_factory=dict)      # harder monster -> {column: (twin value, twin level, factor)}


# ---------------------------------------------------------------- the rule

def base_level(text):
    """The base level of one DT_DungeonInfoDB range, or None for a difficulty nobody can choose."""
    if text == NOT_ACTIVE:
        return None
    low, high = (int(part) for part in text.split("-"))
    return high if low == ANYONE else low


def selectable(ranges):
    """{difficulty: base level} of the difficulties the dungeon window offers."""
    return {index: base_level(text) for index, text in enumerate(ranges) if base_level(text) is not None}


def is_boss(e):
    return e.rank == BOSS_RANK


def offsets(entries, measured, easy_base):
    """(regular, boss): the rounded mean of level - base over the measured EASY monsters of each rank."""
    by = collections.defaultdict(list)
    for npc in sorted({e.npc for e in entries if e.difficulty == 0 and e.npc in measured}):
        boss = any(is_boss(e) for e in entries if e.npc == npc)
        by[boss].append(measured[npc] - easy_base)
    if not by[False] or not by[True]:
        raise base.InputError("the measured dungeon has no regular monster or no boss with a level")
    return tuple(math.floor(sum(by[b]) / len(by[b]) + 0.5) for b in (False, True))


def levels_of(entries, bases, measured, offset):
    """{npc: (level, basis)} of the monsters the selectable difficulties of one dungeon spawn."""
    easy_of_slot = {e.slot: measured[e.npc] for e in entries if e.difficulty == 0 and e.npc in measured}
    out = {}
    for e in entries:
        if e.difficulty not in bases:
            continue
        if e.npc in measured:
            level = (measured[e.npc], "measured")
        elif e.slot in easy_of_slot:
            level = (easy_of_slot[e.slot] + bases[e.difficulty] - bases[0], "step")
        else:
            boss = is_boss(e)
            level = (bases[e.difficulty] + offset[boss], "boss" if boss else "regular")
        if e.npc not in out or level[0] < out[e.npc][0]:
            out[e.npc] = level
    return out


def values(level, template):
    """The row of npc_stat.md section 7 at `level` (K244 (3) attack and defence, K242 (5) limits)."""
    health = math.trunc(math.exp(3.6048243724837485 + 0.09567952811008364 * level))
    row = {
        "level": level,
        "maximum_health": health,
        "maximum_mana": math.trunc(math.exp(5.93664539759547 + 0.039707730391456114 * level)),
        "damage": math.trunc(0.227 * level ** 2.10),
        "defense": math.trunc(7.99 * level ** 0.98),
        "hit_rate": max(1, math.floor(math.exp(-2.842) * level ** 1.874 + 0.5)),
        "evade_rate": max(1, math.floor(math.exp(-1.291) * level ** 1.652 + 0.5)),
        "experience": float(math.trunc(health * 0.349)),
        "money": float(math.trunc(27.55 * level)),
        "item": 0,
        "title": template["title"],
        "family_type": template["family"],
        "npc_rank": template["rank"],
        "maximum_gold_drop_level": 0,
        "maximum_experience_drop_level": 0,
        "box_drop_type": 0,
        "attack_delay": 1240.0,
    }
    row.update({c: 233 * level // 60 for c in ELEMENTAL})
    row.update({c: 0 for c in WEAPON})
    return row


def ratio(column, low, high):
    """The K400 curve of `column` at level `high` over its value at `low` (K414 (6))."""
    form, k = TWIN_CURVES[column]
    a, b = math.log(low), math.log(high)
    if form == "power":
        return (high / low) ** k[0]
    return math.exp(k[0] * (b - a) + k[1] * (b * b - a * a))


def derive(row, twin, easy, twin_level):
    """`row` (a harder twin's, at its own level) takes `easy` (the EASY twin's measured values) times the curve ratio,
    and the twin's swing interval; returns {column: (twin value, twin level, factor)} of the cells it changed."""
    out = {}
    for column in sorted(TWIN_CURVES):
        if column in easy:
            factor = ratio(column, twin_level, row["level"])
            row[column] = math.trunc(easy[column] * factor)
            out[column] = (easy[column], twin_level, factor)
    if TWIN_SWING in easy:
        row[TWIN_SWING] = float(easy[TWIN_SWING])
        out[TWIN_SWING] = (easy[TWIN_SWING], twin_level, 1.0)
    return out


# ---------------------------------------------------------------- the inputs

def member(key):
    """`SSid` of `SSid_2_380CE2B8…`: the name before the first `_<digits>_` (ro-import slots.rs)."""
    m = re.match(r"^(.*?)_\d+_", key)
    return m.group(1) if m else key


def level_path(package):
    """`/Game/Maps/L_SoloDungeon` of `RiseOnline/Content/Maps/L_SoloDungeon.umap`."""
    return "/Game/" + package.split("/Content/", 1)[1].rsplit(".", 1)[0]


def slot_ids(items):
    """The `SSid` of each SlotAIInfo struct of a list; anything else (an object reference) names no monster."""
    if not isinstance(items, list):
        return []
    found = ({member(k): v for k, v in item.items()}.get("SSid") for item in items if isinstance(item, dict))
    return [npc for npc in found if isinstance(npc, int)]


def point_ids(value):
    """The `SSid` of a field or boss point: a list of SlotAIInfo structs, or one struct (every bossSpawner_C,
    bossTimeSpawner_C, monomentSpawner_C and PortalTimeSpawner_C of the served export holds one, no list)."""
    return slot_ids([value] if isinstance(value, dict) else value)


def templates(root):
    out, plain = {}, set()
    for row in base.lines(base.find_up(root, MONSTER_INFO)):
        npc, is_plain = row["id"], row["rowKey"] == str(row["id"])
        if is_plain or (npc not in plain and npc not in out):
            out[npc] = {"title": int(row["npcTitle"]), "family": int(row["familyType"]), "rank": int(row["npcRank"])}
            if is_plain:
                plain.add(npc)
    return out


def dungeon_ranges(root):
    for row in base.lines(base.find_up(root, DATATABLES)):
        if row["path"].endswith(DUNGEON_TABLE):
            return {int(r["ZoneMainPort"]): r["LevelDungeon"] for r in row["exports"][0]["Rows"].values()}
    raise base.InputError("%s is not in the snapshot" % DUNGEON_TABLE)


def spawners(root, tmpl):
    """({level: [Entry]}, {npc of any other spawner})."""
    entries, elsewhere = collections.defaultdict(list), set()
    for row in base.lines(base.find_up(root, LEVEL_EXPORT)):
        if "exports" not in row:
            continue  # a Blueprint's class defaults (EnableSlot defaults to true), no level
        path = level_path(row["path"])
        for e in row["exports"]:
            klass, p = e.get("class", ""), e.get("properties", {})
            rank = lambda npc: tmpl.get(npc, {}).get("rank", 0)  # noqa: E731
            if klass == DUNGEON_CLASS:
                name = p.get("SlotObjeName", e["name"])
                if not p.get("EnableSlot", True) and name not in HELD_SLOTS and not p.get("IsFinalBoss"):
                    continue  # switched off and never brought: it loads not (ro-content event/dungeon.rs)
                # A switched-off final boss slot (Kaleb's 1Goblinler) loads (ro-content load/event.rs): the room
                # force-spawns it once the 2ndBoss2 stage is cleared (RE A1).
                for index, npc in enumerate(slot_ids(p.get("SIDSlotAIList"))):
                    entries[path].append(Entry(npc, name, index, rank(npc), bool(p.get("IsFinalBoss"))))
            elif klass == WAVE_CLASS:
                for index, key in enumerate(WAVE_LISTS):
                    for npc in slot_ids(p.get(key)):
                        entries[path].append(Entry(npc, "wave:" + e["name"], index, rank(npc), False))
            elif "spawner" in klass.lower() or klass.startswith("BP_SpawnerSlot"):
                for key in ("SIDSlotAIList", "SlotAIInfo"):
                    elsewhere.update(point_ids(p.get(key)))
                for key in ("SpawnSId", "SSid", "SpawnSSid"):
                    if isinstance(p.get(key), int):
                        elsewhere.add(p[key])
    return entries, elsewhere


def measured_levels(root):
    """{npc: level} the official server sent for the EASY monsters of Land of Despair (K357 (9))."""
    with open(root / K357_VALUES, encoding="utf-8-sig", newline="") as f:
        return {int(r["npc_id"]): int(r["value"]) for r in csv.DictReader(f)
                if r["column"] == "level" and r["difficulty"] == "easy" and r["confidence"] == "good"}


def measured_easy(root):
    """{npc: {column: value}} the EASY run measured well enough to be written (K357 (9)): the twins' inputs."""
    wanted = set(TWIN_CURVES) | {TWIN_SWING}
    out = collections.defaultdict(dict)
    with open(root / K357_VALUES, encoding="utf-8-sig", newline="") as f:
        for r in csv.DictReader(f):
            if r["difficulty"] == "easy" and r["column"] in wanted and r["confidence"] in TWIN_CONFIDENCE:
                out[int(r["npc_id"])][r["column"]] = int(float(r["value"]))
    return dict(out)


def hand_rows(root):
    """The hand-written monster rows of every migration but this tool's own."""
    with tempfile.TemporaryDirectory() as folder:
        for path in (root / MIGRATIONS).glob("*.sql"):
            if path.name != Path(MIGRATION).name:
                shutil.copy(path, folder)
        return base.monster_stats(Path(folder))


def owned(found, hand, elsewhere):
    """The [(npc, (level, basis))] of `found` this tool writes, by monster: not one with a row of its own (`hand`) and
    not one the boot also spawns from a field or boss point (`elsewhere`, the npcs of every other spawner)."""
    return [(npc, level) for npc, level in sorted(found.items()) if npc not in hand and npc not in elsewhere]


def compute(root):
    root = Path(root)
    tmpl = templates(root)
    ranges = dungeon_ranges(root)
    entries, elsewhere = spawners(root, tmpl)
    measured = measured_levels(root)
    run = Run(entries={DUNGEON_LEVELS[z]: entries.get(DUNGEON_LEVELS[z], []) for z in sorted(DUNGEON_LEVELS)},
              selectable={z: selectable(ranges[z]) for z in sorted(DUNGEON_LEVELS)}, elsewhere=elsewhere,
              hand=hand_rows(root))
    run.offsets = offsets(run.entries[SOLO_LEVEL], measured, run.selectable[SOLO_ZONE][0])
    for zone in sorted(DUNGEON_LEVELS):
        found = levels_of(run.entries[DUNGEON_LEVELS[zone]], run.selectable[zone],
                          measured if zone == SOLO_ZONE else {}, run.offsets)
        for npc, (level, basis) in owned(found, run.hand, elsewhere):
            if npc not in tmpl:
                raise base.InputError("monster %d of %s has no MonsterInfoDb row" % (npc, DUNGEON_LEVELS[zone]))
            if npc not in run.rows or level < run.rows[npc]["level"]:
                run.rows[npc] = values(level, tmpl[npc])
                run.level_basis[npc] = basis
    # K414 (6): the harder Land of Despair monsters derive from their EASY twins.
    run.easy = measured_easy(root)
    solo = run.entries[SOLO_LEVEL]
    easy_of_slot = {e.slot: e.npc for e in solo if e.difficulty == 0 and e.npc in measured}
    for e in solo:
        twin = easy_of_slot.get(e.slot)
        if e.difficulty == 0 or e.difficulty not in run.selectable[SOLO_ZONE] or twin is None or e.npc not in run.rows:
            continue
        if run.level_basis[e.npc] != "step" or run.twins.get(e.npc, twin) != twin:
            raise base.InputError("monster %d of %s has no single EASY twin" % (e.npc, SOLO_LEVEL))
        run.twins[e.npc] = twin
    for npc, twin in sorted(run.twins.items()):
        run.derived[npc] = derive(run.rows[npc], twin, run.easy.get(twin, {}), measured[twin])
    return run


# ---------------------------------------------------------------- the migration

def cell(column, value):
    return "%.1f" % value if column in REALS else str(value)


def quoted(text):
    return "'%s'" % text.replace("'", "''")


def twin_basis(npc, twin, column, value, twin_level, factor):
    level_of = "level %d" % twin_level
    if column == TWIN_SWING:
        return ("K414 (6) guessed: the swing interval %d ms of its EASY twin %d (%s), measured %s (K357); the same "
                "monster and animation; kept out of the K400 fit" % (value, twin, level_of, MEASURED_DAY))
    return ("K414 (6) guessed: the measured value %d of its EASY twin %d (%s, recorded %s, K357) x %.4f, the ratio of "
            "the K400 %s between the two levels; never under EASY; kept out of the K400 fit"
            % (value, twin, level_of, MEASURED_DAY, factor, TWIN_CURVE_TEXT[column]))


def migration(run):
    regular, boss = run.offsets
    level_codes = {k: (code, status, basis % (regular if k == "regular" else boss) if "%d" in basis else basis, day)
                   for k, (code, status, basis, day) in LEVEL_CODES.items()}
    counts = collections.Counter(run.level_basis.values())
    zones = ", ".join("%d %d" % (z, sum(1 for n in run.rows if any(e.npc == n for e in run.entries[DUNGEON_LEVELS[z]])))
                      for z in sorted(DUNGEON_LEVELS))
    head = [
        "-- Computed by tools/monster-calibration/dungeon_rows.py from the snapshot of build %s; never edited by hand." % BUILD,
        "--",
        "-- P11 (user report 2026-12-30): Land of Despair (zone 15000, L_SoloDungeon) opened without a monster: no monster",
        "-- of a dungeon spawner had an npc_stat row (content 0311 left them to Phase 7 Task 11a, gap G-P5-20) and a room",
        "-- leaves out every monster without combat values. Every monster a selectable difficulty of a dungeon of the",
        "-- dungeon window spawns (dungeon slots, the held 2ndBoss slots, the final bosses, Kaleb's waves) gets the row of",
        "-- npc_stat.md section 7 here: %d rows (monsters per zone: %s)." % (len(run.rows), zones),
        "-- Levels, rule r1d (npc_stat.md section 11): %d observed (Land of Despair EASY, recorded %s), %d by the EASY level"
        % (counts["measured"], MEASURED_DAY, counts["step"]),
        "-- of the same slot, %d regular monsters at the base level %+d, %d bosses at the base level %+d; every other"
        % (counts["regular"], regular, counts["boss"], boss),
        "-- value guessed by section 7 with K244 (3) attack and defence (K245 (4): bosses too) and no drop level limit.",
        "-- K414 (6): the %d HARD, HELL and DEATH monsters of Land of Despair take their EASY twin's measured HP, MP,"
        % len(run.twins),
        "-- attack and defence times the ratio of the K400 curve between the two levels, and its swing interval (%d"
        % sum(len(d) for d in run.derived.values()),
        "-- cells, guessed, kept out of the K400 fit); Ogre 91001's attack was only seen, so its twins keep the fit.",
        "-- Then tools/capture-content puts the measured EASY values over them (9NNN_official_values) and the K400",
        "-- calibration fits every value nobody measured (9NNN_monster_calibration).",
        "",
    ]
    columns = ", ".join(COLUMNS)
    body = ["INSERT INTO content.npc_stat (npc_id, %s) VALUES" % columns]
    body.append(",\n".join("    (%d, %s)" % (npc, ", ".join(cell(c, run.rows[npc][c]) for c in COLUMNS))
                           for npc in sorted(run.rows)) + ";")
    body += [
        "",
        "-- The status, basis and day of every value: the basis codes of each row in the column order above.",
        "INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)",
        "SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, b.recorded_at::timestamptz",
        "FROM (VALUES",
    ]
    lines, twin_meanings = [], []
    for npc in sorted(run.rows):
        codes = [level_codes[run.level_basis[npc]][0]]
        for column in COLUMNS[1:]:
            if column in run.derived.get(npc, {}):
                code = "t%03d" % (len(twin_meanings) + 1)
                twin_meanings.append((code, "guessed", twin_basis(npc, run.twins[npc], column,
                                                                  *run.derived[npc][column]), RULE_DAY))
                codes.append(code)
            else:
                codes.append(CODE_OF[column])
        lines.append("    (%d, ARRAY[%s])" % (npc, ", ".join(quoted(c) for c in codes)))
    body.append(",\n".join(lines))
    body += [
        ") AS r (npc_id, codes)",
        "CROSS JOIN LATERAL unnest(",
        "    ARRAY[%s]," % ", ".join(quoted(c) for c in COLUMNS),
        "    r.codes",
        ") AS c (column_name, code)",
        "JOIN (VALUES",
    ]
    meanings = [(code, status, basis, day) for code, status, basis, day in level_codes.values()]
    meanings += [(code, "guessed", basis, RULE_DAY) for code, _, basis in VALUE_CODES]
    meanings += twin_meanings
    body.append(",\n".join("    (%s, %s, %s, '%s 00:00:00+00')" % (quoted(c), quoted(s), quoted(b), d)
                           for c, s, b, d in meanings))
    body.append(") AS b (code, value_status, value_basis, recorded_at) ON b.code = c.code;")
    return "\n".join(head + body) + "\n"


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--root", type=Path, default=HERE.parents[1])
    p.add_argument("--check", action="store_true")
    a = p.parse_args()
    try:
        text = migration(compute(a.root))
    except base.InputError as e:
        sys.exit("refused: %s. Nothing was written." % e)
    path = a.root / MIGRATION
    same = path.is_file() and path.read_text(encoding="utf8") == text
    if a.check:
        print("no difference" if same else "%s differs from a run" % MIGRATION)
        sys.exit(0 if same else 1)
    if not same:
        path.write_text(text, encoding="utf8", newline="\n")
        print(MIGRATION)
    else:
        print("no difference, nothing written")


if __name__ == "__main__":
    main()

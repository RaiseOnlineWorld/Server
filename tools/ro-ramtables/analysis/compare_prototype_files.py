"""Compares the files a snapshot used to take from the old prototype with what our own tools make.

Reads only. Analysis aid for G-K36-04 and G-K36-05 (docs/data/live-ram-tables.md, "The prototype's files").

    python -I compare_prototype_files.py <old snapshot dir> <ro-ramtables extraction dir> [client_schema.sql]

The old snapshot is one with the prototype's files (live_ram_*.jsonl, data/character-*.json, ...).
Every difference is printed. Exit code 1 when a value differs.
"""

import collections
import json
import re
import struct
import sys

# Table: the columns that identify a row.
TABLES = {
    "LEVEL_UP": ["level"],
    "COEFFICIENT": ["sclassnum"],
    "DMCharacterData": ["eventid", "jobid", "level"],
    "PREMIUM_ITEM": ["type"],
    "PREMIUM_ITEM_EXP": ["nindex"],
    "QUEST_MANAGER": ["id"],
    "SELLINGITEM": ["sellinggroup", "itemnum"],
}
NATIONS = {"KARUS": 1, "ELMORAD": 2}
FAMILIES = {"Warrior": 0, "Rogue": 1, "Mage": 2, "Priest": 3}
START_ZONE = 7000
differences = 0


def report(same, text):
    global differences
    differences += not same
    print(("  same: " if same else "  DIFFERENT: ") + text)


def lines(path):
    with open(path, encoding="utf-8") as f:
        return [json.loads(line) for line in f]


def package(path, name):
    """The exports of one package of a {path, exports} file."""
    start = '{"path":"%s",' % name
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith(start):
                return json.loads(line)["exports"]
    sys.exit(f"{path} has no {name}")


def table(old_rows, new_rows, key):
    spelling = [(a, b) for a in old_rows[0] for b in new_rows[0] if a != b and a.lower() == b.lower()]
    for a, b in spelling:
        print(f"  other spelling of a column: {a} -> {b}")
    old = [{k.lower(): v for k, v in r.items()} for r in old_rows]
    new = [{k.lower(): v for k, v in r.items()} for r in new_rows]
    for names, which in ((old[0].keys() - new[0].keys(), "old"), (new[0].keys() - old[0].keys(), "new")):
        for name in sorted(names):
            print(f"  only in the {which} file: column {name}")
    of = lambda row: tuple(row[k] for k in key)
    report(collections.Counter(map(of, old)) == collections.Counter(map(of, new)), f"{len(old)} and {len(new)} rows, their keys")
    if [of(r) for r in old] != [of(r) for r in new]:
        print("  other order of the rows")
    waiting = collections.defaultdict(list)
    for row in new:
        waiting[of(row)].append(row)
    values = collections.Counter()
    for row in old:
        if not waiting[of(row)]:
            continue
        other = waiting[of(row)].pop(0)
        for name in row.keys() & other.keys():
            a, b = row[name], other[name]
            if a == b:
                values["equal"] += 1
            elif float in (type(a), type(b)) and struct.pack("<f", a) == struct.pack("<f", b):
                values["the same 32-bit float, written shorter"] += 1
            else:
                values["different"] += 1
                print(f"    {of(row)} {name}: {a!r} -> {b!r}")
    report(not values["different"], ", ".join(f"{n} values {what}" for what, n in values.items()))


def class_start(snapshot, ram):
    rules = json.load(open(f"{snapshot}/data/character-creation-rules.json", encoding="utf-8"))
    initial = json.load(open(f"{snapshot}/data/character-initial-values.json", encoding="utf-8"))
    last = lambda text: text.split("::")[-1]
    exports = package(
        f"{snapshot}/data/database/pak_mmo_datatables.jsonl",
        "RiseOnline/Content/MMO/DataTables/Character/DT_CharacterGenderDefineGroupDB.uasset",
    )
    new = set()
    for key, row in exports[0]["Rows"].items():
        nation, family = NATIONS[last(row["Nation"])], FAMILIES[last(row["Class"])]
        new.add((last(row["Race"]), nation, family, 100 * nation + 6 + 2 * family))
    old = {(c["raceName"], c["nation"], c["classid"], c["class"]) for c in rules["legalCombos"]}
    report(old == new, f"{len(old)} and {len(new)} races with nation, class family and stored class")

    exports = package(f"{snapshot}/data/levels/level-actors.jsonl", "RiseOnline/Content/Maps/Dorion/L_Dorion.umap")
    by_index = {e["index"]: e for e in exports}
    new = {}
    for e in exports:
        p = e["properties"]
        if e["class"] != "PlayerTown_C" or p["LevelNumber"] != START_ZONE:
            continue
        root = by_index[int(p["RootComponent"]["ObjectPath"].rsplit(".", 1)[1])]["properties"]
        at = root["RelativeLocation"]
        new[NATIONS[last(p["TownNation"])]] = (
            p["LevelNumber"], at["X"], at["Y"], at["Z"], root["RelativeRotation"]["Yaw"], p["RandomRadius"],
        )
    old = {s["nation"]: tuple(s[k] for k in ("zone", "x", "y", "z", "yaw", "randomRadius")) for s in rules["startLocation"]}
    report(old == new, f"start points of the nations {sorted(new)}")

    report(initial["levelTable"]["1"]["statTotal"] == 300, "stat total of level 1 (parameter stat_total)")
    captured = [
        (c, name, value)
        for c, v in initial["perClass"].items()
        for name, value in [
            *((k, v["baseStats"][k]) for k in ("str", "sta", "dex", "int", "cha")),
            ("statPoints", v["statPoints"]), ("maxHp", v["maxHp"]["value"]), ("maxMp", v["maxMp"]["value"]),
        ]
        if value is not None
    ]
    print(f"  {len(captured)} captured level-1 values, now in tools/ro-import/tests/group_14a/extractor.rs:")
    for c in sorted({c for c, _, _ in captured}):
        print(f"    class {c}: " + ", ".join(f"{n} {v}" for k, n, v in captured if k == c))


def joined_quests(snapshot, ram):
    joined = lines(f"{snapshot}/data/quests/quests_joined.jsonl")
    manager = lines(f"{ram}/QUEST_MANAGER.jsonl")
    old = {r["qm_ID"]: {k[3:]: v for k, v in r.items() if k.startswith("qm_") and k != "qm__containers"} for r in joined}
    report(old == {r["ID"]: r for r in manager}, f"{len(old)} registrations of the joined list and QUEST_MANAGER")


def schema(old_file, new_file):
    def read(path):
        text = open(path, encoding="utf-8", newline="").read()
        if re.search(r"(?m)^-- table \S+ rootpage=\d+\r\n", text):
            # Written on Windows in text mode: a carriage return more before every line feed.
            text = text.replace("\r\n", "\n")
        found = {}
        for block in re.split(r"(?m)^-- (?=(?:table|index) \S+ rootpage=)", text)[1:]:
            head, sql = block.split("\n", 1)
            found[head.strip()] = sql.strip().removesuffix(";")
        return found

    old, new = read(old_file), read(new_file)
    report(old.keys() == new.keys(), f"{len(old)} and {len(new)} tables and indexes with their root pages")
    for head in old.keys() & new.keys():
        if old[head] == new[head]:
            continue
        only_space = old[head].split() == new[head].split()
        report(only_space, f"{head}: only the white space differs" if only_space else head)


def main():
    if len(sys.argv) not in (3, 4):
        sys.exit(__doc__)
    snapshot, ram = sys.argv[1:3]
    for name, key in TABLES.items():
        print(name)
        table(lines(f"{snapshot}/live_ram_{name}.jsonl"), lines(f"{ram}/{name}.jsonl"), key)
    print("character-creation-rules.json, character-initial-values.json")
    class_start(snapshot, ram)
    print("quests_joined.jsonl")
    joined_quests(snapshot, ram)
    if len(sys.argv) == 4:
        print("sqlite_master_game_db.sql")
        schema(f"{snapshot}/signature_scan/sqlite_master_game_db.sql", sys.argv[3])
    print(f"{differences} difference(s)")
    return 1 if differences else 0


if __name__ == "__main__":
    sys.exit(main())

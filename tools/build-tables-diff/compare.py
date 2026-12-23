"""Compares the content tables of two client builds and writes CSV files (docs/data/build-17-tables-diff.md).

Reads the files of `ro-uexport` (or of the prototype's exporter, which has the same JSON form): one line per
package, `{path, exports}`. It opens no client and no database.

    python tools/build-tables-diff/compare.py --old <dir with data/> --old-monsters <pak_mmo_database.jsonl>
        --new <dir with dt.jsonl, db.jsonl, as.jsonl> --items <dir with dump_ram_ITEMEXT_*.jsonl>
        --levels <extra level files>... --out docs/data/build-17-tables-diff
"""
import argparse
import collections
import csv
import glob
import json
import os
import re
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
GUID = re.compile(r"_\d+_[0-9A-F]{32}$")
# Keys that differ between two exports of the same content: object flags and positions in the package.
VOLATILE = {"index", "outerIndex", "origins", "Flags"}
# The prototype's exporter writes one name for every numbered member of an enum; `ro-uexport` tells them apart.
NUMBERED_ENUM = re.compile(r"^(PlayerResHpType::Player_USER_IS_FARM)(_\d+)?$")
FIVE_MAPS = re.compile(r"Dorion|Hagard|Haddar|Protean|Lunaskar", re.I)
ITEM_KEYS = {"ItemNum", "ItemId", "DropItem", "NeedMainItemNum", "RecoveredItemID", "MainItemID", "BoosterItemNum", "ScrollItemNum"}


def lines(path):
    with open(path, encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)


def packages(path):
    """The last record of a path is the valid one (the prototype wrote the base before the patch)."""
    return {o["path"]: o["exports"] for o in lines(path)}


def clean(v):
    if isinstance(v, dict):
        return {GUID.sub("", k): clean(x) for k, x in v.items() if k not in VOLATILE}
    if isinstance(v, list):
        return [clean(x) for x in v]
    if isinstance(v, float):
        return float("%.6g" % v)
    if isinstance(v, str) and v.startswith("/"):
        return re.sub(r"\.\d+$", "", v)
    return v


def rows(exports):
    """Row name -> value; the exports themselves are rows too, named by class and name."""
    out = {}
    for e in exports:
        for k, v in (e.get("Rows") or {}).items():
            out[k] = clean(v)
        rest = {k: v for k, v in e.items() if k != "Rows"}
        outer = e.get("Outer")
        owner = outer.get("ObjectName", "") if isinstance(outer, dict) else ""
        out["%s:%s%s" % (e["Type"], owner + "/" if owner else "", e["Name"])] = clean(rest)
    return out


def differences(old, new, at=""):
    if isinstance(old, dict) and isinstance(new, dict):
        for k in list(old) + [k for k in new if k not in old]:
            yield from differences(old.get(k), new.get(k), at + "." + k if at else k)
    elif isinstance(old, list) and isinstance(new, list) and len(old) == len(new):
        for i, (a, b) in enumerate(zip(old, new)):
            yield from differences(a, b, "%s[%d]" % (at, i))
    elif old != new:
        yield at, old, new


def short(v):
    if v is None:
        return "(not stored)"
    text = v if isinstance(v, str) else json.dumps(v, ensure_ascii=False)
    return text if len(text) <= 160 else text[:157] + "..."


def comparable(a, b):
    m, n = (NUMBERED_ENUM.match(x) if isinstance(x, str) else None for x in (a, b))
    return not (m and n and m[1] == n[1])


def text(v):
    return v if isinstance(v, str) else next((x for x in (v or {}).values() if x), "")


def mappings():
    """Source file, or DataTable path, or data asset class -> our imported tables."""
    used = collections.defaultdict(set)
    tables = []
    for path in sorted(glob.glob(os.path.join(ROOT, "docs/data/mapping/*.toml"))):
        with open(path, "rb") as f:
            m = tomllib.load(f)
        if m.get("kind") != "imported":
            continue
        for s in m["source"]:
            files = s["file"] if isinstance(s["file"], list) else [s["file"]]
            tables.append((m["target"], files, s))
            p = s.get("params") or {}
            for q in re.split(r"\|", p.get("path", "")) + re.split(r"\|", p.get("identical", "")):
                if q:
                    used[q].add(m["target"])
            if p.get("class"):
                used[p["class"]].add(m["target"])
            if p.get("listed_active"):
                used[p["listed_active"]].add(m["target"])
    return used, tables


class Out:
    def __init__(self, directory):
        self.directory = directory
        os.makedirs(directory, exist_ok=True)

    def write(self, name, head, body):
        with open(os.path.join(self.directory, name), "w", encoding="utf-8", newline="") as f:
            w = csv.writer(f, lineterminator="\n")
            w.writerow(head)
            w.writerows(body)
        print("%-28s %5d rows" % (name, len(body)))


def compare_packages(old, new, used):
    body, counts = [], collections.Counter()
    game = lambda p: "/Game/" + p.split("Content/", 1)[1].removesuffix(".uasset")
    for p in sorted(set(old) | set(new)):
        classes = {e["Type"] for e in (new.get(p) or old.get(p))}
        ours = " ".join(sorted(used.get(game(p), set()).union(*(used.get(c, set()) for c in classes))))
        if p not in new or p not in old:
            body.append((game(p), "package", "removed" if p not in new else "new", "", "", "", ours))
            counts["package " + body[-1][2]] += 1
            if p not in new:
                continue
        a, b = rows(old.get(p, [])), rows(new[p])
        for r in sorted(set(a) | set(b)):
            if r not in b:
                body.append((game(p), r, "removed", "", "", "", ours))
            elif r not in a:
                if p in old or ours:
                    body.append((game(p), r, "new", "", "", short(b[r].get("Properties", b[r])), ours))
            else:
                for column, x, y in differences(a[r], b[r]):
                    kind = "changed" if comparable(x, y) else "spelling of the exporter"
                    body.append((game(p), r, kind, column, short(x), short(y), ours))
            counts["values compared"] += 1
    return body, counts


def placements(files):
    where = collections.defaultdict(set)
    for f in files:
        base = os.path.basename(f)
        fixed = re.match(r"(?:act|old)-(.*)\.jsonl", base)
        with open(f, encoding="utf-8") as h:
            for line in h:
                level = fixed[1] if fixed else json.loads(line[: line.index(",")] + "}")["path"].split("/")[-1].removesuffix(".umap")
                for i in re.findall(r'"SSid[^"]*":\s*(\d+)', line):
                    where[i].add(level)
    return where


def monsters(old_file, new_file, old_levels, new_levels, out):
    load = lambda f: {k: clean(v) for k, v in rows_of_table(f).items()}
    a, b = load(old_file), load(new_file)
    before, after = placements(old_levels), placements(new_levels)
    idle = lambda r: r["AISetting"]["IdleSetting"]["IdleBehaviorConfig"]["WithinDistanceTriggers"]
    say = lambda r: "; ".join("%s %s %g cm" % (t["ActorTag"], t["ScanType"].split("::")[1], t["Distance"]) for t in idle(r))
    body, aggression, speed = [], [], []
    for k in sorted(set(a) | set(b), key=lambda k: [int(x) for x in re.findall(r"\d+", k)]):
        r = b.get(k)
        name = text((r or a[k])["Name"])
        if k not in a or r is None:
            body.append((k, name, "(whole row)", "" if k not in a else "row", "" if r is None else "row"))
        else:
            for column, x, y in differences(a[k], r):
                if not (x is None and y == 0):  # a new column holding its zero value
                    body.append((k, name, column, short(x), short(y)))
        value = r and r["AISetting"]["AttackSetting"]["Melee"].get("MeleAtackSpeed")
        if value:
            speed.append((k, name, value))
        was, now = (say(a[k]) if k in a else ""), (say(r) if r else "")
        levels = sorted(before[k]), sorted(after[k])
        in_five = any(FIVE_MAPS.search(m) for m in levels[0] + levels[1])
        if was != now or (now and in_five):
            aggression.append((k, name, "switched off" if was and not now else "still set", was, now, " ".join(levels[0]), " ".join(levels[1])))
    out.write("monsters.csv", ("npc_id", "name", "column", "old", "new"), body)
    out.write("monster-aggression.csv", ("npc_id", "name", "result", "old_trigger", "new_trigger", "levels_2026_12_04", "levels_17_read_so_far"), aggression)
    out.write("monster-attack-speed.csv", ("npc_id", "name", "melee_attack_speed"), speed)
    same = sum(1 for k in a if k in b and not [1 for c, x, y in differences(a[k], b[k]) if not c.endswith(("MeleAtackSpeed", "WithinDistanceTriggers")) and "AnimInstance" not in c])
    print("monster rows %d -> %d; equal except the listed columns: %d" % (len(a), len(b), same))
    print("idle triggers %d -> %d" % (sum(bool(idle(r)) for r in a.values()), sum(bool(idle(r)) for r in b.values())))


def rows_of_table(path):
    return list(lines(path))[-1]["exports"][0]["Rows"]


def item_references(v, found, place):
    if isinstance(v, dict):
        for k, x in v.items():
            if k in ITEM_KEYS and isinstance(x, int) and x > 0:
                found.setdefault(x, place)
            else:
                item_references(x, found, place)
    elif isinstance(v, list):
        for x in v:
            item_references(x, found, place)


def new_items(files, items, icons, out):
    known = {}
    for f in glob.glob(os.path.join(items, "dump_ram_ITEMEXT_*.jsonl")):
        for r in lines(f):
            known[int(r["Num"])] = r["strName"]
    if len(known) < 20000:
        sys.exit("only %d items read from %s" % (len(known), items))
    found = {}
    for f in files:
        for p, exports in packages(f).items():
            item_references(clean(exports), found, p.split("Content/")[1])
    body = [("item", i, p) for i, p in sorted(found.items()) if i not in known]
    body += [("icon", i, "DT_CookAssetReferentialDB, ItemIcons") for i in icons]
    out.write("unknown-items.csv", ("kind", "id", "first_place"), body)
    print("item references checked: %d" % len(found))


def profession_levels(assets, dump):
    """The career levels are in the packages too: the old dump against the new assets."""
    levels = {}
    for exports in assets.values():
        for e in exports:
            if e["Type"] == "MMOCraftInfoLevel":
                for i, v in enumerate(e["Properties"].get("ExpLevel") or []):
                    levels["%s.%s" % (e["Package"], e["Name"]), i] = v
    old = list(lines(dump))
    same = sum(levels.get((r["_object"], r["_index"])) == {k: v for k, v in r.items() if k[0] != "_"} for r in old)
    return "%d of %d dumped rows equal" % (same, len(old))


def main():
    ap = argparse.ArgumentParser()
    for name in ("old", "old-monsters", "new", "items", "out"):
        ap.add_argument("--" + name, required=True)
    ap.add_argument("--levels", nargs="*", default=[])
    a = ap.parse_args()
    out = Out(a.out)
    used, tables = mappings()
    if len(tables) < 100:
        sys.exit("only %d imported mappings read" % len(tables))
    old_dt, new_dt = packages(a.old + "/data/database/pak_mmo_datatables.jsonl"), packages(a.new + "/dt.jsonl")
    old_as, new_as = packages(a.old + "/data/assets/pak_data_assets.jsonl"), packages(a.new + "/as.jsonl")
    if min(map(len, (old_dt, new_dt, old_as, new_as))) < 100:
        sys.exit("an input is nearly empty")
    head = ("package", "row", "result", "column", "old", "new", "our_tables")
    arrays = {t: set(filter(None, (s.get("params") or {}).get("array", "").split("|"))) for t, _, s in tables}
    every_array = set().union(*arrays.values())
    changed = collections.Counter()
    for name, x, y in (("datatables.csv", old_dt, new_dt), ("assets.csv", old_as, new_as)):
        body, counts = compare_packages(x, y, used)
        out.write(name, head, body)
        print("   ", dict(counts))
        # A child table (`array`) is touched only by a change inside its lists, a parent only by one outside.
        def touches(r, table):
            member = set(re.split(r"[.\[]", r[3]))
            return r[1] != "package" and (r[2] != "changed" or bool(member & (arrays[table] or every_array)) == bool(arrays[table]))
        for t in {(r[0], r[1], r[2], u) for r in body for u in r[6].split() if touches(r, u) or (r[1], r[2]) == ("package", "removed")}:
            changed[t[3], t[2]] += 1
    monsters(a.old_monsters, a.new + "/db.jsonl", [a.old + "/data/levels/level-actors.jsonl"], a.levels, out)
    names = lambda d: {e["AssetPathName"].split(".")[-1] for e in next(v for k, v in d.items() if k.endswith("DT_CookAssetReferentialDB.uasset"))[0]["Rows"]["ItemIcons"]["AssetReference"]}
    new_items([a.new + "/dt.jsonl", a.new + "/as.jsonl"], a.items, sorted(names(new_dt) - names(old_dt)), out)
    sources = []
    for t, files, _ in tables:
        for f in files:
            kind = "memory dump" if re.search(r"(dump|live)_ram", f) else "level packages" if "levels/" in f or "worldmap" in f else "quest packages" if "quests" in f else "derived (packages + dump)" if "character-" in f else "packages"
            state = {"memory dump": "no", "level packages": "yes, task snapshot-17", "quest packages": "yes, task quests-17", "derived (packages + dump)": "partly"}.get(kind, "yes")
            diff = "; ".join("%d %s" % (n, k[1]) for k, n in sorted(changed.items()) if k[0] == t)
            if "monster-info" in f:
                diff = "see monsters.csv"
            if t == "content.profession_level":
                state, diff = "yes, from the packages", profession_levels(new_as, os.path.join(a.items, f))
            sources.append((t, f, kind, state, diff or ("equal" if state == "yes" else "")))
    out.write("sources.csv", ("our_table", "snapshot_file", "source", "readable_now", "result"), sorted(set(sources)))
    print(collections.Counter((s[2], s[3]) for s in set(sources)), "tables", len({s[0] for s in sources}))


if __name__ == "__main__":
    main()

"""Prints every drop table the official server sent (Client_GetItemDropInfoOnServer) and every request.

    python drop_info.py <capture> [...] [--monsters monster-info.jsonl] [--snapshot <build directory>]

The table is the server's own row of one monster: 12 slots with an item or a group and a chance of
10,000. A request names a monster, the answer a table; both numbers are printed, they can differ.
Only an answer that is read to the last bit is printed. The two calls had the same indexes (27 and
97) in the builds 2026-12-04 and 2026-12-17 as far as the recordings show: the neighbours 23, 24, 59
and 93, 94, 182 did not move. No player name, id or address is printed.
"""

import argparse
import collections
import json
from pathlib import Path

from layouts import Layouts, read_fields
from zone_udp import Short, walk

COMPONENT = "SocialSystemComponent"
CLASS = "SocialSystemComponent_C"
NET_FIELD_COUNT = 210
ANSWER, REQUEST = 27, 97


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("captures", nargs="+")
    p.add_argument("--monsters")
    p.add_argument("--snapshot")
    a = p.parse_args()
    monsters, items, pools = collections.defaultdict(set), {}, collections.defaultdict(list)
    if a.monsters:
        with open(a.monsters, encoding="utf8") as f:
            for line in f:
                r = json.loads(line)
                monsters[r["id"]].add(r["name"])
    if a.snapshot:
        root = Path(a.snapshot)
        for line in open(root / "dump_ram_ITEMBASE.jsonl", encoding="utf8"):
            r = json.loads(line)
            items[r["Num"]] = r["strName"]
        for line in open(root / "dump_ram_RATE_INFO_MONSTER_POOL.jsonl", encoding="utf8"):
            r = json.loads(line)
            pools[r["PoolID"]].append(r["ItemID"])

    def monster(n):
        return "%d %s" % (n, "/".join(sorted(monsters.get(n, {"?"}))))

    layouts = Layouts()
    for path in a.captures:
        print("# %s" % Path(path).name)
        found, start = 0, {}
        for number, _, e in walk(path):
            start.setdefault(number, e["t"])
            if e["kind"] != "fields" or e["cls"] != COMPONENT:
                continue
            for index, payload in read_fields(e["bits"], NET_FIELD_COUNT):
                where = "session %d, %.1f s, frame %d" % (number, e["t"] - start[number], e["frame"])
                try:
                    if index == REQUEST and not e["s2c"]:
                        v = layouts.params(CLASS, "Server_GetItemDropInfoOnServer", payload)
                        print("request  %s: monster %s" % (where, monster(v["sIndex"] or 0)))
                    elif index == ANSWER and e["s2c"]:
                        v = layouts.params(CLASS, "Client_GetItemDropInfoOnServer", payload)
                        t = v["MonsterItemTable"] or {"sIndex": 0, "iItem": [], "sPercent": [], "RuinType": []}
                        found += 1
                        print("ANSWER   %s: found %s, table %s" % (where, v["IsFounded"], monster(t["sIndex"])))
                        if not len(t["iItem"]) == len(t["sPercent"]) == len(t["RuinType"]):
                            print("  lists of different lengths: not printed")
                            continue
                        for slot, (item, chance, rune) in enumerate(zip(t["iItem"], t["sPercent"], t["RuinType"]), 1):
                            if item or chance:
                                what = "group %d (%d items)" % (item, len(pools.get(item, []))) if item <= 1_000_000 else (
                                    "item %d %s" % (item, items.get(item // 1000 * 1000, "?")))
                                print("  slot %2d: %-48s %5d of 10,000 = %.2f %%  rune layout %d" % (slot, what, chance, chance / 100, rune))
                except Short as error:
                    print("NOT READ %s, %s, %d bits: %s" % (where, "answer" if e["s2c"] else "request", payload.n, error))
        print("  answers: %d\n" % found)


if __name__ == "__main__":
    main()

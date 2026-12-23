"""Reference checks over one ro-ramtables extraction directory (analysis aid, not part of the import).

Usage: python -I check_references.py <extraction dir>

Checks that item references resolve to ITEMBASE/ITEMEXT_n Num values (or to rate pool ids where the
client uses them that way) and prints one line per check. Reads only the extracted JSONL files.
"""

import glob
import json
import os
import sys


def rows(d, table):
    with open(os.path.join(d, table + ".jsonl"), encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def main(d):
    base = {r["Num"] for r in rows(d, "ITEMBASE")}
    ext = set()
    for path in glob.glob(os.path.join(d, "ITEMEXT_*.jsonl")):
        ext |= {r["Num"] for r in rows(d, os.path.basename(path)[:-6])}
    items = base | ext
    monster_pools = {r["PoolID"] for r in rows(d, "RATE_INFO_MONSTER_POOL")}
    exchange_pools = {r["PoolID"] for r in rows(d, "RATE_INFO_EXCHANGE_POOL")}
    checks = [
        ("SELLINGITEM", ["ItemNum"], set()),
        ("RATE_INFO_MONSTER", ["ItemID"], monster_pools),
        ("RATE_INFO_MONSTER_POOL", ["ItemID"], set()),
        ("RATE_INFO_EXCHANGE", ["ItemID"], exchange_pools),
        ("RATE_INFO_EXCHANGE_POOL", ["ItemID"], set()),
        ("CHANGE_ITEM", ["RequiredID%d" % i for i in range(1, 11)], set()),
        ("CHANGE_ITEM", ["GiveItem%d" % i for i in range(1, 11)], set()),
        ("RANK_REWARDS", ["ItemID"], set()),
        ("GATHERING_TOOLS", ["Id"], set()),
    ]
    for table, cols, pools in checks:
        vals = [r[c] for r in rows(d, table) for c in cols if c in r and r[c] != 0]
        in_items = sum(v in items for v in vals)
        in_pools = sum(v not in items and v in pools for v in vals)
        neither = [v for v in vals if v not in items and v not in pools]
        print(f"{table}.{cols[0]}{'..' if len(cols) > 1 else ''}: {len(vals)} non-zero references, "
              f"{in_items} item Num, {in_pools} pool id, {len(neither)} neither {neither[:5]}")
    bad_ext = [r["Num"] for r in rows(d, "ITEMBASE") if not 0 <= r["Ext"] <= 44]
    print(f"ITEMBASE.Ext outside 0..44: {len(bad_ext)}")


if __name__ == "__main__":
    main(sys.argv[1])

#!/usr/bin/env python3
"""Extract the client-side monster template catalog (SSID -> name, family, rank, title)
from MonsterInfoDb (dt-runtime RAM export, 1104 rows). K355 template side.

Client data has NO level/HP (server-side NpcTable); those come from the pcap (MaxHp) or
the server. Output: a sanitized CSV (monster/NPC names are game data, OK to commit).

Usage: python scripts/extract_monster_family_catalog.py <MonsterInfoDb.json> <out.csv>
"""
import json, sys, csv, collections

def field(row, prefix):
    # fields have mangled names like "FamilyType_110_ED6E..."; match by the leading token
    for f in row.get("fields", []):
        n = f.get("name", "")
        base = n.split("_")[0] if "_" in n else n
        if base == prefix:
            return f
    return None

def val(row, prefix):
    f = field(row, prefix)
    if not f:
        return None
    return f.get("str_value", f.get("value"))

def main():
    src, out = sys.argv[1], sys.argv[2]
    d = json.load(open(src, encoding="utf-8"))
    rows = d["rows"]
    items = rows.values() if isinstance(rows, dict) else rows
    recs = []
    fam = collections.Counter(); rank = collections.Counter()
    for r in items:
        # The npc id = the DataTable ROW KEY (= the wire SpawnSSid), NOT the SSID field:
        # the SSID field holds copied defaults in ~909/1104 rows (peer K355 estimator, 2026-12-26).
        ssid = r.get("row_name")
        ssid_field = val(r, "SSID")  # kept for cross-check only
        name = val(r, "Name")
        family = val(r, "FamilyType")
        nrank = val(r, "NpcRank")
        title = val(r, "NpcTitle")
        recs.append((ssid, name, family, nrank, title, ssid_field))
        fam[str(family)] += 1; rank[str(nrank)] += 1
    recs.sort(key=lambda x: int(x[0]) if x[0] and str(x[0]).lstrip("-").isdigit() else 0)
    keys = {x[0] for x in recs}
    with open(out, "w", newline="", encoding="utf-8") as fh:
        w = csv.writer(fh)
        w.writerow(["npc_id", "name", "family_type", "npc_rank", "npc_title", "ssid_field_defaulted"])
        w.writerows(recs)
    print(f"wrote {len(recs)} rows ({len(keys)} distinct npc_id row-keys) -> {out}")
    print("family_type distribution:", dict(fam.most_common(12)))
    print("npc_rank distribution:", dict(rank.most_common(12)))

if __name__ == "__main__":
    main()

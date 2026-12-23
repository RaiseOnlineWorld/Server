"""Cuts the window paths and description texts of the town NPCs from a recording of client build 2026-12-17.

    python tools/build-layer/cut_npc_opens.py --readers <tools/drop-tables> <capture>

Run it through the capture lock. Writes tests/golden/2026-12-17/npc-values.jsonl: the bits of each
NpcWidget and NpcDescriptionMsg value, LSB first, and what the value is. Only an open that reads to its
last bit is used. The values are the game's own assets and texts; no player's name or id is in them, and
nothing else of the open is written (its actor id and NetGUIDs are left out).
"""

import argparse
import collections
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WIDGET, NATION, DESCRIPTION, TUTORIAL = 73, 74, 75, 77


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--readers", required=True)
    p.add_argument("capture")
    a = p.parse_args()
    sys.dont_write_bytecode = True
    sys.path.insert(0, a.readers)
    import drop_tables
    from layouts import Layouts
    from zone_udp import Bits, walk

    def path(r):
        if not r.u(1):
            sys.exit("a soft pointer sent as a NetGUID")
        return r.fstring()

    def text(r):
        flags, history = r.u(32), r.u(8)
        if history:
            sys.exit("a text of history type %d" % history)
        return {"flags": flags, "namespace": r.fstring(), "key": r.fstring(), "source": r.fstring()}

    layouts, table = Layouts(), drop_tables.handles("NPC_C")
    out, opens = [], 0
    for _, _, e in walk(a.capture):
        if e["kind"] != "props" or e["cls"] != "NPC_C" or not (e["own"] and e["open"]):
            continue
        r, npc, found = Bits(e["bits"].v, e["bits"].n), None, []
        r.u(1)
        while handle := r.packed():
            begin = r.p
            if handle in (WIDGET, DESCRIPTION):
                value = path(r) if handle == WIDGET else text(r)
                n = r.p - begin
                raw = (r.v >> begin) & ((1 << n) - 1)
                found.append((handle, n, raw, value))
            elif handle == NATION:
                r.u(3)
            elif handle == TUTORIAL:
                r.u(1)
            elif handle in table:
                name, kind, width = table[handle]
                value = layouts.value(r, kind, width, name)
                npc = value if name == "SpawnSSid" else npc
            else:
                sys.exit("handle %d" % handle)
        if r.left():
            sys.exit("bits left over in an open")
        opens += 1
        for handle, n, raw, value in found:
            field = "NpcWidget" if handle == WIDGET else "NpcDescriptionMsg"
            shown = value if handle == WIDGET else value["source"]
            if handle == WIDGET and not shown.startswith("/Game/"):
                sys.exit("a window that is no asset of the game")
            out.append({"field": field, "npc_id": npc, "value_bits": n,
                        "value_hex": raw.to_bytes((n + 7) // 8, "little").hex(), "value": value,
                        "source_ref": "official recording of 2026-12-22, evening#%d" % e["frame"]})
    kinds = collections.Counter(r["field"] for r in out)
    target = ROOT / "tests/golden/2026-12-17"
    with open(target / "npc-values.jsonl", "w", encoding="utf8", newline="\n") as f:
        for r in out:
            f.write(json.dumps(r, ensure_ascii=False, separators=(",", ":")) + "\n")
    print("%d opens, %s" % (opens, dict(kinds)))


if __name__ == "__main__":
    main()

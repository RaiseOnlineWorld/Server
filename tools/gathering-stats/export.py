"""The recording summary of the gathering nodes: every node life of the official recordings, without anything private.

    bash C:/rizeonline/.superpowers/scripts/capture-lock.sh gathering \
        python tools/gathering-stats/export.py --tool <checkout>/tools/drop-tables --build 2026-12-17 --out <file>

Reads the zone UDP sessions of the recordings of one client build (from its first day on) through the reader of
tools/drop-tables (`zone_udp.walk`), one recording at a time, so run it through the readers' lock. A node life is a
node channel from its open to its close: the level (from the session's Welcome), the node class, the spawn place
(whole cm), and the node's status tapes (`ObjeStatus`, `TurnItemCurrentCount`, `TurnItemMaxCount`; handles of
catalog/builds/<build>). Times are seconds from the first node of the recording; `node` numbers the actors of one
recording (the same node keeps its number when it is opened again). No file name, address, character, account,
NetGUID or clock time: generate.py refuses a summary with anything else.
"""

import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
KEPT = ("ObjeStatus", "TurnItemCurrentCount", "TurnItemMaxCount")


def node_table(build):
    """{handle: (name, type, bits)} of NativeObjectBaseActor_C in `build`."""
    handles = {}
    with open(ROOT / "catalog/builds" / build / "udp/classes.toml", "rb") as f:
        for c in tomllib.load(f)["class"]:
            if c["name"] == "NativeObjectBaseActor_C":
                handles = {x["name"]: x["handle"] for x in c["fields"] if "handle" in x}
    with open(ROOT / "catalog/udp/classes/native_object_base_actor_c.toml", "rb") as f:
        types = {x["name"]: (x["type"], x.get("bits")) for c in tomllib.load(f)["class"] for x in c["fields"]}
    return {h: (n, *types[n]) for n, h in handles.items()}


def node_classes(build):
    """The placed node classes of the build's level export (`NativeObjectBaseActor_C` in their class chain)."""
    out = set()
    with open(ROOT / "data/builds" / build / "data/levels/level-actors.jsonl", encoding="utf8") as f:
        for line in f:
            for e in json.loads(line).get("exports") or []:
                if "NativeObjectBaseActor_C" in (e.get("classChain") or []):
                    out.add(e["class"])
    return out


def read_value(zu, r, kind, bits):
    """One property of the node record (the types of catalog/udp/classes/native_object_base_actor_c.toml)."""
    if kind == "bool":
        return r.u(1)
    if kind.startswith("enum:"):
        return r.u(bits)
    if kind == "u8":
        return r.u(8)
    if kind == "object":
        return zu.read_ref(r)[0]
    if kind == "vector_q100":
        return zu.packed_vector(r, 100)
    if kind == "rotator":  # per axis a bit, then 16 bits
        return [r.u(16) if r.u(1) else 0 for _ in range(3)]
    if kind == "fname":
        return r.name()
    if kind == "rep_movement":  # FRepMovement::NetSerialize (crates/ro-protocol/src/ue/movement.rs)
        flags = r.u(4)
        location = zu.packed_vector(r, 1)
        [r.u(8) if r.u(1) else 0 for _ in range(3)]
        zu.packed_vector(r, 1)
        if flags & 2:
            zu.packed_vector(r, 1)
        for bit in (4, 8):
            if flags & bit:
                r.packed()
        if r.u(1):
            zu.packed_vector(r, 1)
        return location
    raise zu.Short("type " + kind)


def tape(zu, table, bits):
    r = zu.Bits(bits.v, bits.n)
    if r.u(1):
        raise zu.Short("checksum bit")
    found = {}
    while (h := r.packed()) != 0:
        if h not in table:
            raise zu.Short("handle %d" % h)
        name, kind, width = table[h]
        found[name] = read_value(zu, r, kind, width)
    return found


def day_of(parts):
    m = re.search(r"(20\d{2})(\d{2})(\d{2})", parts[0].name)
    return "%s-%s-%s" % m.groups() if m else ""


def read(series, build, zu, recordings):
    """The summary rows of the recordings."""
    table, classes, out, unread = node_table(build), node_classes(build), [], 0
    for parts in series:
        day = day_of(parts)
        if day < build:
            continue
        start, names, lives = None, {}, []
        for path in parts:
            open_at = {}
            for number, session, e in zu.walk(path):
                key, kind = (number, e.get("ch")), e.get("kind")
                if kind == "open" and not e["static"] and e["location"]:
                    cls = zu.class_name(e["archetype"])
                    if cls not in classes:
                        continue
                    start = e["t"] if start is None else start
                    node = names.setdefault((parts.index(path), number, e["guid"]), len(names))
                    open_at[key] = {"level": session.map or "?", "class": cls, "node": node,
                                    "place": [round(v) for v in e["location"]], "opened": round(e["t"] - start, 2),
                                    "closed": None, "tapes": []}
                elif kind == "props" and key in open_at and e["own"]:
                    try:
                        found = tape(zu, table, e["bits"])
                    except zu.Short:
                        unread += 1
                        continue
                    kept = {k: found[k] for k in KEPT if k in found}
                    if kept:
                        open_at[key]["tapes"].append([round(e["t"] - start, 2), kept])
                elif kind == "close" and key in open_at:
                    life = open_at.pop(key)
                    life["closed"] = round(e["t"] - start, 2)
                    lives.append(life)
            lives.extend(open_at.values())
        if lives:
            out.append({"day": day, "build": build, "lives": lives})
        print("read one recording, peak %d MB" % recordings.peak_mb(), file=sys.stderr)
    return {"build": build, "recordings": out, "unread_tapes": unread}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--tool", type=Path, required=True, help="tools/drop-tables of a checkout that has it")
    p.add_argument("--build", default="2026-12-17")
    p.add_argument("--out", type=Path, required=True)
    a = p.parse_args()
    sys.path.insert(0, str(a.tool))
    import recordings  # noqa: PLC0415
    import zone_udp  # noqa: PLC0415

    recordings.quiet()
    series = [s for s in recordings.recordings() if "-MERGED" not in s[0].name]
    summary = read(series, a.build, zone_udp, recordings)
    a.out.write_text(json.dumps(summary, indent=1) + "\n", encoding="utf8")
    print("%d recordings, %d node lives, %d tapes not read" % (
        len(summary["recordings"]), sum(len(r["lives"]) for r in summary["recordings"]), summary["unread_tapes"]))


if __name__ == "__main__":
    main()

"""Finds which old function each field index of another client build is.

    python find_field_map.py <capture> <class-net-field-tables.json> [--class NAME] [--like NAME]

The table is the prototype's class net cache of build 2026-12-04 (order and kind of every field).
A class net cache holds each class layer's fields sorted by name, base class first, so a build that
adds or removes functions keeps the ORDER of the others: the map from new to old index only rises.
For every index seen in the capture the script lists the old functions of the same direction whose
layout reads every payload to the last bit, then drops those that no rising map can use.

`?NAME` is a function the catalog has no layout for: it cannot be tested, so it is never excluded by
size, only by order. An index without any candidate is a new function or a changed layout.
Run it on a capture of 2026-12-04 first: every index must come out as itself.
"""

import argparse
import collections
import json

from layouts import Layouts, Unresolved, read_fields
from zone_udp import Short, walk


def sections(path, cls):
    out = []
    for _, _, e in walk(path):
        if e["kind"] == "fields" and e["cls"] == cls:
            out.append((e["s2c"], e["frame"], e["bits"]))
    return out


def cache_sizes(found, highest=600):
    """The net cache sizes that split every section exactly."""
    out = []
    for count in range(1, highest):
        try:
            for _, _, bits in found:
                read_fields(bits, count)
        except Short:
            continue
        out.append(count)
    return out


def candidates(layouts, table, owner, calls):
    """Per (index, s2c) the old indices that read all payloads."""
    out = {}
    for (index, s2c), payloads in calls.items():
        fits = []
        for f in table:
            if f["kind"] != "rpc" or ("NetServer" in f["net"]) == s2c:
                continue
            rpc = layouts.rpcs.get((owner, f["name"]))
            if rpc is None:
                fits.append((f["index"], False))
                continue
            try:
                for bits in payloads:
                    layouts.params(owner, f["name"], bits)
                fits.append((f["index"], True))
            except Unresolved:
                fits.append((f["index"], False))
            except (Short, OverflowError):
                pass
        out[index, s2c] = fits
    return out


def rising(cands):
    """Keeps, per index, the candidates on some strictly rising map of the most indexes possible.

    An index that no such map can use is left out: a new function, a changed layout, or a payload
    that fits an old function by accident.
    """
    keys = sorted(k for k in cands if cands[k])
    if not keys:
        return {}
    best = {}  # (position, candidate) -> longest rising map that ends / starts there
    for side, order in ((0, range(len(keys))), (1, range(len(keys) - 1, -1, -1))):
        done = []
        for i in order:
            now = []
            for c in cands[keys[i]]:
                n = 1 + max((m for old, m in done if (old < c[0] if side == 0 else old > c[0])), default=0)
                best.setdefault((i, c), [0, 0])[side] = n
                now.append((c[0], n))
            done += now
    longest = max(x + y - 1 for x, y in best.values())
    keep = collections.defaultdict(list)
    for (i, c), (x, y) in best.items():
        if x + y - 1 == longest:
            keep[keys[i]].append(c)
    return {k: sorted(v) for k, v in keep.items()}


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("capture")
    p.add_argument("tables")
    p.add_argument("--class", dest="cls", default="ModularPlayerCharacter_C")
    p.add_argument("--like", help="the class of the table and the catalog, when named otherwise")
    p.add_argument("--count", type=int, help="net cache size to use (default: the smallest that fits)")
    a = p.parse_args()
    owner = a.like or a.cls
    with open(a.tables, encoding="utf8") as f:
        table = json.load(f)["classes"][owner]["fields"]
    found = sections(a.capture, a.cls)
    if not found:
        raise SystemExit("the capture has no call on " + a.cls)
    sizes = cache_sizes(found)
    print("%s: %d calls sections; net cache sizes that split them all: %s; old size %d" % (
        a.cls, len(found), "%d..%d" % (sizes[0], sizes[-1]) if sizes else "NONE", len(table)))
    if not sizes:
        raise SystemExit("the field sections do not split: another field header or another class")
    calls = collections.defaultdict(list)
    for s2c, _, bits in found:
        for index, payload in read_fields(bits, a.count or sizes[0]):
            calls[index, s2c].append(payload)
    layouts = Layouts()
    cands = candidates(layouts, table, owner, calls)
    kept = rising(cands)
    name = {f["index"]: f["name"] for f in table}
    for key in sorted(calls):
        alone, order = cands[key], kept.get(key, [])
        sizes = sorted({b.n for b in calls[key]})
        text = ", ".join(("" if ok else "?") + "%s(%d, %+d)" % (name[i], i, key[0] - i) for i, ok in order)
        print("%4d %s n=%-4d bits %s | fit %d, in order %d: %s" % (
            key[0], "s2c" if key[1] else "c2s", len(calls[key]),
            sizes if len(sizes) < 6 else "%d..%d" % (sizes[0], sizes[-1]), len(alone), len(order),
            text or "NONE (new function, changed layout or an accidental fit)"))


if __name__ == "__main__":
    main()

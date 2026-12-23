"""Compares what the wire form of our calls and properties hangs on between two object dumps.

    python tools/build-layer/compare_layouts.py <old dump> <new dump>

For every class of make_cache.CLASSES: the parameters of each net function both builds have and the type of
each replicated property, with the members of their structs (also inside arrays) and the number of bits of
their enums. Prints only differences. The dumps name no enum for a function parameter, so an enum behind a
parameter is compared through the list of all enums whose width changed.
"""

import json
import sys

import make_cache


def load(path):
    structs, enums = {}, {}
    with open(path, encoding="utf8") as lines:
        for line in lines:
            if line[:40].count('"kind":"struct"'):
                d = json.loads(line)
                structs.setdefault(d["name"], d["props"])
            elif line[:40].count('"kind":"enum"'):
                d = json.loads(line)
                enums.setdefault(d["name"], [e["value"] for e in d["entries"]])
    return make_cache.load(path), structs, enums


def bits(values):
    return max(1, max(values).bit_length()) if values and max(values) >= 0 else None


def shape(p, structs, depth=0):
    skip = ("offset", "size", "prop_flags", "name", "bool_mask", "addr")
    own = tuple((k, str(v)) for k, v in sorted(p.items()) if k not in skip)
    name = p.get("struct_type") or p.get("inner_struct_type")
    inner = tuple((m["name"].lower(), shape(m, structs, depth + 1)) for m in structs.get(name, [])) if name and depth < 8 else ()
    return own, inner


def main():
    (old, old_s, old_e), (new, new_s, new_e) = (load(p) for p in sys.argv[1:3])
    seen = {"calls": 0, "properties": 0}
    for name in make_cache.CLASSES:
        if name not in old or name not in new:
            print("not in both dumps:", name)
            continue
        for c in make_cache.chain(new, name):
            before = old[c["name"]]
            f_old = {f["name"].lower(): f for f in before.get("funcs", [])}
            for f in c.get("funcs", []):
                if not int(f["flags"], 16) & make_cache.FUNC_NET or f["name"].lower() not in f_old:
                    continue
                g = f_old[f["name"].lower()]
                seen["calls"] += 1
                a, b = ([(p["name"].lower(), shape(p, s)) for p in x["params"]] for x, s in ((g, old_s), (f, new_s)))
                if a != b or (int(f["flags"], 16) ^ int(g["flags"], 16)) & 0x12040C0:
                    print("CALL", c["name"], f["name"], a, "->", b, g["flags"], f["flags"])
            p_old = {p["name"].lower(): p for p in before["props"]}
            for p in c["props"]:
                net, q = int(p["prop_flags"], 16) & make_cache.CPF_NET, p_old.get(p["name"].lower())
                was = q is not None and int(q["prop_flags"], 16) & make_cache.CPF_NET
                seen["properties"] += bool(net)
                if bool(net) != bool(was):
                    print("PROPERTY", c["name"], p["name"], "now replicated" if net else "no longer replicated")
                elif net and shape(p, new_s) != shape(q, old_s):
                    print("PROPERTY", c["name"], p["name"], shape(q, old_s), "->", shape(p, new_s))
    print("compared (a base class counts for each of its classes):", seen)
    print("enums whose width changed:", {n: (bits(old_e[n]), bits(v)) for n, v in new_e.items() if n in old_e and bits(old_e[n]) != bits(v)})


if __name__ == "__main__":
    main()

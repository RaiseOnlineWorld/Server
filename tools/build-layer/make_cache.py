"""Builds the class net caches of a client build from its object dump.

    python tools/build-layer/make_cache.py <UE5CEDumper dump .jsonl> tools/build-layer/cache-<build>.json [--check]

The dump is a local file and is never committed; the cache holds only what decides the numbers: for each
class its fields in cache order, with the class that owns them, kind and name.

Rule (UE 5.8.2, FClassNetCacheMgr::GetClassNetCache, UClass::SetUpRuntimeReplicationData): base class
first; within a class first the replicated properties it owns (CPF_Net 0x20) in declaration order, then the
functions with FUNC_Net (0x40) that override no function of a base class, sorted by name without regard to
case. Proven on build 2026-12-04: the same script gives cache-2026-12-04.json, which came from another
source and whose numbers are those of the captures.
"""

import argparse
import json
import sys
from pathlib import Path

CPF_NET, FUNC_NET = 0x20, 0x40
CLASSES = [
    "MMOPlayerController_C", "ModularPlayerCharacter_C", "MMOPlayerState_C", "MerchantProxyLite_C",
    "SocialGameState_C", "SocialSystemComponent_C", "CharacterHelperComponent_C", "NPC_C",
    "ChatArea_Base_C", "WorldSettings", "NativeObjectBaseActor_C", "DropBox_C", "BP_NPC_Base_C", "Pet_C",
]


def load(dump):
    out = {}
    with open(dump, encoding="utf8") as lines:
        for line in lines:
            if '"kind":"class"' in line[:40]:
                d = json.loads(line)
                out.setdefault(d["name"], d)
    return out


def chain(classes, name):
    out = []
    while name:
        c = classes.get(name)
        if c is None:
            sys.exit("the dump has no class " + name)
        out.append(c)
        name = c["super"]
    return out[::-1]


def fields(classes, name):
    out, properties, functions = [], set(), set()
    for c in chain(classes, name):
        owned = [p for p in c["props"] if p["name"] not in properties]
        rows = [("property", p["name"]) for p in owned if int(p["prop_flags"], 16) & CPF_NET]
        net = [f["name"] for f in c.get("funcs", []) if int(f["flags"], 16) & FUNC_NET and f["name"].lower() not in functions]
        rows += [("rpc", n) for n in sorted(net, key=str.lower)]
        out += [{"index": len(out) + i, "class": c["name"], "kind": k, "name": n} for i, (k, n) in enumerate(rows)]
        properties |= {p["name"] for p in c["props"]}
        functions |= {f["name"].lower() for f in c.get("funcs", [])}
    return out


def render(source, table):
    rows = ["{", ' "_source": %s,' % json.dumps(source), ' "classes": {']
    for n, (name, found) in enumerate(table.items()):
        rows.append("  %s: [" % json.dumps(name))
        rows += ["   " + json.dumps(f) + ("," if i < len(found) - 1 else "") for i, f in enumerate(found)]
        rows.append("  ]" + ("," if n < len(table) - 1 else ""))
    return "\n".join(rows + [" }", "}"]) + "\n"


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("dump", type=Path)
    p.add_argument("cache", type=Path)
    p.add_argument("--check", action="store_true", help="compare every class of the file with the dump, write nothing")
    a = p.parse_args()
    classes = load(a.dump)
    if not a.check:
        table = {n: fields(classes, n) for n in CLASSES if n in classes}
        a.cache.write_text(render("%s, by tools/build-layer/make_cache.py" % a.dump.name, table), "utf8", newline="\n")
        print({n: len(f) for n, f in table.items()}, "not in the dump:", [n for n in CLASSES if n not in classes])
        return
    wrong = 0
    for name, old in json.loads(a.cache.read_text("utf8"))["classes"].items():
        new = fields(classes, name)
        first = next((i for i, (x, y) in enumerate(zip(old, new)) if x != y), None)
        same = first is None and len(old) == len(new)
        wrong += not same
        print("%-28s %3d fields, %s" % (name, len(old), "equal" if same else "DIFFERENT (%d), first %s / %s" % (
            len(new), old[first] if first is not None else "-", new[first] if first is not None else "-")))
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()

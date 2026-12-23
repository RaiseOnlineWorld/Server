"""Writes the RPC field indexes of a client build into its catalog layer, from its class net caches.

    python tools/build-layer/derive_rpcs.py tools/build-layer/<build>.toml [--check]

Reads cache-<build>.json (make_cache.py), the records of catalog/udp/rpcs and the input file, and writes
catalog/builds/<build>/udp/rpcs.toml. The output is never edited by hand.

The input file holds what a recording of the build shows: `calls` with name and index. Every one of them is
compared with the cache; one that differs stops the script, so the cache is never taken on trust alone.
A record whose function the build does not have gets no index and is named in a comment: the record stays, so
the code that uses it compiles for every build (K248), and it cannot be sent.
"""

import argparse
import collections
import json
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def quote(text):
    return json.dumps(text, ensure_ascii=False)


def build(spec):
    name = spec["build"]
    caches = json.loads((Path(__file__).parent / ("cache-%s.json" % name)).read_text("utf8"))
    given = {c["name"]: c for c in spec["class"]}
    records = []
    for path in sorted((ROOT / "catalog/udp/rpcs").glob("*.toml")):
        records += load(path).get("rpc", [])
    out = [
        "# Build layer (R-PROTO-11): RPC field indices of client build %s." % name,
        "# Written by tools/build-layer/derive_rpcs.py from tools/build-layer/cache-%s.json; do not edit by hand." % name,
        "",
    ]
    report, used = {}, set()
    for cls in dict.fromkeys(r["class"] for r in records):
        if cls in spec.get("no_cache", []):
            continue
        c = given.get(cls)
        if c is None:
            sys.exit("the input says nothing about " + cls)
        fields = caches["classes"][c.get("cache", cls)]
        index = {f["name"].lower(): f["index"] for f in fields if f["kind"] == "rpc"}
        recorded = {}
        for call in c.get("calls", []):
            if index.get(call["name"].lower()) != call["index"]:
                sys.exit("%s.%s: the recording shows %d, the cache says %s" % (
                    cls, call["name"], call["index"], index.get(call["name"].lower())))
            recorded[call["name"].lower()] = call["source"]
        used.add(cls)
        tally, gone = collections.Counter(), []
        for r in (r for r in records if r["class"] == cls):
            client = r.get("client_name", r["name"]).lower()
            if client not in index:
                gone.append(r["name"])
                tally["not in this build"] += 1
                continue
            source = "class net cache from the object dump of the client (tools/build-layer/make_cache.py)"
            if client in recorded:
                source += "; " + recorded[client]
            tally["verified, also recorded" if client in recorded else "verified"] += 1
            out += ["[[rpc]]", "class = %s" % quote(cls), "name = %s" % quote(r["name"]), "index = %d" % index[client],
                    "source = %s" % quote(source), 'status = "verified"', ""]
        if gone:
            out += ["# Not in this build; no index, so they cannot be sent. The records stay for the code (K248):"]
            out += ["#   %s.%s" % (cls, n) for n in gone] + [""]
        have = {r.get("client_name", r["name"]).lower() for r in records if r["class"] == cls}
        missing = [f["name"] for f in fields if f["kind"] == "rpc" and f["name"].lower() not in have]
        report[cls] = (tally, missing)
    if set(given) - used:
        sys.exit("classes of the input without a record: %s" % sorted(set(given) - used))
    return "\n".join(out).rstrip("\n") + "\n", report


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("input", type=Path)
    p.add_argument("--check", action="store_true", help="compare with the file on disk, write nothing")
    a = p.parse_args()
    spec = load(a.input)
    text, report = build(spec)
    for name, (tally, missing) in report.items():
        print("%-28s %s%s" % (name, "  ".join("%s %d" % x for x in tally.items()),
                              "  NO RECORD: " + ", ".join(missing) if missing else ""))
    target = ROOT / "catalog/builds" / spec["build"] / "udp/rpcs.toml"
    if a.check:
        if target.read_text("utf8") != text:
            sys.exit("%s is not what the input gives" % target)
    else:
        target.write_text(text, "utf8", newline="\n")


if __name__ == "__main__":
    main()

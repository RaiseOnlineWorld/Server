"""Writes which catalog records are proven on the current client version (K254).

    python mark_verified.py [--tally <tally.json> ...] [--seen <tally.json> ...] [--exports <classes.jsonl> ...]
        [--catalog <catalog>] [--matrix <folder>] [--open] [--phase N]

The version is `[current]` of implementation-matrix.toml, the one place a patch changes. The marks go to
verified-on.toml beside it (never edited by hand; other versions' marks are kept). Sources:
  --tally    recording: the output of capture_tally.py for the current build. Marked is a record whose layout
             read EVERY message of its opcode or index to the end, and that did send something. A call whose
             index the build layer only derived (`guessed`) is not marked
  --exports  client files: the packages' classes as CUE4Parse JSON, one asset a line. Marked is a call that the
             package declares with the catalog's direction and parameters, all of them of engine types without a
             layout of their own, and whose index is known. A struct or an enum of the game can change without
             the function changing, so a call with one needs a recording. A call that was verified on the
             previous version gets the mark `unchanged` and stays verified (K256), any other `client_files`:
             its layout is checked and it needs a trial
  --seen     K398 (3): the output of capture_tally.py for one of the six official sessions of 2026-12-22 to
             2026-12-26, of the current build or of a later one (the sessions of 2026-12-25 and 2026-12-26 ran client
             17.0.1 while the matrix stays on 17.0.0, K321). Marked `recording` is every record the tally names in its
             own direction, whether its layout reads every message or not, and only when it has no recording mark of
             the version yet; a call needs an index of that build's layer that is not `guessed`. The evidence begins
             with "K398 (3)". Only for those six sessions: a new recording goes through --tally
  with --exports also the [[layer]] tables of tools/build-layer/<build>.toml: a call the packages no longer
             have is marked removed
--open lists the rows that need a trial on the current version; without another argument nothing is written.
"""

import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from capture_tally import need  # noqa: E402

HERE = Path(__file__).resolve().parent
HOW = ("client_files", "recording", "removed", "test", "unchanged")
VERIFIES = ("recording", "test", "unchanged")
SIMPLE = {"BoolProperty": "bool", "IntProperty": "i32", "Int64Property": "i64", "UInt32Property": "u32",
          "StrProperty": "fstring", "NameProperty": "fname", "ObjectProperty": "object", "FloatProperty": "f32",
          "DoubleProperty": "f64"}
STRUCTS = {"Class'Vector'": "vector", "Class'Rotator'": "rotator"}


def read(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


class Catalog:
    def __init__(self, root, build):
        self.rows, self.rpcs, self.nmt = {}, {}, {}
        for path in sorted((root / "tcp/opcodes").glob("*.toml")):
            for op in read(path)["opcode"]:
                for s in op["sub_opcodes"]:
                    self.rows["tcp:0x%02x:%s" % (op["id"], s["name"])] = s
        for path in sorted((root / "udp/rpcs").glob("*.toml")):
            for r in read(path).get("rpc", []):
                self.rows["rpc:%s.%s" % (r["class"], r["name"])] = self.rpcs[r["class"], r["name"]] = r
        for n in read(root / "udp/nmt.toml")["nmt"]:
            self.rows["nmt:" + n["name"]] = self.nmt[n["id"]] = n
        for path in sorted((root / "http").glob("*.toml")):
            for e in read(path).get("endpoint", []):
                self.rows["http:" + e["name"]] = e
        for path in sorted((root / "socketio").glob("*.toml")):
            for e in read(path).get("socketio_event", []):
                self.rows["socketio:%s.%s.%s" % (e["service"], e["direction"], e["name"])] = e
        self.root, self.layers = root, {}
        self.layer = self.layer_of(build)

    def layer_of(self, build):
        """{(class, name): row} of the build layer of `build`."""
        if build not in self.layers:
            path = self.root / "builds" / build / "udp/rpcs.toml"
            need(path, "the build layer of build %s; name a catalog with it with --catalog" % build)
            self.layers[build] = {(r["class"], r["name"]): r for r in read(path)["rpc"]}
        return self.layers[build]

    def index_known(self, key, build=None):
        row = (self.layer if build is None else self.layer_of(build)).get(key, {})
        return "index" in row and row.get("status") != "guessed"


def from_tally(tally, catalog):
    """{record id: evidence} of the records a recording proves."""
    out = {}
    where = "%s: %%d times, first at %%s" % tally["recording"]
    for row in tally["tcp"]:
        if "NOT DECODED" in row["records"]:
            continue
        for name, count in row["records"].items():
            out["tcp:0x%02x:%s" % (row["op"], name)] = where % (count, row["first"])
    for row in tally["udp_control"]:
        if row["id"] in catalog.nmt and set(row.get("layout", {})) == {"reads"}:
            out["nmt:" + catalog.nmt[row["id"]]["name"]] = where % (row["count"], row["first"])
    for row in tally["udp_calls"]:
        key = (row["class"], row["name"])
        if key not in catalog.rpcs or not catalog.index_known(key):
            continue
        if "reads" in row["layout"] and set(row["layout"]) <= {"reads", "reads, nothing sent"} \
                and catalog.rpcs[key]["direction"] in (row["direction"], "both"):
            out["rpc:%s.%s" % key] = where % (row["count"], row["first"])
    return {i: e for i, e in out.items() if i in catalog.rows}


def seen_in(tally, catalog):
    """K398 (3): {record id: evidence} of every catalog record a tally names in its own direction, read or not."""
    out = {}
    where = "K398 (3): seen in %s (build %s): %%d times, first at %%s" % (tally["recording"], tally["build"])

    def own(record, direction):
        return record.get("direction", direction) in (direction, "both")

    for row in tally["tcp"]:
        for name, count in row["records"].items():
            key = "tcp:0x%02x:%s" % (row["op"], name)
            if key in catalog.rows and own(catalog.rows[key], row["direction"]):
                out[key] = where % (count, row["first"])
    for row in tally["udp_control"]:
        if row["id"] in catalog.nmt and own(catalog.nmt[row["id"]], row["direction"]):
            out["nmt:" + catalog.nmt[row["id"]]["name"]] = where % (row["count"], row["first"])
    for row in tally["udp_calls"]:
        key = (row["class"], row["name"])
        if key in catalog.rpcs and catalog.index_known(key, tally["build"]) and own(catalog.rpcs[key], row["direction"]):
            out["rpc:%s.%s" % key] = where % (row["count"], row["first"])
    return out


def type_of(p):
    """The catalog type of an exported parameter, or None when its form is not in the function itself."""
    kind = p["Type"]
    if kind == "ByteProperty":
        return "u8" if not p.get("Enum") else None
    if kind == "StructProperty":
        return STRUCTS.get(p.get("Struct", {}).get("ObjectName"))
    if kind == "ArrayProperty":
        inner = type_of(p["Inner"])
        return inner and "array:" + inner
    return SIMPLE.get(kind)


def lines_of(paths):
    for path in paths:
        with open(path, encoding="utf8") as f:
            yield from f


def functions(lines):
    """{(class, function): (direction, [(name, type)])} of the net functions of exported packages."""
    out = {}
    for line in lines:
        for e in json.loads(line).get("exports", []):
            flags = e.get("FunctionFlags", "").split(" | ")
            if e.get("Type") != "Function" or "FUNC_Net" not in flags:
                continue
            cls = re.search(r"'(.+)'", e["Outer"]["ObjectName"])[1]
            params = [(p["Name"], type_of(p)) for p in e.get("ChildProperties", [])
                      if "Parm" in p.get("PropertyFlags", "").split(" | ")]
            out[cls, e["Name"]] = ("c2s" if "FUNC_NetServer" in flags else "s2c", params)
    return out


def plain(name):
    return re.sub(r"[^a-z0-9]", "", name.lower())


def from_exports(found, declared_in, catalog):
    """({record id: evidence}, [what differs]): the calls the packages declare as the catalog does."""
    out, differ = {}, []
    for key, record in catalog.rpcs.items():
        cls = declared_in.get(key)
        if (cls, key[1]) not in found:
            continue
        direction, params = found[cls, key[1]]
        # The catalog names the numbers of some plain integers: an enum of 32 bits is an int in the client.
        mine = [(p.get("client_name", p["name"]), "i32" if p["type"].startswith("enum:") and p.get("bits") == 32 else p["type"])
                for p in record.get("params", [])]
        name = "rpc:%s.%s" % key
        if direction != record["direction"] or len(params) != len(mine):
            differ.append("%s: the package has %s with %d parameters, the catalog %s with %d" % (
                name, direction, len(params), record["direction"], len(mine)))
            continue
        if any(theirs[1] is None for theirs in params):
            continue
        if [(plain(n), t) for n, t in params] != [(plain(n), t) for n, t in mine]:
            differ.append("%s: the package has %s, the catalog %s" % (name, params, mine))
            continue
        if catalog.index_known(key):
            out[name] = "the package of %s declares it with the same parameters; index known" % cls
    return out, differ


def declaring_classes(cache):
    return {(cls, f["name"]): f["class"] for cls, fields in cache["classes"].items() for f in fields if f["kind"] == "rpc"}


def removed(layers, declared_in, catalog, build):
    """{record id: evidence} of the calls whose class lost them."""
    gone = {(layer["class"], name) for layer in layers for name in layer.get("removed", [])}
    return {"rpc:%s.%s" % key: "the package of %s of build %s does not have it" % (declared_in[key], build)
            for key in catalog.rpcs if (declared_in.get(key), key[1]) in gone}


def merged(old, new, version):
    """The old marks without those `new` renews ({how: {id: evidence}}), and the new ones, sorted."""
    kept = [m for m in old if not (m["version"] == version and m["how"] in new)]
    kept += [{"id": i, "version": version, "how": how, "evidence": e} for how, marks in new.items() for i, e in marks.items()]
    return sorted(kept, key=lambda m: (m["id"], m["version"], m["how"]))


def text_of(marks):
    out = ["# On which client version a record was checked, and how (K254). Written by",
           "# tools/capture-inventory/mark_verified.py; do not edit by hand. docs/tools/capture-inventory.md", ""]
    for m in marks:
        assert m["how"] in HOW, m
        out += ["[[verified]]"] + ["%s = %s" % (k, json.dumps(m[k], ensure_ascii=False)) for k in ("id", "version", "how", "evidence")] + [""]
    return "\n".join(out)


def state(record, how):
    """How far a record is checked on a version, from its marks of that version; as MatrixRow::check_on."""
    if "removed" in how:
        return "not in this version"
    if record["status"] == "verified" and any(h in VERIFIES for h in how):
        return "verified"
    return "layout checked" if how else "to check again"


def states(catalog, marks, version):
    """{record id: state} on a version."""
    how = {}
    for m in marks:
        if m["version"] == version:
            how.setdefault(m["id"], set()).add(m["how"])
    return {i: state(r, how.get(i, set())) for i, r in catalog.rows.items()}


def split_by_history(declared, catalog, marks, current):
    """({id: evidence} of the unchanged records, the same of those that were not verified before)."""
    previous, build = current.get("previous_version"), current["previous_build"]
    # Without marks of the previous version (17.0.0 is the first with any) the catalog status speaks for it.
    before = states(catalog, marks, previous) if previous else {i: r["status"] for i, r in catalog.rows.items()}
    unchanged = {i: "verified on build %s, unchanged since; %s" % (build, e) for i, e in declared.items() if before[i] == "verified"}
    return unchanged, {i: e for i, e in declared.items() if i not in unchanged}


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--tally", type=Path, nargs="*", default=[])
    p.add_argument("--seen", type=Path, nargs="*", default=[], help="K398 (3): a tally of one of the six official sessions")
    p.add_argument("--exports", type=Path, nargs="*", default=[])
    p.add_argument("--catalog", type=Path, default=HERE.parents[1] / "catalog")
    p.add_argument("--matrix", type=Path, help="the folder of implementation-matrix.toml, if not the catalog")
    p.add_argument("--layers", type=Path, default=HERE.parent / "build-layer",
                   help="the folder of the build layer's input and of the class net cache, which says who declares a call")
    p.add_argument("--open", action="store_true")
    p.add_argument("--phase", type=int)
    a = p.parse_args()
    folder = a.matrix or a.catalog
    current = read(folder / "implementation-matrix.toml")["current"]
    version, build = current["version"], current["build"]
    target = folder / "verified-on.toml"
    marks = read(target).get("verified", []) if target.is_file() else []
    need(a.catalog / "builds" / build / "udp/rpcs.toml", "the build layer of the current client; name a catalog with it with --catalog")
    if a.exports:
        need(a.layers / (build + ".toml"), "the input of the build layer; name its folder with --layers")
    catalog, new = Catalog(a.catalog, build), {}
    for path in a.tally:
        tally = json.loads(path.read_text("utf8"))
        if tally["build"] != build:
            sys.exit("%s is of build %s, the current one is %s" % (path, tally["build"], build))
        # A second recording of the version adds to the first one.
        new.setdefault("recording", {m["id"]: m["evidence"] for m in marks
                                     if m["version"] == version and m["how"] == "recording"})
        new["recording"].update(from_tally(tally, catalog))
    for path in a.seen:
        tally = json.loads(path.read_text("utf8"))
        new.setdefault("recording", {m["id"]: m["evidence"] for m in marks
                                     if m["version"] == version and m["how"] == "recording"})
        for i, e in seen_in(tally, catalog).items():
            new["recording"].setdefault(i, e)
    if a.exports:
        spec = read(a.layers / (build + ".toml"))
        cache = a.layers / ("cache-%s.json" % spec["old_build"])
        declared = declaring_classes(json.loads(cache.read_text("utf8")))
        same, differ = from_exports(functions(lines_of(a.exports)), declared, catalog)
        new["unchanged"], new["client_files"] = split_by_history(same, catalog, marks, current)
        for line in differ:
            print("DIFFERS  " + line)
        new["removed"] = removed(spec.get("layer", []), declared, catalog, build)
    if new:
        marks = merged(marks, new, version)
        target.write_text(text_of(marks), "utf8", newline="\n")
        for how, rows in new.items():
            print("%-13s %d records on %s" % (how, len(rows), version))
    now = {i: s for i, s in states(catalog, marks, version).items() if a.phase in (None, catalog.rows[i].get("phase"))}
    for name in ("verified", "layout checked", "to check again", "not in this version"):
        print("%-20s %d of %d on %s" % (name, list(now.values()).count(name), len(now), version))
    if a.open:
        for i, s in sorted(now.items(), key=lambda x: (str(catalog.rows[x[0]].get("phase")), x)):
            if s in ("layout checked", "to check again"):
                print("  phase %s, %s: %s, %s" % (catalog.rows[i].get("phase"), catalog.rows[i].get("impl"), i, s))


if __name__ == "__main__":
    main()

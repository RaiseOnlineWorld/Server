"""What a recording has that the catalog and the implementation matrix do not know.

    python compare_catalog.py <tally.json> [--catalog <catalog>] [--strict] [--reopen]

The tally comes from capture_tally.py. Sections of the answer:
  A  not in the catalog: opcodes, sub-opcodes, control messages, call indexes without a name and
     enum numbers. A row that catalog/implementation-matrix.toml lists under [[unnamed]] is marked
     "entered"; --strict ends with an error while one is not entered
  B  in the catalog, not implemented (impl none or stub), now seen
  C  the source text of the record calls it, or a form of it, never captured; add "recorded on <date>"
  D  known by name, but the layout does not read every message
  E  actor classes without a catalog class, blocks nothing could read, other TCP connections
  F  marked never_sent, or listed as a refusal, and yet in the recording in the record's own
     direction (a recording reopens such a row, K370 (1)): the mark, the count and the recording

--reopen writes section F into the catalog (K398 (1): a recording that shows a never_sent or refused
record opens it again by itself): the mark is taken off, `impl` becomes "none", a record of a closed
phase moves to the phase after `closed_phase` (after Phase 9 to phase 11, K408: phase 10 is the Linux port
and owns no record), and its `source` says which recording reopened it. Run
`ro-codegen generate` afterwards, as after every catalog change.
"""

import argparse
import json
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from capture_tally import need  # noqa: E402

HERE = Path(__file__).resolve().parent
NEVER = ("never captured", "never sent", "not captured", "never on the wire", "never seen")
# K408: phase 10 is the Linux port and owns no record; a reopened record skips it.
LINUX_PHASE = 10


def read(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


class Catalog:
    def __init__(self, root, build):
        self.tcp, self.rpcs, self.nmt, self.index = {}, {}, {}, {}
        for path in sorted((root / "tcp/opcodes").glob("*.toml")):
            for op in read(path)["opcode"]:
                for s in op["sub_opcodes"]:
                    self.tcp.setdefault((op["id"], s["direction"]), []).append(s)
        for path in sorted((root / "udp/rpcs").glob("*.toml")):
            for r in read(path).get("rpc", []):
                self.rpcs[r["class"], r["name"]] = r
        for n in read(root / "udp/nmt.toml")["nmt"]:
            self.nmt[n["id"]] = n
        for r in read(root / "builds" / build / "udp/rpcs.toml")["rpc"]:
            if "index" in r:
                self.index.setdefault(r["class"], {})[r["index"]] = r["name"]
        settings = root / "implementation-matrix.toml"
        self.unnamed = {u["id"] for u in read(settings).get("unnamed", [])} if settings.is_file() else set()

    def neighbours(self, cls, index):
        """The nearest named indexes: functions stand in name order within the class that declares them."""
        known = self.index.get(cls, {})
        low = max((i for i in known if i < index), default=None)
        high = min((i for i in known if i > index), default=None)
        return " and ".join("%s (%d)" % (known[i], i) for i in (low, high) if i is not None)


def seen(row):
    size = str(row["min"]) if row["min"] == row["max"] else "%d..%d" % (row["min"], row["max"])
    return "%d times, size %s, %s to %s" % (row["count"], size, row["first"], row["last"])


def tcp_id(op, sub, direction):
    return "tcp:0x%02x%s:%s" % (op, "" if sub is None else "/0x%02x" % sub, direction)


def compare(tally, catalog):
    out = {k: [] for k in "ABCDEF"}
    # Section F as (kind, key, mark names, count) for --reopen: kind "rpc" (class, name), "nmt" (name) or
    # "tcp" (opcode, record name, direction).
    out["reopen"] = []
    build = tally["build"]
    recording = tally.get("recording", "?")

    def state(kind, record_id, record, row):
        """Sections B and C of a named record."""
        where = "%s (phase %s, %s)" % (record_id, record.get("phase"), record.get("impl"))
        if record.get("impl") in ("none", "stub"):
            out["B"].append("%s: %s" % (where, seen(row)))
        text = " ".join([record.get("source", ""), record.get("note", "")]).lower()
        if any(word in text for word in NEVER) and "recorded on" not in text:
            out["C"].append("%s: %s" % (where, seen(row)))
        reopened(record_id, record, row)

    def reopened(record_id, record, row):
        """Section F: a never_sent or refused record the recording holds in its own direction."""
        if record.get("direction", row.get("direction")) not in (row.get("direction"), "both"):
            return
        marks = []
        for key in ("never_sent", "refusal"):
            mark = record.get(key)
            if mark:
                decision = mark.get("decision") if isinstance(mark, dict) else None
                marks.append(key if decision is None else "%s %s" % (key, decision))
        if marks:
            out["F"].append("%s (%s, %s): %s in %s" % (
                record_id, ", ".join(marks), row.get("direction"), seen(row), recording))
            out["reopen"].append((record_id, row.get("direction"), ", ".join(marks), row["count"]))

    def unknown(record_id, row, more=""):
        mark = "entered" if record_id in catalog.unnamed else "NEW"
        out["A"].append((mark, "%s: %s%s" % (record_id, seen(row), more)))

    for row in tally["tcp"]:
        known = catalog.tcp.get((row["op"], row["direction"]), [])
        fitting = [s for s in known if "sub_id" not in s or s["sub_id"] == row["sub"]]
        name = tcp_id(row["op"], row["sub"], row["direction"])
        if not fitting:
            unknown(name, row)
            continue
        for record, count in row["records"].items():
            if record == "NOT DECODED":
                out["D"].append("%s: %d of %d do not read; %s" % (name, count, row["count"], seen(row)))
            else:
                found = next(s for s in fitting if s["name"] == record)
                state("tcp", "tcp:0x%02x:%s" % (row["op"], record), found, {**row, "count": count})
    for row in tally["tcp_odd_enums"]:
        unknown("tcp:0x%02x:%s:%s=%d" % (row["op"], row["record"], row["field"], row["value"]), row)
    for row in tally["udp_control"]:
        known = catalog.nmt.get(row["id"])
        if known:
            state("nmt", "nmt:" + known["name"], known, row)
        else:
            unknown("nmt:%d:%s" % (row["id"], row["direction"]), row)
    for row in tally["udp_calls"]:
        cls, name = row["class"], row["name"]
        if name is None:
            bits = "; payload bits %s" % row["payloads"] if "payloads" in row else ""
            unknown("rpc:%s:%s:%s:%d" % (cls, row["direction"], build, row["index"]), row,
                    "%s; between %s" % (bits, catalog.neighbours(cls, row["index"])))
            continue
        record = catalog.rpcs.get((cls, name))
        if record is None:
            unknown("rpc:%s.%s" % (cls, name), row)
            continue
        state("rpc", "rpc:%s.%s" % (cls, name), record, row)
        if record["direction"] not in (row["direction"], "both"):
            out["D"].append("rpc:%s.%s: the catalog says %s, seen %s; %s" % (
                cls, name, record["direction"], row["direction"], seen(row)))
        for layout, count in row["layout"].items():
            if not layout.startswith("reads"):
                out["D"].append("rpc:%s.%s: %d of %d: %s; %s" % (cls, name, count, row["count"], layout, seen(row)))
    for row in tally["udp_odd_enums"]:
        unknown("rpc:%s.%s:%s=%d" % (row["class"], row["name"], row["param"], row["value"]), row)
    out["E"] += ["actor class %s: %d opens" % (r["name"], r["count"]) for r in tally["udp_opens"] if r["class"] is None]
    out["E"] += ["%s, %s: %s" % (r["class"], r["why"], seen(r)) for r in tally["udp_unread"]]
    out["E"] += ["TCP port %d: %d connections, %s, %d bytes to and %d from the server" % (
        r["port"], r["connections"], r["kind"], r["c2s_bytes"], r["s2c_bytes"]) for r in tally["other_tcp"]]
    return out


HEADERS = {"rpc": "[[rpc]]", "nmt": "[[nmt]]", "tcp": "[[opcode.sub_opcodes]]"}


def blocks(lines, header):
    """(start, end) of the own key lines of every `header` table: from the header to its first sub-table
    or the next table, whichever comes first."""
    out = []
    for i, line in enumerate(lines):
        if line.strip() != header:
            continue
        end = i + 1
        while end < len(lines) and not lines[end].lstrip().startswith("[["):
            end += 1
        out.append((i, end))
    return out


def value(lines, start, end, key):
    """The raw value of `key = ...` among lines[start:end], or None."""
    for line in lines[start:end]:
        name, sep, rest = line.partition("=")
        if sep and name.strip() == key:
            return rest.strip()
    return None


def text_of(raw):
    return raw.strip('"') if raw else raw


def locate(catalog_root, record_id, direction):
    """The file, its lines and the (start, end) of the record's own keys, or None."""
    kind, _, key = record_id.partition(":")
    if kind == "rpc":
        cls, _, name = key.partition(".")
        files = sorted((catalog_root / "udp/rpcs").glob("*.toml"))
        want = lambda lines, b: (text_of(value(lines, *b, "class")), text_of(value(lines, *b, "name"))) == (cls, name)
    elif kind == "nmt":
        files = [catalog_root / "udp/nmt.toml"]
        want = lambda lines, b: text_of(value(lines, *b, "name")) == key
    elif kind == "tcp":
        op_text, _, name = key.partition(":")
        op = int(op_text, 16)
        files = sorted((catalog_root / "tcp/opcodes").glob("*.toml"))

        def want(lines, b):
            if (text_of(value(lines, *b, "name")), text_of(value(lines, *b, "direction"))) != (name, direction):
                return False
            # The opcode is the nearest [[opcode]] table above the block.
            for j in range(b[0] - 1, -1, -1):
                if lines[j].strip() == "[[opcode]]":
                    end = j + 1
                    while end < len(lines) and not lines[end].lstrip().startswith("[["):
                        end += 1
                    raw = value(lines, j, end, "id")
                    return raw is not None and int(raw, 0) == op
            return False
    else:
        return None
    for path in files:
        lines = path.read_text("utf8").split("\n")
        for b in blocks(lines, HEADERS[kind]):
            if want(lines, b):
                return path, lines, b
    return None


def reopen(catalog_root, rows, recording):
    """Writes section F into the catalog (K398 (1)). Returns (reopened ids, ids not found)."""
    settings = catalog_root / "implementation-matrix.toml"
    closed = read(settings).get("closed_phase", 0) if settings.is_file() else 0
    target = closed + 1
    if target == LINUX_PHASE:
        target += 1
    done, missing = [], []
    for record_id, direction, marks, count in rows:
        found = locate(catalog_root, record_id, direction)
        if found is None:
            missing.append(record_id)
            continue
        path, lines, (start, end) = found
        own = []
        for line in lines[start:end]:
            name = line.partition("=")[0].strip()
            if name in ("never_sent", "refusal"):
                continue
            if name == "impl":
                line = 'impl = "none"'
            elif name == "phase":
                phase = int(line.partition("=")[2].strip())
                if phase <= closed:
                    line = "phase = %d" % target
            elif name == "source" and line.rstrip().endswith('"'):
                note = (" Reopened by compare_catalog.py --reopen (K398 (1)): %s holds it %d times in its "
                        "direction, so its mark (%s) was taken off." % (recording, count, marks))
                line = line.rstrip()[:-1] + note.replace('"', "'") + '"'
            own.append(line)
        lines[start:end] = own
        path.write_text("\n".join(lines), encoding="utf8", newline="\n")
        done.append(record_id)
    return done, missing


TITLES = {"A": "Not in the catalog", "B": "In the catalog, not implemented, now seen",
          "C": "Called never captured, now seen", "D": "Known, but the layout does not read every message",
          "E": "Not compared: no catalog record of that kind",
          "F": "Marked never_sent or refused, yet recorded in its direction (reopen the row)"}


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("tally", type=Path)
    p.add_argument("--catalog", type=Path, default=HERE.parents[1] / "catalog")
    p.add_argument("--strict", action="store_true", help="fail while a row of section A is not entered")
    p.add_argument("--reopen", action="store_true", help="write section F into the catalog (K398 (1))")
    a = p.parse_args()
    tally = json.loads(a.tally.read_text("utf8"))
    need(a.catalog / "builds" / tally["build"] / "udp/rpcs.toml", "the build layer of the recorded client; name a catalog with it with --catalog")
    out = compare(tally, Catalog(a.catalog, tally["build"]))
    for section, title in TITLES.items():
        rows = out[section]
        print("%s. %s: %d" % (section, title, len(rows)))
        for row in rows:
            print("  " + (row if isinstance(row, str) else "[%s] %s" % row))
    if a.reopen:
        done, missing = reopen(a.catalog, out["reopen"], tally.get("recording", "a recording"))
        print("Reopened in the catalog: %d" % len(done))
        for record_id in done:
            print("  " + record_id)
        for record_id in missing:
            print("  not found, reopen by hand: " + record_id)
    if a.strict and any(mark == "NEW" for mark, _ in out["A"]):
        sys.exit("rows of section A are not entered in the catalog")


if __name__ == "__main__":
    main()

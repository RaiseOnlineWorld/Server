"""Counts every message of an official recording: no value of a message is kept, only its kind.

    python capture_tally.py <recording> [<recording> ...] <tally.json> [--readers <tools/drop-tables>] [--catalog <catalog>] [--build <build>]

Zone TCP by opcode and sub-opcode, other TCP by server port, UDP control messages, actor classes
and engine calls by class, direction and field index. The readers are those of tools/drop-tables
(framing, cipher, engine grammar; every text masked). compare_catalog.py compares the tally with
the catalog. One pass; the tally holds counts, sizes, times and small enum numbers (R-SEC-1, K125).
"""

import argparse
import collections
import json
import struct
import sys
import tomllib
from datetime import datetime, timedelta, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
LOCAL = timezone(timedelta(hours=3))  # the times of the capture notes
# A class whose calls the build layer lists under a class that begins with the same layers.
SHARES = {"BP_NPC_Base_C": "NPC_C"}
BIT_PATTERNS_UP_TO = 2  # bits: a call this short is a flag at most, so its pattern may be kept


def read(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def need(path, what):
    """Ends with a clear message when a part this tool builds on is not in the checkout."""
    if not path.exists():
        sys.exit("%s is missing: %s (docs/tools/capture-inventory.md, section What the scripts need)" % (path, what))


def clock(t):
    return datetime.fromtimestamp(t, LOCAL).strftime("%H:%M:%S")


class Tally:
    """Per key: count, sizes, first and last time, and small counters."""

    def __init__(self):
        self.rows = {}

    def add(self, key, t, size, **counters):
        row = self.rows.get(key)
        if row is None:
            row = self.rows[key] = {"count": 0, "min": size, "max": size, "first": t, "last": t}
        row["count"] += 1
        row["min"], row["max"] = min(row["min"], size), max(row["max"], size)
        row["first"], row["last"] = min(row["first"], t), max(row["last"], t)
        for name, value in counters.items():
            c = row.setdefault(name, {})
            c[str(value)] = c.get(str(value), 0) + 1

    def out(self, names):
        return [
            {**dict(zip(names, key)), **row, "first": clock(row["first"]), "last": clock(row["last"])}
            for key, row in sorted(self.rows.items(), key=lambda x: tuple(str(k) for k in x[0]))
        ]


def enum_values(catalog):
    out = {}
    for path in sorted((catalog / "enums").rglob("*.toml")):
        for e in read(path).get("enum", []):
            out[e["name"]] = {v["value"] for v in e["values"]}
    return out


def odd_values(fields, values, enums):
    """(field, number) of the enum fields whose number the catalog's enum does not have."""
    for f in fields:
        v = values.get(f["name"]) if hasattr(values, "get") else None
        if v is None:
            continue
        for one in v if isinstance(v, list) else [v]:
            if "fields" in f:
                yield from odd_values(f["fields"], one, enums)
            elif f.get("enum") in enums and isinstance(one, int) and one not in enums[f["enum"]]:
                yield f["name"], one


def classify(data):
    """What the first bytes of a TCP direction are."""
    if data[:1] == b"\x16" and data[1:2] == b"\x03":
        return "tls"
    if data[:4] in (b"GET ", b"POST", b"HTTP", b"PUT ", b"HEAD"):
        return "http"
    return "other" if data else "no data"


def tcp(path, zone_tcp, catalog, enums):
    subs = {}
    for file in sorted((catalog / "tcp/opcodes").glob("*.toml")):
        for op in read(file)["opcode"]:
            for s in op["sub_opcodes"]:
                subs.setdefault((op["id"], s["direction"]), []).append(s)
    by_name = {(k, s["name"]): s for k, v in subs.items() for s in v}
    tally, odd, zone_ports = Tally(), Tally(), set()
    for _, port, found in zone_tcp.records(path):
        zone_ports.add(port)
        decoder = zone_tcp.Decoder()
        for t, _, s2c, payload in found:
            if not payload:
                continue
            op, direction = payload[0], "s2c" if s2c else "c2s"
            known = subs.get((op, direction), [])
            # The second byte is a sub-opcode only where the catalog says so, or knows nothing.
            has_sub = not known or any("sub_id" in s for s in known)
            sub = payload[1] if has_sub and len(payload) > 1 else None
            name, values = decoder.decode(s2c, payload)
            tally.add((op, sub, direction), t, len(payload), records=name or "NOT DECODED")
            if name:
                for field, number in odd_values(by_name[(op, direction), name].get("fields", []), values, enums):
                    odd.add((op, name, direction, field, number), t, len(payload))
    return tally.out(("op", "sub", "direction")), odd.out(("op", "record", "direction", "field", "value")), zone_ports


def other_tcp(path, zone_udp, zone_ports):
    """TCP connections by server port; the server is the end that answers the SYN."""
    flows = {}
    for _, t, link, raw in zone_udp.packets(path):
        ip = zone_udp.ip_payload(link, raw)
        if ip is None or ip[9] != 6:
            continue
        h, total = (ip[0] & 15) * 4, struct.unpack_from(">H", ip, 2)[0]
        ip = ip[:total] if total else ip
        if len(ip) < h + 20:
            continue
        sport, dport = struct.unpack_from(">HH", ip, h)
        a, b, flags = (ip[12:16], sport), (ip[16:20], dport), ip[h + 13]
        data = ip[h + (ip[h + 12] >> 4) * 4 :]
        key = (a, b) if (a, b) in flows else (b, a)
        if key not in flows:
            if not data and not flags & 2:
                continue
            client = b if flags & 0x12 == 0x12 else a if flags & 2 else (a if sport > dport else b)
            key = (client, b if client == a else a)
            flows[key] = {"t": t, "c2s": 0, "s2c": 0, "kind": "no data"}
        f = flows[key]
        f["s2c" if a == key[1] else "c2s"] += len(data)
        if f["kind"] == "no data" and data:
            f["kind"] = classify(data)
    out = {}
    for (_, (_, port)), f in flows.items():
        if port in zone_ports:
            continue
        row = out.setdefault((port, f["kind"]), {"port": port, "kind": f["kind"], "connections": 0, "c2s_bytes": 0,
                                                 "s2c_bytes": 0, "first": f["t"]})
        row["connections"] += 1
        row["c2s_bytes"] += f["c2s"]
        row["s2c_bytes"] += f["s2c"]
        row["first"] = min(row["first"], f["t"])
    return [{**r, "first": clock(r["first"])} for _, r in sorted(out.items())]


def handle_tables(catalog, build, without_handle=None):
    """Per class the net cache size and {handle: (name, type, bits)}.

    A layer entry without a handle (`absent = true`: the build has no such property, as the 2026-12-04
    layer for six NPC_C fields and NativeObjectBaseActor_C.TurnItemMaxCount) is left out of the table and
    counted per class in `without_handle`; a property tape that sends such a handle is then not read and
    lands in `udp_unread` instead of ending the tally."""
    types = collections.defaultdict(dict)
    for path in sorted((catalog / "udp/classes").glob("*.toml")):
        for c in read(path)["class"]:
            for f in c.get("fields", []):
                types[c["name"]][f["name"]] = types[None][f["name"]] = (f["type"], f.get("bits"))
    out = {}
    for c in read(catalog / "builds" / build / "udp/classes.toml")["class"]:
        own = types[c["name"]]
        fields = c.get("fields", [])
        missing = sum(1 for f in fields if f.get("handle") is None)
        if missing and without_handle is not None:
            without_handle[c["name"]] = without_handle.get(c["name"], 0) + missing
        out[c["name"]] = (c.get("net_field_count"), {
            f["handle"]: (f["name"], *(own.get(f["name"]) or types[None].get(f["name"], ("unresolved:no type", None))))
            for f in fields if f.get("handle") is not None})
    return out


def of_class(name, tables):
    """The catalog class of an object name."""
    return next((c for c in (name, name + "_C", name.rsplit("_", 1)[0] + "_C") if c in tables), None)


def tape(layouts, table, bits, zone_udp):
    """(property names, rest) of a block; the calls behind the properties are the rest."""
    r = zone_udp.Bits(bits.v, bits.n)
    if r.u(1):
        raise zone_udp.Short("checksum bit")
    names = []
    while handle := r.packed():
        if handle not in table:
            raise zone_udp.Short("handle %d" % handle)
        name, kind, width = table[handle]
        if kind.startswith("array:"):  # a replicated array has a form of its own, not that of a parameter
            raise zone_udp.Short("replicated array " + name)
        layouts.value(r, kind, width)
        names.append(name)
    return names, r.take(r.left())


def says_something(params, values):
    """Whether a call proves its layout: with every parameter left at its default only flags were sent."""
    return all(p["type"] == "bool" for p in params) or any(v is not None and v is not False for v in values.values())


def reads_control(message, r, zone_udp):
    """Whether the layout of a control message uses every bit of `r`."""
    ints = {"u8": 8, "u16": 16, "u32": 32, "i32": 32}
    try:
        for p in message.get("params", []):
            if p["type"] in ints:
                r.u(ints[p["type"]])
            elif p["type"] == "fstring":
                r.fstring()
            else:
                return "type not resolved"
    except zone_udp.Short:
        return "does not read"
    return "reads" if r.left() == 0 else "does not read"


def control_messages(session_class, tally, zone_udp, messages):
    """A session that also counts the control channel: the first message of each of its bunches."""

    class Session(session_class):
        def __init__(self, *a):
            super().__init__(*a)
            self.control = {True: zone_udp.Side(), False: zone_udp.Side()}

        def _bunch(self, frame, t, s2c, h, r):
            if h["ch"] == 0 and not h["exports"] and (not h["partial"] or h["initial"]) and r.left() >= 8:
                if not h["reliable"] or self.control[s2c].accept(0, h["seq"]):
                    body = zone_udp.Bits(r.v, r.n)
                    kind = body.u(8)
                    state = reads_control(messages.get(kind, {}), body, zone_udp) if not h["partial"] else "in parts"
                    tally.add((kind, "s2c" if s2c else "c2s"), t, r.left(), layout=state)
            yield from super()._bunch(frame, t, s2c, h, r)

    return Session


def udp(path, zone_udp, layouts_module, catalog, build, enums):
    layouts = layouts_module.Layouts()
    without_handle = {}
    tables = handle_tables(catalog, build, without_handle)
    calls, control, opens, props, unread, odd = (Tally() for _ in range(6))
    index = collections.defaultdict(dict)
    for r in read(catalog / "builds" / build / "udp/rpcs.toml")["rpc"]:
        if "index" in r:
            index[r["class"]][r["index"]] = r["name"]
    messages = {n["id"]: n for n in read(catalog / "udp/nmt.toml")["nmt"]}
    zone_udp.Session = control_messages(zone_udp.Session, control, zone_udp, messages)

    def section(e, bits, cls, known):
        count = tables[known][0] if known else None
        if bits.n == 0:
            return
        if not count:
            unread.add((cls, "calls: no net_field_count"), e["t"], bits.n)
            return
        try:
            found = layouts_module.read_fields(bits, count)
        except zone_udp.Short:
            unread.add((cls, "calls: the section does not split"), e["t"], bits.n)
            return
        owner = known if known in index else SHARES.get(known, known)
        direction = "s2c" if e["s2c"] else "c2s"
        for i, payload in found:
            name, state = index[owner].get(i), "no name"
            if name:
                try:
                    values, state = layouts.params(owner, name, payload), "reads"
                    params = layouts.rpcs[owner, name].get("params", [])
                    if not says_something(params, values):
                        state = "reads, nothing sent"
                    for p in params:
                        v, kind = values.get(p["name"]), p["type"]
                        if kind.startswith("enum:") and v is not None and v not in enums.get(kind[5:], {v}):
                            odd.add((owner, name, direction, p["name"], v), e["t"], payload.n)
                except layouts_module.Unresolved:
                    state = "type not resolved"
                except (zone_udp.Short, KeyError):
                    state = "does not read"
            more = {"payloads": format(payload.v, "0%db" % payload.n) if payload.n else "empty"} \
                if not name and payload.n <= BIT_PATTERNS_UP_TO else {}
            calls.add((owner, i, name, direction), e["t"], payload.n, layout=state, **more)

    for _, _, e in zone_udp.walk(path):
        if e["kind"] == "open":
            name = zone_udp.class_name(e["archetype"])
            opens.add((name, of_class(name, tables)), e["t"], 0)
        elif e["kind"] in ("props", "fields"):
            known, bits = of_class(e["cls"], tables), e["bits"]
            if e["kind"] == "props":
                if bits.n == 0:
                    continue
                if not known or not tables[known][1]:
                    unread.add((e["cls"], "properties: no handle table"), e["t"], bits.n)
                    continue
                try:
                    names, bits = tape(layouts, tables[known][1], bits, zone_udp)
                except (zone_udp.Short, layouts_module.Unresolved) as error:
                    unread.add((e["cls"], "properties: %s" % error), e["t"], bits.n)
                    continue
                for name in names:
                    props.add((known, name), e["t"], 0)
            section(e, bits, e["cls"], known)
    return {
        "udp_calls": calls.out(("class", "index", "name", "direction")),
        "udp_odd_enums": odd.out(("class", "name", "direction", "param", "value")),
        "udp_control": control.out(("id", "direction")),
        "udp_opens": opens.out(("name", "class")),
        "udp_properties": props.out(("class", "name")),
        "udp_unread": unread.out(("class", "why")),
        "udp_layer_fields_without_handle": [{"class": c, "count": n} for c, n in sorted(without_handle.items())],
    }


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("recording", type=Path, nargs="+", help="one recording; several files of it in their order")
    p.add_argument("tally", type=Path)
    p.add_argument("--readers", type=Path, default=HERE.parent / "drop-tables")
    p.add_argument("--catalog", type=Path, default=HERE.parents[1] / "catalog")
    p.add_argument("--build", default="2026-12-17", help="the build layer of the recorded client")
    a = p.parse_args()
    need(a.readers / "zone_tcp.py", "the recording readers; name their folder with --readers")
    need(a.catalog / "builds" / a.build / "udp/rpcs.toml", "the build layer of the recorded client; name a catalog with it with --catalog")
    for recording in a.recording:
        need(recording, "a file of the recording")
    sys.path.insert(0, str(a.readers.resolve()))
    import layouts
    import recordings
    import zone_tcp
    import zone_udp

    recordings.quiet()
    catalog = a.catalog.resolve()
    layouts.ROOT = zone_tcp.ROOT = catalog.parent
    enums = enum_values(catalog)
    out = {"recording": a.recording[0].name, "build": a.build}
    out["tcp"], out["tcp_odd_enums"], ports = tcp(a.recording, zone_tcp, catalog, enums)
    out["other_tcp"] = other_tcp(a.recording, zone_udp, ports)
    out.update(udp(a.recording, zone_udp, layouts, catalog, a.build, enums))
    out["peak_mb"] = recordings.peak_mb()
    a.tally.write_text(json.dumps(out, indent=1), "utf8", newline="\n")


if __name__ == "__main__":
    main()

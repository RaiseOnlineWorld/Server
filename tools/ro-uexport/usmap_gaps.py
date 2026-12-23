"""Makes a corrected type list (.usmap) for a client build that has none of its own yet.

    python usmap_gaps.py <old.usmap> <gaps.toml> <new.usmap>

Cooked packages store native properties by position. When a patch adds properties to a native class, an older usmap
reads everything behind them as something else, mostly without an error. The gap file names the class, the position and
the number of slots that were added. This tool moves the later properties of the class behind the gap. The added slots
stay without a name and a type: a package that uses one then fails to read instead of giving an invented value. Where
packages do store an added slot, `read_as` gives its type, so that the reader gets past its bytes; its name then says
that the meaning is not known, and nothing may map it.

The result is a stopgap until the new client can be dumped; its SHA-256 differs, so every export says which one it used.
Refused: a usmap other than the one the gap file was made for, and a gap whose neighbours are not as written there.
"""

import hashlib
import struct
import sys
import tomllib
from pathlib import Path

ARRAY, STRUCT, MAP, SET, ENUM, OPTIONAL = 8, 9, 24, 25, 26, 28
# The type numbers of the usmap format that `read_as` may name, outer type first.
TYPES = {"byte": 0, "bool": 1, "int": 2, "float": 3, "object": 4, "name": 5, "text": 7, "array": 8, "string": 10}
NAMES_AT = 16


class Reader:
    def __init__(self, data, at):
        self.data, self.at = data, at

    def read(self, form):
        value = struct.unpack_from("<" + form, self.data, self.at)[0]
        self.at += struct.calcsize("<" + form)
        return value

    def skip_type(self):
        kind = self.read("B")
        if kind == ENUM:
            self.skip_type()
            self.read("I")
        elif kind == STRUCT:
            self.read("I")
        elif kind in (ARRAY, SET, OPTIONAL):
            self.skip_type()
        elif kind == MAP:
            self.skip_type()
            self.skip_type()


def structs(data):
    """{class: (offset of its slot count, slot count, [(offset of the position, position, property name)])}"""
    if data[:2] != b"\xc4\x30" or data[2] != 4 or data[3:7] != bytes(4) or data[7] != 0:
        raise SystemExit("only an uncompressed usmap of version 4 without a version block is read")
    r = Reader(data, NAMES_AT)
    names = []
    for _ in range(r.read("I")):
        size = r.read("H")
        names.append(data[r.at : r.at + size].decode("utf-8"))
        r.at += size
    for _ in range(r.read("I")):
        r.read("I")
        members = r.read("H")
        r.at += members * 12
    out = {}
    for _ in range(r.read("I")):
        name, _super, at, count, stored = names[r.read("I")], r.read("I"), r.at, r.read("H"), r.read("H")
        properties = []
        for _ in range(stored):
            where, position, _ = r.at, r.read("H"), r.read("B")
            properties.append((where, position, names[r.read("I")]))
            r.skip_type()
        out[name] = (at, count, properties)
    if r.at != len(data):
        raise SystemExit("%d bytes left after the last struct" % (len(data) - r.at))
    return out


def widen(data, gaps):
    """`gaps`: [{class, position, slots, before, after}]; `position` is the old one of the first moved property."""
    out = bytearray(data)
    for gap in sorted(gaps, key=lambda g: -g["position"]):  # from the back, so that every position is an old one
        at, count, properties = structs(bytes(out))[gap["class"]]
        by_position = {p: n for _, p, n in properties}
        before, after = by_position.get(gap["position"] - 1, ""), by_position.get(gap["position"], "")
        if (before, after) != (gap["before"], gap["after"]) or gap["slots"] < 1:
            raise SystemExit("%s: the gap is written between %r and %r, the usmap has %r and %r"
                             % (gap["class"], gap["before"], gap["after"], before, after))
        struct.pack_into("<H", out, at, count + gap["slots"])
        for where, position, _ in properties:
            if position >= gap["position"]:
                struct.pack_into("<H", out, where, position + gap["slots"])
        if "read_as" in gap:
            if gap["slots"] != 1:
                raise SystemExit("%s: a slot with read_as is a gap of its own" % gap["class"])
            out = bytearray(name_slot(bytes(out), gap))
    return bytes(out)


def name_slot(data, gap):
    """Gives the one added slot a type and a name that says its meaning is not known."""
    at, _, properties = structs(data)[gap["class"]]
    r = Reader(data, NAMES_AT)
    names = r.read("I")
    for _ in range(names):
        size = r.read("H")
        r.at += size
    label = ("slot %d added by the patch, meaning not known" % gap["position"]).encode()
    entry = struct.pack("<HBI", gap["position"], 1, names) + bytes(TYPES[t] for t in gap["read_as"].split())
    first = at + 4  # behind the two counts of the class
    out = bytearray(data[: r.at] + struct.pack("<H", len(label)) + label + data[r.at : first] + entry + data[first:])
    struct.pack_into("<I", out, NAMES_AT, names + 1)
    struct.pack_into("<H", out, at + 2 + len(label) + 2, len(properties) + 1)
    struct.pack_into("<II", out, 8, len(out) - NAMES_AT, len(out) - NAMES_AT)
    return bytes(out)


def main():
    source, gap_file, target = map(Path, sys.argv[1:4])
    data, spec = source.read_bytes(), tomllib.loads(gap_file.read_text(encoding="utf-8"))
    if hashlib.sha256(data).hexdigest() != spec["usmap_sha256"]:
        raise SystemExit("%s is not the usmap this gap file was made for" % source)
    out = widen(data, spec["gap"])
    target.write_bytes(out)
    print(hashlib.sha256(out).hexdigest(), target)


if __name__ == "__main__":
    main()

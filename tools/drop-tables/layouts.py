"""Parameter layouts from the catalog, read strictly: every bit must be used.

An RPC's parameters are `FRepLayout::SendPropertiesForRPC`: a bool is its bit; any other parameter
is a send bit and, when set, the value. The engine sends a parameter only when it is not the
default, so a sent zero is refused too: with a wrong function for an index a payload then fails
instead of giving a number (there is no tolerance anywhere in this file). Texts are masked as they are read
(masking.py).
"""

import struct
import tomllib
from pathlib import Path

from masking import mask
from zone_udp import Bits, Short, packed_vector, read_ref

ROOT = Path(__file__).resolve().parents[2]
INTS = {"u8": 8, "u16": 16, "u32": 32, "u64": 64}
SIGNED = {"i8": 8, "i16": 16, "i32": 32, "i64": 64}


class Unresolved(Exception):
    """The catalog gives no layout for a type."""


def load(relative):
    with open(ROOT / relative, "rb") as f:
        return tomllib.load(f)


class Layouts:
    def __init__(self):
        self.structs = {s["name"]: s["fields"] for s in load("catalog/udp/structs.toml")["struct"]}
        self.rpcs = {}
        for path in sorted((ROOT / "catalog/udp/rpcs").glob("*.toml")):
            for rpc in load(path.relative_to(ROOT)).get("rpc", []):
                self.rpcs[rpc["class"], rpc["name"]] = rpc

    def value(self, r, kind, bits=None, name=""):
        if kind.startswith("array:"):
            return [self.value(r, kind[6:], None, name) for _ in range(r.u(16))]
        if kind.startswith("struct:"):
            fields = self.structs.get(kind[7:])
            if fields is None:
                raise Unresolved(kind)
            return {f["name"]: self.value(r, f["type"], f.get("bits"), f["name"]) for f in fields}
        if kind.startswith("enum:"):
            if bits is None:
                raise Unresolved(kind + " without a width")
            return r.u(bits)
        if kind in INTS:
            return r.u(bits or INTS[kind])
        if kind in SIGNED:
            n = SIGNED[kind]
            v = r.u(n)
            return v - (1 << n) if v >> (n - 1) else v
        if kind == "bool":
            return bool(r.u(1))
        if kind == "f32":
            return struct.unpack("<f", r.u(32).to_bytes(4, "little"))[0]
        if kind == "f64":
            return struct.unpack("<d", r.u(64).to_bytes(8, "little"))[0]
        if kind == "fstring":
            return mask(name, r.fstring())
        if kind == "fname":
            text = r.name()
            return mask(name, text)
        if kind == "object":
            guid, path = read_ref(r)
            return path if path is not None else guid
        if kind == "vector":
            return list(struct.unpack("<3d", r.u(192).to_bytes(24, "little")))
        if kind == "vector_q10":
            return packed_vector(r, 10)
        if kind == "vector_q100":
            return packed_vector(r, 100)
        if kind == "date_time":
            return r.u(64)
        raise Unresolved(kind)

    def params(self, cls, name, bits):
        """The parameters of a call, or Short when a single bit does not fit."""
        r = Bits(bits.v, bits.n)
        out = {}
        for p in self.rpcs[cls, name].get("params", []):
            kind = p["type"]
            if kind == "ftext_empty":
                if r.u(1):
                    raise Short("a sent text")
                out[p["name"]] = ""
            elif kind == "bool":
                out[p["name"]] = bool(r.u(1))
            elif not r.u(1):
                out[p["name"]] = None
            else:
                v = self.value(r, kind, p.get("bits"), p["name"])
                if v in (0, "", []) or (not isinstance(v, (int, float)) and len(v) == 0):
                    raise Short("a sent default value")
                out[p["name"]] = v
        if r.left():
            raise Short("%d bits left over" % r.left())
        return out


def read_fields(bits, count):
    """The (index, payload) fields of a section, for a class net cache of `count` fields."""
    r = Bits(bits.v, bits.n)
    out = []
    while r.left() > 0:
        index = r.wrapped(count + 1)
        if index >= count:
            raise Short("field index")
        out.append((index, r.take(r.packed())))
    return out

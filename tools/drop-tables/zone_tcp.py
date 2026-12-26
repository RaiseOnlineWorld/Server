"""Reads the zone TCP streams of a recording with the record layouts of catalog/tcp.

Framing, cipher and nonce frame are the catalog's facts (`tcp.frame.*`, `tcp.cipher.*`,
`tcp.zlib.*`), as in crates/ro-net-tcp. The nonce of a connection comes from the connection's own
nonce frame; it is kept in memory only, never printed or written (R-SEC-1, K125).

Every text and byte field is masked as it is read (masking.py): a script sees its length only.

A record is decoded strictly: a layout that leaves bytes over, or needs more, does not count as
decoded. `Decoder.tally` says per record how many fit, so a build with other layouts shows.
"""

import collections
import hashlib
import re
import struct
import zlib

from layouts import ROOT, load
from masking import mask
from zone_udp import ip_payload, packets

SIZES = {"u8": "<B", "u16": "<H", "u32": "<I", "u64": "<Q", "i32": "<i", "i64": "<q", "f32": "<f", "f64": "<d"}


class Bad(Exception):
    """The bytes do not have the layout."""


def facts():
    return {f["key"]: f["value"] for f in load("catalog/tcp/facts.toml")["fact"]}


class Cipher:
    def __init__(self, f, key, nonce):
        self.table = [key[i % len(key)] ^ nonce[i % len(nonce)] for i in range(f["tcp.cipher.table_len"])]
        self.f = f

    def apply(self, data):
        seed, mul = self.f["tcp.cipher.mixer_seed"], self.f["tcp.cipher.mixer_multiplier"]
        length = len(data) * self.f["tcp.cipher.length_multiplier"] & 0xFF
        out = bytearray(data)
        for i in range(len(out)):
            out[i] ^= self.table[i % len(self.table)] ^ (seed >> 8 & 0xFF) ^ length
            seed = seed * mul & 0xFFFFFFFF
        return bytes(out)


def reassemble(segments):
    """The bytes of one direction as pieces (bytes, [(end offset, frame, time)]).

    A new piece starts where the recording misses bytes. A byte counts as received with the last
    segment needed to read up to it.
    """
    pieces, placed, near = [], [], None
    for seq, syn, frame, t, data in segments:
        near = seq if near is None else near + ((seq - near + (1 << 31)) & 0xFFFFFFFF) - (1 << 31)
        if data and not syn:
            placed.append((near, frame, t, data))
    placed.sort(key=lambda p: (p[0], p[1]))
    want, latest = None, (0, 0.0)
    for seq, frame, t, data in placed:
        if want is None or seq > want:
            pieces.append((bytearray(), []))
            want, latest = seq, (0, 0.0)
        new = data[want - seq :]
        latest = max(latest, (frame, t))
        if new:
            pieces[-1][0].extend(new)
            pieces[-1][1].append((len(pieces[-1][0]), *latest))
            want += len(new)
    return [(bytes(out), marks) for out, marks in pieces]


def connections(path):
    """Per (client, server) the two directions; the server is the end that sends the nonce frame."""
    flows = collections.defaultdict(list)
    for frame, t, link, raw in packets(path):
        ip = ip_payload(link, raw)
        if ip is None or ip[9] != 6:
            continue
        h, total = (ip[0] & 15) * 4, struct.unpack_from(">H", ip, 2)[0]
        if total and total < len(ip):
            ip = ip[:total]
        if len(ip) < h + 20:
            continue
        sport, dport, seq = struct.unpack_from(">HHI", ip, h)
        data = ip[h + (ip[h + 12] >> 4) * 4 :]
        flows[(ip[12:16], sport), (ip[16:20], dport)].append((seq, bool(ip[h + 13] & 2), frame, t, data))
    return flows


def frame_end(f, stream, pos):
    """The end of the frame that starts at `pos`, or None if no whole frame starts there."""
    stx, etx = struct.pack(">H", f["tcp.frame.stx"]), struct.pack(">H", f["tcp.frame.etx"])
    if pos + 7 > len(stream) or stream[pos : pos + 2] != stx:
        return None
    end = pos + 7 + struct.unpack_from("<H", stream, pos + 2)[0]
    return end if end <= len(stream) and stream[end - 2 : end] == etx else None


def frames(f, pieces):
    """(payload, is cipher frame, capture frame, time) until the bytes stop being frames.

    After a hole in the recording the reading goes on at the first place where three whole frames
    follow each other. That is safe: the cipher starts anew in every frame.
    """
    for number, (stream, marks) in enumerate(pieces):
        pos, m = 0, 0
        if number:
            stx = struct.pack(">H", f["tcp.frame.stx"])
            pos = stream.find(stx)
            while pos >= 0:
                end, whole = pos, 0
                while whole < 3 and end is not None:
                    end, whole = frame_end(f, stream, end), whole + 1
                if end is not None:
                    break
                pos = stream.find(stx, pos + 1)
            if pos < 0:
                continue
        while (end := frame_end(f, stream, pos)) is not None:
            while marks[m][0] < end:
                m += 1
            yield stream[pos + 4 : end - 3], stream[end - 3] == f["tcp.frame.type_cipher"], marks[m][1], marks[m][2]
            pos = end


def records(path):
    """Yields (stream number, server port, [(time, frame, s2c, payload)]) per zone connection."""
    f = facts()
    key = hashlib.md5(f["tcp.cipher.key_md5_input"].encode()).hexdigest().encode()
    flows, number = connections(path), 0
    for (src, dst), segments in list(flows.items()):
        all_frames = list(frames(f, reassemble(segments)))
        if not all_frames or not all_frames[0][0] or all_frames[0][0][0] != f["tcp.cipher.nonce_opcode"]:
            continue
        body = Cipher(f, f["tcp.cipher.nonce_frame_key"].encode(), f["tcp.cipher.nonce_frame_nonce"].encode()).apply(
            all_frames[0][0][1:])
        if len(body) != 12 or body[0] != f["tcp.cipher.nonce_frame_inner_opcode"]:
            continue
        cipher, start = Cipher(f, key, body[4:12]), all_frames[0][2]
        back = reassemble(flows.get((dst, src), []))
        out = []
        for s2c, found in ((True, all_frames[1:]), (False, frames(f, back))):
            for payload, ciphered, frame, t in found:
                if ciphered and (s2c or frame > start):
                    payload = cipher.apply(payload)
                if payload[:1] == bytes([f["tcp.zlib.opcode"]]) and len(payload) > 3:
                    try:
                        payload = zlib.decompress(payload[3:])
                    except zlib.error:
                        pass
                out.append((t, frame, s2c, payload))
        out.sort(key=lambda r: (r[1], not r[2]))
        yield number, src[1], out
        number += 1


class Decoder:
    def __init__(self):
        self.subs = collections.defaultdict(list)
        for path in sorted((ROOT / "catalog/tcp/opcodes").glob("*.toml")):
            for op in load(path.relative_to(ROOT))["opcode"]:
                for sub in op["sub_opcodes"]:
                    self.subs[op["id"], sub["direction"]].append(sub)
        self.tally = collections.defaultdict(collections.Counter)
        self.spans = None  # a list here collects (field, offset, size) of every number read

    def decode(self, s2c, payload):
        """(record name, fields) or (None, None); a record two layouts read is None too."""
        op, direction = payload[0], "s2c" if s2c else "c2s"
        hits = []
        for sub in self.subs.get((op, direction), []):
            at = 1
            if "sub_id" in sub:
                if len(payload) < 2 or payload[1] != sub["sub_id"]:
                    continue
                at = 2
            when = sub.get("when")
            try:
                if when and not self.holds(when, self.first_fields(sub, payload, at)):
                    continue
                values, at = self.fields(sub.get("fields", []), payload, at, {})
                if at == len(payload):
                    hits.append((sub["name"], values))
            except (Bad, struct.error, KeyError):
                pass
        code = "%s 0x%02x" % (direction, op)
        self.tally[code][hits[0][0] if len(hits) == 1 else "NOT DECODED (sub 0x%02x, %d layouts fit)" % (
            payload[1] if len(payload) > 1 else 0, len(hits))] += 1
        return hits[0] if len(hits) == 1 else (None, None)

    def first_fields(self, sub, payload, at):
        """The leading fixed fields a `when` names (it is about the record's own first field)."""
        head = []
        for f in sub.get("fields", []):
            if f["type"] not in SIZES and f["type"] != "bool8" or "cond" in f:
                break
            head.append({k: x for k, x in f.items() if k not in ("const", "const_policy")})
        return self.fields(head, payload, at, {})[0]

    def fields(self, fields, data, at, outer):
        v = collections.ChainMap({}, outer)  # a nested condition may name an outer field
        for f in fields:
            if "cond" in f and not self.holds(f["cond"], v):
                continue
            kind = f["type"]
            n = self.length(f.get("len"), v)
            if n == "prefix":
                n = struct.unpack_from("<H", data, at)[0]
                at += 2
            if n == "rest":
                n = len(data) - at
            if kind in SIZES:
                value = struct.unpack_from(SIZES[kind], data, at)[0]
                if self.spans is not None:
                    self.spans.append((f["name"], at, struct.calcsize(SIZES[kind])))
                at += struct.calcsize(SIZES[kind])
                if f.get("const_policy") == "reject" and "const" in f and value != f["const"]:
                    raise Bad(f["name"])
            elif kind == "bool8":
                value = data[at] if at < len(data) else 2
                if value > 1:
                    raise Bad(f["name"])
                at += 1
            elif kind in ("string", "bytes"):
                if n is None or at + n > len(data):
                    raise Bad(f["name"])
                value = mask(f["name"], data[at : at + n])
                at += n
            elif kind.startswith("array:") and "fields" in f:
                value = []
                for _ in range(n if n is not None else -1):
                    one, at = self.fields(f["fields"], data, at, v)
                    value.append(one)
                if n is None:
                    raise Bad("array without a length")
            elif kind.startswith("struct:") and "fields" in f:
                begin = at
                value, at = self.fields(f["fields"], data, at, v)
                if n is not None and at - begin != n:
                    raise Bad(f["name"])
            else:
                raise Bad("type " + kind)
            v[f["name"]] = value
        return v, at

    @staticmethod
    def length(spec, v):
        if spec is None:
            return None
        if spec == "rest":
            return "rest"
        if "fixed" in spec:
            return spec["fixed"]
        if "field" in spec:
            return v[spec["field"]]
        return "prefix"

    @staticmethod
    def holds(cond, v):
        for part in cond.split("&&"):
            m = re.fullmatch(r"\s*(\w+)\s*(&|==|!=)\s*(0x[0-9a-fA-F]+|\d+)\s*", part)
            if not m:
                raise Bad("condition " + cond)
            left, right = v[m[1]], int(m[3], 0)
            if not {"&": left & right, "==": left == right, "!=": left != right}[m[2]]:
                return False
        return True


def main():
    import sys

    for number, port, found in records(sys.argv[1]):
        decoder = Decoder()
        for _, _, s2c, payload in found:
            if payload:
                decoder.decode(s2c, payload)
        print("stream %d: port %d, %d records" % (number, port, len(found)))
        for code, names in sorted(decoder.tally.items()):
            print("  %s: %s" % (code, ", ".join("%s %d" % x for x in names.most_common())))


if __name__ == "__main__":
    main()

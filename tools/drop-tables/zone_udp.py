"""Reads the zone UDP sessions of a capture down to the fields (RPC calls) and property tapes.

The grammar is the one of `tools/ro-pcap` (`udp/walk.rs`, `zone_walk.rs`) and of `crates/ro-net-ue`
(UE 5.8.2): datagram -> bunches -> reassembled channel content -> content blocks -> fields. Nothing
here knows a client build: a content block's field section is handed out raw, because the width of
a field index depends on the size of the class net cache, which changes with the build.

Zone UDP is not encrypted. The output holds identities of players (names, ids) in raw bits: keep it
in memory or in a scratch folder, never in the repository (K125).
"""

import hashlib
import re
import struct
from pathlib import Path

NETWORK_VERSION = 0xF30096DD  # catalog/builds/2026-12-04: NETWORK_VERSION; 2026-12-17 sends the same
NMT_WELCOME = 1
MAX_CHSEQUENCE = 1024
LASTING = ("ModularPlayerCharacter_C", "MMOPlayerController_C")
CLOSE_REASONS = ["Destroyed", "Dormancy", "LevelUnloaded", "Relevancy", "TearOff", "Migrated"]


class Short(Exception):
    """A read past the end, or a form the engine never writes."""


class Bits:
    """LSB-first bit reader over an int."""

    __slots__ = ("v", "n", "p")

    def __init__(self, value, n):
        self.v, self.n, self.p = value, n, 0

    @classmethod
    def of(cls, data):
        return cls(int.from_bytes(data, "little"), len(data) * 8)

    def left(self):
        return self.n - self.p

    def u(self, n):
        if self.p + n > self.n:
            raise Short("wanted %d bits, %d left" % (n, self.n - self.p))
        r = (self.v >> self.p) & ((1 << n) - 1)
        self.p += n
        return r

    def take(self, n):
        return Bits(self.u(n), n)

    def i32(self):
        r = self.u(32)
        return r - (1 << 32) if r >> 31 else r

    def wrapped(self, maximum):
        """`ReadIntWrapped` / `SerializeInt`."""
        value, mask = 0, 1
        while value + mask < maximum:
            if self.u(1):
                value += mask
            mask <<= 1
        return value

    def packed(self):
        value = 0
        for i in range(10):
            byte = self.u(8)
            value |= (byte >> 1) << (7 * i)
            if not byte & 1:
                if i and byte == 0:
                    raise Short("packed integer with superfluous bytes")
                return value
        raise Short("packed integer too long")

    def fstring(self, limit=65536):
        n = self.i32()
        chars = abs(n)
        if chars > limit:
            raise Short("string of %d characters" % chars)
        if n >= 0:
            raw = self.u(8 * chars).to_bytes(chars, "little")
            if chars and raw[-1] != 0:
                raise Short("string without its terminator")
            return raw[:-1].decode("latin1")
        raw = self.u(16 * chars).to_bytes(2 * chars, "little")
        if raw[-2:] != b"\0\0":
            raise Short("string without its terminator")
        try:
            return raw[:-2].decode("utf-16-le")
        except UnicodeDecodeError as error:
            raise Short("string is not UTF-16") from error

    def name(self):
        if self.u(1):
            return self.packed()
        text = self.fstring()
        self.u(32)
        return text


def read_ref(r, depth=0):
    """`UPackageMapClient::SerializeObject` outside an export bunch: (NetGUID, path name)."""
    guid = r.packed()
    if guid != 1:
        return guid, None
    if depth > 16:
        raise Short("outer chain too deep")
    flags = r.u(8)
    name = None
    if flags & 1:
        read_ref(r, depth + 1)
        name = r.fstring()
        if flags & 4:
            r.u(32)
    return guid, name


GAP = "gap"  # stands in for the bytes of a frame where one file of a joined recording ends


def follows(first, second):
    """Whether dumpcap went on writing in `second` when `first` was full: the next number of one ring. A
    recording that was started again begins at 00001, so between two such files traffic is missing."""
    a, b = (re.fullmatch(r"(.+)_(\d{5})_\d{14}\.pcap(?:ng)?", Path(p).name) for p in (first, second))
    return bool(a and b and a[1] == b[1] and int(b[2]) == int(a[2]) + 1)


def packets(path):
    """(frame, seconds since the epoch, link type, bytes) of a recording, streamed.

    `path` is a pcapng or classic pcap file, or a list of files that were recorded one after another:
    between two files comes one row (frame, time of the last frame, None, GAP), except where the second
    is the next file of the same ring.
    A file that is still being written ends inside a block: the walk stops there.
    """
    if isinstance(path, (list, tuple)):
        base = t = 0
        for i, part in enumerate(path):
            if i and not follows(path[i - 1], part):
                yield base, t, None, GAP
            last = 0
            for last, t, link, raw in packets(part):
                yield base + last, t, link, raw
            base += last
        return
    with open(path, "rb", buffering=1 << 20) as f:
        head = f.read(4)
        f.seek(0)
        if head in (b"\xd4\xc3\xb2\xa1", b"\x4d\x3c\xb2\xa1"):
            yield from _pcap(f, 1e-6 if head[:1] == b"\xd4" else 1e-9)
        else:
            yield from _pcapng(f)


def _pcap(f, scale):
    head = f.read(24)
    if len(head) < 24:
        return
    link, frame = struct.unpack_from("<I", head, 20)[0], 0
    while len(head := f.read(16)) == 16:
        sec, sub, cap, _ = struct.unpack("<IIII", head)
        data = f.read(cap)
        if len(data) < cap:
            return
        frame += 1
        yield frame, sec + sub * scale, link, data


def _pcapng(f):
    frame, interfaces = 0, []
    while len(head := f.read(8)) == 8:
        kind, size = struct.unpack("<II", head)
        if size < 12:
            return
        body = f.read(size - 8)
        if len(body) < size - 8:
            return
        if kind == 0x0A0D0D0A:
            if body[:4] != b"\x4d\x3c\x2b\x1a":
                raise ValueError("not a little-endian pcapng file")
            interfaces = []
        elif kind == 1:
            link = struct.unpack_from("<H", body, 0)[0]
            scale, at = 1e-6, 8
            while at + 4 <= len(body) - 4:
                code, length = struct.unpack_from("<HH", body, at)
                if code == 0:
                    break
                if code == 9 and length == 1:
                    res = body[at + 4]
                    scale = 2.0 ** -(res & 127) if res & 128 else 10.0**-res
                at += 4 + (length + 3) // 4 * 4
            interfaces.append((link, scale))
        elif kind == 6:
            iface, high, low, cap, _ = struct.unpack_from("<IIIII", body, 0)
            frame += 1
            link, scale = interfaces[iface]
            yield frame, ((high << 32) | low) * scale, link, body[20 : 20 + cap]


def ip_payload(link, raw):
    """The IPv4 packet of a frame, or None."""
    if link == 1:
        if raw[12:14] != b"\x08\x00":
            return None
        ip = raw[14:]
    elif link == 0:  # NULL/loopback
        ip = raw[4:]
    elif link in (101, 12, 14):
        ip = raw
    else:
        return None
    return ip if len(ip) >= 20 and ip[0] >> 4 == 4 else None


def udp_datagrams(path):
    """(frame, time, (src, sport), (dst, dport), payload) of the whole IPv4 UDP datagrams.

    Between the files of a joined recording: (frame, time, None, None, GAP)."""
    for frame, t, link, raw in packets(path):
        if raw is GAP:
            yield frame, t, None, None, GAP
            continue
        ip = ip_payload(link, raw)
        if ip is None or ip[9] != 17:
            continue
        if struct.unpack_from(">H", ip, 6)[0] & 0x3FFF:  # a fragment
            continue
        h = (ip[0] & 15) * 4
        if len(ip) < h + 8:
            continue
        sport, dport, length = struct.unpack_from(">HHH", ip, h)
        if length < 8 or len(ip) < h + length:
            continue
        yield frame, t, (ip[12:16], sport), (ip[16:20], dport), ip[h + 8 : h + length]


def parse_datagram(data, s2c):
    """The bunches of a zone datagram [(header dict, Bits)], or ("handshake", type, version)."""
    if not data or data[-1] == 0:
        raise Short("datagram without termination bit")
    r = Bits.of(data)
    r.n = (len(data) - 1) * 8 + data[-1].bit_length() - 1  # the first termination bit
    r.u(5)
    if r.u(1):
        r.u(1)
        r.u(16)
        kind = r.u(8)
        r.u(8)
        return "handshake", kind, r.u(32)
    if (r.v >> (r.n - 1)) & 1:
        r.n -= 1  # the second termination bit; a full client packet can come without it (2026-12-12)
    words = r.u(4)
    if 8 <= words <= 14:
        raise Short("history word count")
    r.u(28)
    r.u(32 * (words + 1 if words < 8 else 0))
    r.u(16)
    if r.u(1):
        r.wrapped(1024)
        if r.u(1) and s2c:
            r.u(8)
    out = []
    while r.left() > 0:
        h = {"open": 0, "close": 0, "reason": None, "seq": None, "initial": 0, "final": 0}
        if r.u(1):
            h["open"], h["close"] = r.u(1), r.u(1)
            if h["close"]:
                reason = r.wrapped(15)
                if reason >= len(CLOSE_REASONS):
                    raise Short("close reason")
                h["reason"] = CLOSE_REASONS[reason]
        r.u(1)
        h["reliable"] = r.u(1)
        h["ch"] = r.packed()
        h["exports"], h["mapped"], h["partial"] = r.u(1), r.u(1), r.u(1)
        if h["reliable"]:
            h["seq"] = r.wrapped(MAX_CHSEQUENCE)
        if h["partial"]:
            h["initial"] = r.u(1)
            r.u(1)
            h["final"] = r.u(1)
        if h["open"] or h["reliable"]:
            r.name()
        out.append((h, r.take(r.wrapped(8192))))
    return out


class Side:
    """The reassembly state of one direction."""

    def __init__(self):
        self.highest, self.taken, self.partial = {}, set(), {}

    def accept(self, ch, wire):
        last = self.highest.get(ch)
        full = wire if last is None else last + ((wire - last + 512) % 1024) - 512
        if (ch, full) in self.taken:
            return False
        self.taken.add((ch, full))
        self.highest[ch] = max(self.highest.get(ch, full), full)
        return True


class Session:
    """One zone connection. `events()` yields dicts in capture order:

    open:  ch, guid, archetype, static, location    close: ch, guid, archetype, reason
    props: ch, cls, own_actor, open, bits            fields: ch, cls, bits (raw field section)
    """

    def __init__(self, client, server):
        self.client, self.server = client, server
        self.names, self.outers = {}, {}
        self.actors = {}
        self.side = {True: Side(), False: Side()}
        self.problems = {}
        self.datagrams = 0
        self.first = self.last = None
        self.map = None  # the level of the control channel's Welcome
        self.seen = set()
        self.wanted, self.skipped = True, 0

    def gap(self, frame, t):
        """Traffic is missing here. Sequence numbers and half messages from before mean nothing any
        more, and a channel may belong to another actor by now: only the player's own pawn and
        controller stay, they live as long as the session."""
        self.side = {True: Side(), False: Side()}
        self.actors = {ch: a for ch, a in self.actors.items() if class_name(a["archetype"]) in LASTING}
        return {"kind": GAP, "cls": GAP, "frame": frame, "t": t}

    def problem(self, what):
        self.problems[what] = self.problems.get(what, 0) + 1

    def _export(self, r, depth=0):
        guid = r.packed()
        if guid == 0:
            return 0
        if depth > 16:
            raise Short("outer chain too deep")
        flags = r.u(8)
        if flags & 1:
            outer = self._export(r, depth + 1)
            name = r.fstring()
            self.names[guid] = name
            self.outers[guid] = outer
            if flags & 4:
                r.u(32)
        return guid

    def datagram(self, frame, t, s2c, data):
        key = hashlib.blake2b(data, digest_size=8, key=b"s2c" if s2c else b"c2s").digest()
        if key in self.seen:  # the same datagram on a second capture interface
            return
        self.seen.add(key)
        self.datagrams += 1
        self.last = t
        self.first = self.first or t
        try:
            bunches = parse_datagram(data, s2c)
        except Short as error:
            self.problem("datagram: %s" % error)
            return
        if isinstance(bunches, tuple):
            return
        for h, r in bunches:
            yield from self._bunch(frame, t, s2c, h, r)

    def _bunch(self, frame, t, s2c, h, r):
        side, ch = self.side[s2c], h["ch"]
        if h["reliable"] and not side.accept(ch, h["seq"]):
            return
        try:
            if h["exports"]:
                if r.u(1):
                    raise Short("rep layout export")
                for _ in range(r.u(32)):
                    self._export(r)
        except Short:
            self.problem("exports")
            return
        rest = r.take(r.left())
        if h["open"] and h["close"] and not h["partial"] and ch:
            return  # destruction info
        whole = None
        if h["partial"]:
            if h["initial"]:
                side.partial[ch] = [rest.v, rest.n, h["open"], h["mapped"], frame]
            elif ch in side.partial:
                p = side.partial[ch]
                p[0] |= rest.v << p[1]
                p[1] += rest.n
                p[2] |= h["open"]
                p[3] |= h["mapped"]
            else:
                self.problem("partial without its start")
            if h["final"]:
                whole = side.partial.pop(ch, None)
        else:
            whole = [rest.v, rest.n, h["open"], h["mapped"], frame]
        if whole and not ch and s2c and self.map is None:
            self._welcome(Bits(whole[0], whole[1]))
        if whole and ch:
            try:
                yield from self._content(t, s2c, ch, whole)
            except Short as error:
                self.problem("%s content: %s" % ("s2c" if s2c else "c2s", error))
        if s2c and h["close"] and (not h["partial"] or h["final"]):
            actor = self.actors.pop(ch, None)
            if actor:
                yield {"kind": "close", "frame": frame, "t": t, "ch": ch, "reason": h["reason"], **actor}

    def _welcome(self, r):
        try:
            if r.u(8) == NMT_WELCOME:
                self.map = r.fstring().split("?")[0].rsplit("/", 1)[-1]
        except Short:
            pass  # another control message

    def _content(self, t, s2c, ch, whole):
        value, n, opened, mapped, frame = whole
        r = Bits(value, n)
        base = {"frame": frame, "t": t, "ch": ch, "s2c": s2c}
        if mapped:
            for _ in range(r.u(16)):
                r.packed()
        if s2c and opened:
            guid, _ = read_ref(r)
            static = bool(guid & 1)
            named, location = guid, None
            if not static:
                named, _ = read_ref(r)
                read_ref(r)
                location = read_spawn_vector(r)
                if r.u(1):
                    for _ in range(3):
                        if r.u(1):
                            r.u(16)
                read_spawn_vector(r)
                read_spawn_vector(r)
            actor = {"guid": guid, "archetype": self.names.get(named, "?"), "static": static}
            self.actors[ch] = actor
            yield {**base, "kind": "open", "location": location, **actor}
            if actor["archetype"].startswith("Default__MMOPlayerController_C"):
                r.u(72)  # OnSerializeNewActor: player index, handshake id, connection id
        actor = self.actors.get(ch)
        if actor is None:
            self.problem("bunch on a channel whose open is not in the capture")
            return
        while r.left() > 0:
            layout = r.u(1)
            target, guid = actor["archetype"], actor["guid"]
            own = bool(r.u(1))
            if not own:
                guid, path = read_ref(r)
                target = path or self.names.get(guid, "?")
                if s2c and not r.u(1):  # not stably named
                    if r.u(1):
                        raise Short("sub-object destroy message")
                    cls, _ = read_ref(r)
                    target = self.names.get(cls, "?")
                    if not r.u(1):
                        read_ref(r)
            body = r.take(r.packed())
            yield {
                **base,
                "kind": "props" if layout else "fields",
                "cls": class_name(target),
                "actor": actor,
                "guid": guid,
                "own": own,
                "open": bool(opened),
                "bits": body,
            }


def packed_vector(r, scale):
    """`ReadQuantizedVector`."""
    head = r.u(7)
    n = head & 63
    if n:
        out = []
        for _ in range(3):
            v = r.u(n)
            v = v - (1 << n) if v >> (n - 1) else v
            out.append(v / scale if head & 64 else float(v))
        return out
    if head & 64:
        return list(struct.unpack("<3d", r.u(192).to_bytes(24, "little")))
    return list(struct.unpack("<3f", r.u(96).to_bytes(12, "little")))


def read_spawn_vector(r):
    if not r.u(1):
        return None
    if r.u(1):
        return packed_vector(r, 10)
    return list(struct.unpack("<3d", r.u(192).to_bytes(24, "little")))


def class_name(name):
    """The class an object name stands for: its archetype or class name without `Default__`."""
    name = name.removeprefix("Default__").removesuffix("_GEN_VARIABLE")
    return name


def walk(path, limit=None, opened=None):
    """Yields (session number, Session, event) of every zone session of the capture.

    `opened(number, session)` is called at each login; a session it answers False for is skipped,
    its datagrams are only counted in `session.skipped`.
    """
    sessions, count = {}, 0
    for frame, t, src, dst, data in udp_datagrams(path):
        if limit and frame > limit:
            break
        if data is GAP:
            for number, session in sessions.values():
                if session.wanted and session.datagrams:
                    yield number, session, session.gap(frame, t)
            continue
        key = (src, dst) if (src, dst) in sessions else (dst, src)
        entry = sessions.get(key)
        if entry is None:
            try:
                first = parse_datagram(data, False)
            except Short:
                continue
            if first[:1] != ("handshake",) or first[1] != 0 or first[2] != NETWORK_VERSION:
                continue
            entry = sessions[(src, dst)] = (count, Session(src, dst))
            count += 1
            key = (src, dst)
            entry[1].wanted = opened is None or opened(*entry)
        number, session = entry
        if not session.wanted:
            session.skipped += 1
            continue
        for event in session.datagram(frame, t, src == key[1], data):
            yield number, session, event

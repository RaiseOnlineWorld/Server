"""What the zone TCP stream tells about a session: the character's level, zone, premium, bonuses and bags,
and the level of the monsters in view.

Only three records are read; every other payload is skipped after its first deciphered byte, so a long
recording costs little. Names and ids stay in memory: the caller compares the name and drops it.
"""

import hashlib
import struct
import zlib

from zone_tcp import Cipher, Decoder, facts
from zone_udp import GAP, ip_payload, packets

SPAWNS = "actor_spawn_full_list"
RECORDS = {"inventory_full_sync", "char_state_attr_delta", SPAWNS}
MAX_FRAME = 7 + 0xFFFF
WAITING_BYTES = 1 << 20  # so much behind a hole: the missing bytes were never recorded
UNIT_MONSTER = 2  # UnitType of the catalog


class Peek(Cipher):
    def first(self, data):
        """The first plain byte without deciphering the rest."""
        seed, length = self.f["tcp.cipher.mixer_seed"], len(data) * self.f["tcp.cipher.length_multiplier"] & 0xFF
        return data[0] ^ self.table[0] ^ (seed >> 8 & 0xFF) ^ length


class Stream:
    """One direction of a connection, read as it comes: only bytes that are still needed are kept."""

    def __init__(self, f, on_payload):
        self.f, self.on_payload = f, on_payload
        self.stx, self.etx = struct.pack(">H", f["tcp.frame.stx"]), struct.pack(">H", f["tcp.frame.etx"])
        self.want, self.waiting, self.data, self.t = None, {}, bytearray(), None
        self.searching = False  # after missing bytes: look for the next whole frame

    def lost(self):
        """Bytes are missing: go on with the next segment that comes."""
        self.want, self.waiting, self.searching = None, {}, True
        self.data.clear()

    def segment(self, seq, syn, t, data):
        if syn:
            self.want = (seq + 1) & 0xFFFFFFFF
            return
        if not data:
            return
        if self.want is None:
            self.want = seq
        if len(data) > len(self.waiting.get(seq, b"")):
            self.waiting[seq] = data
        if sum(map(len, self.waiting.values())) > WAITING_BYTES:
            waiting = self.waiting
            self.lost()
            self.waiting = waiting
            self.want = min(waiting, key=lambda s: (s - seq + (1 << 31)) & 0xFFFFFFFF)
        self.t = t
        moved = True
        while moved:
            moved = False
            for s in list(self.waiting):
                back = (self.want - s) & 0xFFFFFFFF
                if back < 1 << 31:  # starts at or before the wanted byte
                    d = self.waiting.pop(s)
                    if back < len(d):
                        self.data += d[back:]
                        self.want = (self.want + len(d) - back) & 0xFFFFFFFF
                        moved = True
        self.frames()

    def frames(self):
        at, data = 0, self.data
        while True:
            if self.searching or data[at : at + 2] != self.stx[: len(data) - at]:
                at = data.find(self.stx, at)
                if at < 0:
                    at = max(0, len(data) - 1)
                    break
            if at + 7 > len(data):
                break
            n = struct.unpack_from("<H", data, at + 2)[0]
            end = at + 7 + n
            if end > len(data):
                if self.searching and len(data) - at > MAX_FRAME:
                    at += 1
                    continue
                break
            if data[end - 2 : end] != self.etx:
                self.searching = True
                at += 1
                continue
            self.searching = False
            self.on_payload(bytes(data[at + 4 : at + 4 + n]), data[end - 3] == self.f["tcp.frame.type_cipher"], self.t)
            at = end
        del data[:at]


class Connection:
    """The records of one zone connection that starts in the recording with its own nonce frame."""

    def __init__(self, f, decoder, wanted):
        self.f, self.decoder, self.wanted, self.cipher, self.dead = f, decoder, wanted, None, False
        self.out = {"start": None, "end": None, "records": [], "monsters": set()}

    def payload(self, payload, ciphered, t):
        f = self.f
        if self.dead or not payload:
            return
        if self.cipher is None:
            self.dead = True  # until its first frame proves to be the nonce frame
            if payload[0] != f["tcp.cipher.nonce_opcode"]:
                return
            body = Cipher(f, f["tcp.cipher.nonce_frame_key"].encode(), f["tcp.cipher.nonce_frame_nonce"].encode()).apply(payload[1:])
            if len(body) != 12 or body[0] != f["tcp.cipher.nonce_frame_inner_opcode"]:
                return
            key = hashlib.md5(f["tcp.cipher.key_md5_input"].encode()).hexdigest().encode()
            self.cipher, self.dead, self.out["start"] = Peek(f, key, body[4:12]), False, t
            return
        self.out["end"] = t
        op = self.cipher.first(payload) if ciphered else payload[0]
        if op not in self.wanted and op != f["tcp.zlib.opcode"]:
            return
        plain = self.cipher.apply(payload) if ciphered else payload
        if op == f["tcp.zlib.opcode"] and len(plain) > 3:
            try:
                plain = zlib.decompress(plain[3:])
            except zlib.error:
                return
        if not plain or plain[0] not in self.wanted:
            return
        name, fields = self.decoder.decode(True, plain)
        if name == SPAWNS:
            for entry in fields["entries"]:
                unit = entry["character"]
                if unit["unit_type"] == UNIT_MONSTER:
                    body = unit["short_body"]
                    self.out["monsters"].add((body["max_hp"], body["level"]))
        elif name in RECORDS:
            self.out["records"].append((t, name, fields))


def states(path, is_public, ports):
    """`ports`: the TCP ports of the zones (UDP port + tcp.port_offset). Per zone connection
    {"start", "end", "records": [(time, record name, fields)], "monsters": {(maximum HP, level)}}."""
    f, decoder, found = facts(), Decoder(), {}
    wanted = {op for (op, way), subs in decoder.subs.items() if way == "s2c" for s in subs if s["name"] in RECORDS}
    done = []
    for _, t, link, raw in packets(path):
        if raw is GAP:
            for _, stream in found.values():
                stream.lost()
            continue
        ip = ip_payload(link, raw)
        if ip is None or ip[9] != 6:
            continue
        h, total = (ip[0] & 15) * 4, struct.unpack_from(">H", ip, 2)[0]
        if total and total < len(ip):
            ip = ip[:total]
        if len(ip) < h + 20:
            continue
        sport, dport, seq = struct.unpack_from(">HHI", ip, h)
        if sport not in ports or not is_public(ip[12:16]):
            continue
        key, syn = ((ip[12:16], sport), (ip[16:20], dport)), bool(ip[h + 13] & 2)
        if key not in found or syn and found[key][1].want not in (None, (seq + 1) & 0xFFFFFFFF):
            connection = Connection(f, decoder, wanted)
            done.append(connection)
            found[key] = (connection, Stream(f, connection.payload))
        found[key][1].segment(seq, syn, t, ip[h + (ip[h + 12] >> 4) * 4 :])
    return [c.out for c in done if c.cipher]

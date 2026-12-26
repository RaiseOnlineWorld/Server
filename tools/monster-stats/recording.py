"""One recording file -> what its official zone sessions say about monsters, as plain JSON.

Two sources are joined. TCP: spawn entries (level, HP, MP), hits, swings, positions, the own
character's attack and defence. UDP: which monster an actor is (`SpawnSSid`), its HP over time, the
character's level-ups and exp. `IRep` of the UDP actor is the TCP actor id.

No name, id or address of a player leaves this file: the readers of tools/drop-tables mask every text
(masking.py), a monster is known by its SpawnSSid, the own character is "own". A session without its
UDP half finds a monster's id by its masked name, if no other monster of the client has that name.
"""

import collections
import datetime
import hashlib
import math
import struct
import sys
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "drop-tables"))

import drop_tables as dt  # noqa: E402
import zone_tcp  # noqa: E402
from layouts import Layouts, Unresolved, read_fields  # noqa: E402
from zone_state import Stream  # noqa: E402
from zone_udp import GAP, Bits, Short, ip_payload, packets, read_ref, walk  # noqa: E402

VERSION = 2  # of the cached form
MONSTER = 2  # UnitType
UDP_TO_TCP = 20000  # catalog tcp.port_offset
TCP_PORTS = range(21000, 40000)  # zones 1000 to 19999; a recording without UDP is read too
BUILDS = ("2026-12-17", "2026-12-04")
LEVEL_UP, EXP = "ChangePlayerLvlClinet", "ChangeExpClinet"
STEP = (0.05, 1.5)  # s, the gaps between two positions that give a speed
WEAPON_SLOTS = (6, 8)
ARMOUR_SLOTS = (1, 4, 10, 12, 13)  # official-session-mining.md section 6
# Calls of a monster's skill in the 2026-12-17 build (builds/2026-12-17.toml): index -> kind.
FLY, AREA, ANIMATION = 188, 191, 194
MONSTER_SKILLS = {FLY: "AIFlyAtack", AREA: "MultiCastAgreeAlanSkill", ANIMATION: "MultiCastAgreModePlayAnim"}
NO_MONSTER = {dt.PAWN, dt.BOX, dt.CONTROLLER, "Pet_C"}  # classes whose tapes are not read as a monster's
SAME_MOMENT = 0.15  # s, a strike's effect record and its HP record
MAX_SPEED = 3000  # cm/s; above it the actor was placed, it did not walk
SAME_LOGIN = 90  # s, longest time between the TCP and the UDP login of a session


def is_public(address):
    """An address that is neither this PC nor the home network: only such servers are official."""
    a, b = address[0], address[1]
    return not (a in (0, 10, 127) or (a, b) == (192, 168) or (a == 172 and 16 <= b < 32) or (a, b) == (169, 254)
                or a >= 224)


class Connection:
    """One zone connection, read as it comes: both directions, from its own nonce frame on."""

    def __init__(self, server, f, start):
        self.server, self.f, self.start = server, f, start
        self.cipher = self.reader = None
        self.dead, self.last = False, None
        self.down = Stream(f, lambda *a: self.payload(True, *a))
        self.up = Stream(f, lambda *a: self.payload(False, *a))

    def payload(self, s2c, payload, ciphered, t):
        f = self.f
        if self.dead or not payload:
            return
        if self.cipher is None:
            if not s2c:
                return  # nothing that is needed comes before the nonce
            self.dead = True  # until the first frame proves to be the nonce frame
            if payload[0] != f["tcp.cipher.nonce_opcode"]:
                return
            body = zone_tcp.Cipher(f, f["tcp.cipher.nonce_frame_key"].encode(),
                                   f["tcp.cipher.nonce_frame_nonce"].encode()).apply(payload[1:])
            if len(body) != 12 or body[0] != f["tcp.cipher.nonce_frame_inner_opcode"]:
                return
            key = hashlib.md5(f["tcp.cipher.key_md5_input"].encode()).hexdigest().encode()
            self.cipher, self.dead = zone_tcp.Cipher(f, key, body[4:12]), False
            self.reader, self.decoder = self.start(self.server, t), zone_tcp.Decoder()
            return
        if ciphered:
            payload = self.cipher.apply(payload)
        if payload[0] == f["tcp.zlib.opcode"] and len(payload) > 3:
            try:
                payload = zlib.decompress(payload[3:])
            except zlib.error:
                return
        if not payload:
            return
        self.last = t
        name, fields = self.decoder.decode(s2c, payload)
        if name:
            self.reader.record(t, name, fields)


def connections(path, ports, start):
    """The zone connections of public servers; `start(server, time)` gives each one its Reader."""
    f, found, done = zone_tcp.facts(), {}, []
    for _, t, link, raw in packets(path):
        if raw is GAP:
            for c in found.values():
                c.down.lost()
                c.up.lost()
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
        src, dst = (ip[12:16], sport), (ip[16:20], dport)
        s2c = sport in ports and is_public(src[0])
        if not s2c and not (dport in ports and is_public(dst[0])):
            continue
        key, syn = (src, dst) if s2c else (dst, src), bool(ip[h + 13] & 2)
        c = found.get(key)
        side = c and (c.down if s2c else c.up)
        if c is None or syn and side.want not in (None, (seq + 1) & 0xFFFFFFFF):
            c = found[key] = Connection(key[0], f, start)
            done.append(c)
            side = c.down if s2c else c.up
        side.segment(seq, syn, t, ip[h + (ip[h + 12] >> 4) * 4 :])
    return [c for c in done if c.reader]


def monster_skill(index, payload):
    """The skill id of a monster's skill call; every bit must be used. None for the animation call."""
    if index == FLY:
        r = Bits(payload.v, payload.n)
        skill = r.u(32) if r.u(1) else None
        if r.u(1):
            r.u(192)  # the location vector
        if r.u(1):
            read_ref(r)
        r.u(1)
    elif index == AREA:
        r = Bits(payload.v, payload.n)
        if r.u(1):
            read_ref(r)
        if r.u(1):
            for _ in range(r.u(16)):
                r.u(192)
        skill = r.u(32) if r.u(1) else None
    else:
        return None
    if r.left():
        raise Short("%d bits left over in a monster's skill call" % r.left())
    return skill


def udp_sessions(path):
    """Per official zone login: server end, times, actors {id: monster}, HP over time, levels, exp."""
    layouts, table = Layouts(), dt.handles(dt.NPC)
    tables = {dt.NPC: table, dt.PAWN: dt.handles(dt.PAWN)}
    pawns = [dt.build(b)[dt.PAWN] for b in BUILDS]
    count_npc = dt.build(BUILDS[0])[dt.NPC][0]
    out = {}
    for number, session, e in walk(path, opened=lambda _, s: is_public(s.server[0])):
        one = out.setdefault(number, {
            "session": session, "kinds": collections.defaultdict(list), "hp": [], "hidden": [], "skills": [],
            "calls": [[] for _ in BUILDS], "bad": [0 for _ in BUILDS], "actor": {}, "unread": 0,
            "classes": collections.Counter()})
        if e["kind"] == GAP:
            one["hp"].append((e["t"], None, None, True))
            continue
        cls, calls = e.get("cls") or e["archetype"].removeprefix("Default__"), []
        own_tape = e["kind"] == "props" and e["own"]
        if own_tape and cls not in NO_MONSTER and (cls == dt.NPC or e["open"] or e["guid"] in one["actor"]):
            try:
                v = dt.tape(layouts, table, e["bits"], calls)
            except (Short, Unresolved, OverflowError):
                one["unread"] += cls == dt.NPC
                continue
            if cls != dt.NPC and e["guid"] not in one["actor"] and not ("SpawnSSid" in v and "IRep" in v):
                continue
            if "SpawnSSid" in v and "IRep" in v:
                one["kinds"][v["IRep"]].append((e["t"], v["SpawnSSid"], v.get("MaxHp")))
                one["actor"][e["guid"]] = v["IRep"]
                one["classes"][cls] += 1
            actor = one["actor"].get(e["guid"])
            if actor is not None:
                if "hp" in v:
                    one["hp"].append((e["t"], actor, v["hp"], bool(e["open"])))
                if "bHidden" in v and not e["open"]:
                    one["hidden"].append((e["t"], actor, v["bHidden"]))
        elif own_tape and cls == dt.PAWN:
            try:
                dt.tape(layouts, tables[dt.PAWN], e["bits"], calls)
            except (Short, Unresolved, OverflowError):
                continue
        elif e["kind"] == "fields" and e["s2c"]:
            calls = [e["bits"]]
        for bits in calls:
            if cls == dt.NPC:
                skill_calls(one, e, bits, count_npc)
            elif cls == dt.PAWN:
                pawn_calls(one, e, bits, pawns, layouts)
    for one in out.values():
        one["build"] = the_build(one)
        one["calls"] = one["calls"][BUILDS.index(one["build"])]
        one["server"], one["map"] = one["session"].server, one["session"].map
    return list(out.values())


def skill_calls(one, e, bits, count):
    actor = one["actor"].get(e["actor"]["guid"])
    try:
        found = read_fields(bits, count)
        for index, payload in found:
            if index in MONSTER_SKILLS and actor is not None:
                one["skills"].append((e["t"], actor, MONSTER_SKILLS[index], monster_skill(index, payload)))
    except (Short, OverflowError):
        one["unread"] += 1


def pawn_calls(one, e, bits, pawns, layouts):
    for b, (count, names) in enumerate(pawns):
        try:
            for index, payload in read_fields(bits, count):
                if names.get(index) in (LEVEL_UP, EXP):
                    v = layouts.params(dt.PAWN, names[index], payload)
                    one["calls"][b].append((e["t"], names[index], v.get("Level"), v.get("iExp")))
        except (Short, Unresolved, OverflowError):
            one["bad"][b] += 1


def the_build(one):
    """The client build of a session: the calls that only one build reads decide, else the day."""
    day = datetime.datetime.fromtimestamp(one["session"].first).strftime("%Y-%m-%d")
    fits = [b for b, bad in zip(BUILDS, one["bad"]) if bad == min(one["bad"]) and b <= day]
    return fits[0] if fits else BUILDS[-1]


def match(server, start, sessions):
    """The UDP session of a TCP connection: same server, port offset, nearest login."""
    near = [s for s in sessions if s["server"] == (server[0], server[1] - UDP_TO_TCP)
            and abs(s["session"].first - start) < SAME_LOGIN]
    return min(near, key=lambda s: abs(s["session"].first - start)) if near else None


class Reader:
    """Folds the TCP records of one session into events."""

    def __init__(self, udp, start, known):
        self.udp, self.start, self.known = udp, start, known
        self.own = self.zone = self.profile = self.attributes = self.worn = None
        self.kind_of, self.names, self.entries = {}, {}, {}
        self.position, self.step = {}, {}
        self.speeds = collections.defaultdict(collections.Counter)
        self.scales = collections.defaultdict(collections.Counter)
        self.events, self.weapons, self.effect = [], {}, {}

    def monster(self, actor, name, t):
        """The monster id of an actor at a time: the last UDP opening before it, else by its name."""
        seen = [k for k in (self.udp["kinds"].get(actor, []) if self.udp else []) if k[0] <= t + 5]
        return seen[-1][1] if seen else self.known.get(name)

    def add(self, t, what, **more):
        self.events.append({"t": round(t - self.start, 3), "what": what, **more})

    def record(self, t, name, f):
        handler = getattr(self, "on_" + name, None)
        if handler:
            handler(t, f)

    def hold(self, t):
        self.add(t, "weapon", items=[self.weapons.get(s, 0) for s in WEAPON_SLOTS])

    def on_actor_self_full_request(self, t, f):
        self.own = f["actor_id"]

    def on_actor_spawn_self_full(self, t, f):
        c = f["character"]
        for slot, item in enumerate(c["equip_slots"]):
            if slot in WEAPON_SLOTS:
                self.weapons[slot] = item["item_num"] if item["duration"] else 0
        self.profile = {"level": c["level"], "class": c["player_class"], "nation": c["nation"]}
        self.add(t, "level", level=c["level"])
        self.hold(t)

    def on_inventory_full_sync(self, t, f):
        self.zone = f["zone"]

    def on_actor_spawn_full_list(self, t, f):
        for e in f["entries"]:
            c = e["character"]
            body = c.get("short_body")
            if c["unit_type"] != MONSTER or not body:
                continue
            actor, name = e["actor_id"], body["player_name"]
            monster = self.monster(actor, name, t)
            self.names[actor], self.kind_of[actor] = name, monster
            key = (monster, body["level"], c["max_hp"], c["max_mana"], c["nation"], body["box_drop_type"])
            self.entries.setdefault(key, set()).add(actor)

    def on_actor_init_transform(self, t, f):
        if f["actor_id"] in self.kind_of:
            self.scales[self.kind_of[f["actor_id"]]][round(f["scale_x"], 3)] += 1

    def on_position_smoothsync_broadcast(self, t, f):
        actor, s = f["actor_id"], f["smooth_sync_state"]
        if "position_x" not in s:
            return
        at, stamp = (s["position_x"], s["position_y"]), s["owner_timestamp"]
        old = self.step.get(actor)
        self.step[actor], self.position[actor] = (stamp, at), at
        if old and actor in self.kind_of and STEP[0] <= stamp - old[0] <= STEP[1]:
            speed = math.dist(old[1], at) / (stamp - old[0])
            if 1 <= speed < MAX_SPEED:
                self.speeds[self.kind_of[actor]][round(speed / 5) * 5] += 1

    def on_position_smoothsync_state(self, t, f):
        s = f.get("smooth_sync_state", f)
        if "position_x" in s:
            self.position[self.own] = (s["position_x"], s["position_y"])

    def away(self, actor):
        a, b = self.position.get(actor), self.position.get(self.own)
        return round(math.dist(a, b)) if a and b else None

    def on_char_state_attr_delta(self, t, f):
        now = {"attack": f["total_atack_power"], "defence": f["total_defanse"], "max_hp": f["max_hp"],
               "dex": f["dex_stats"] + f["dex_stats_item_bonus"] + f["dex_stats_skill_bonus"],
               "attack_bonus": f["total_physical_attack_for_monster"],
               "defence_bonus": f["total_physical_defense_for_monster"]}
        if now != self.attributes:
            self.attributes = now
            self.add(t, "attributes", **now)

    on_char_state_full_init = on_char_state_attr_delta

    def on_equip_item_visual_multicast(self, t, f):
        if f["actor_id"] == self.own and f["equip_slot_type"] in WEAPON_SLOTS:
            self.weapons[f["equip_slot_type"]] = f["item_id"] if f["duration"] else 0
            self.hold(t)

    def on_magic_type4_damage(self, t, f):
        own = f["actor_id"] == self.own and f["actor_realm"] == 0
        if own or f["actor_id"] in self.kind_of:
            self.add(t, "buff", actor=None if own else f["actor_id"], skill=f["skill_id"],
                     kind=f["magic_type4_kind"], seconds=round(f["duration"] / 1000, 1))

    def on_bp_u8_u32_u8_update(self, t, f):
        self.add(t, "buff_end", skill=f["item_instance_id"], flag=f["slot_flag"])

    def on_player_attack_event(self, t, f):
        if f["attacker_actor_id"] == self.own:
            self.effect[f["target_actor_id"]] = (t, 0)
            for e in reversed(self.events[-8:]):  # the attack record comes after the HP record of its hit
                if e["what"] == "dealt" and e["actor"] == f["target_actor_id"]:
                    if e["skill"] is None and self.start + e["t"] >= t - SAME_MOMENT:
                        e["skill"] = 0
                    break

    def on_actor_skill_effect(self, t, f):
        self.effect[f["actor_id"]] = (t, f["skill_or_item_instance_id"])

    def on_magic_attack_arrow_apply(self, t, f):
        if f["caster_actor_id"] == self.own and f["has_target"] and f["target_actor_id"] in self.kind_of:
            self.add(t, "arrow", actor=f["target_actor_id"], skill=f["skill_id"])

    def on_ai_play_montage(self, t, f):
        if f["actor_id"] in self.kind_of:
            self.add(t, "swing", actor=f["actor_id"], index=f["montage_index"], away=self.away(f["actor_id"]))

    def on_name_message_hp_2(self, t, f):
        value, actor = f["attached_value"], f["actor_id"]
        if f["scope"] == 1 and actor in self.kind_of and value < 0:
            mark = self.effect.get(actor)
            self.add(t, "dealt", actor=actor, damage=-value, hp=f["hp"],
                     skill=mark[1] if mark and t - mark[0] <= SAME_MOMENT else None, away=self.away(actor))
        elif f["scope"] == 0 and value < 0 and actor == self.own:
            by = sorted({k for a, k in self.kind_of.items() if k is not None and self.names[a] == f["name"]})
            self.add(t, "taken", by=by, damage=-value, hp=f["hp"], worn=self.worn == t)

    def on_item_durability_update_self(self, t, f):
        if f["slot_index"] in ARMOUR_SLOTS:  # a swing wears the armour, a tick of a curse does not
            self.worn = t
            last = self.events[-1] if self.events else None
            if last and last["what"] == "taken" and abs(self.start + last["t"] - t) < 0.002:
                last["worn"] = True

    def on_magic_type3_time_damage_self(self, t, f):
        self.add(t, "curse", skill=f["skill_id"])

    def on_party_member_status_update(self, t, f):
        self.add(t, "status", type=f["user_status_type"], behaviour=f["user_status_behaviour"])


def finish(r, udp, server, last):
    """The session as JSON; every time counts from its start."""
    hp, hidden = collections.defaultdict(list), []
    if udp:
        for t, call, level, exp in udp["calls"]:
            if call == LEVEL_UP:
                r.add(t, "level", level=level)
            else:
                r.add(t, "exp", amount=exp)
        for t, actor, call, skill in udp["skills"]:
            r.add(t, "monster_skill", actor=actor, call=call, skill=skill)
        for t, actor, value, opened in udp["hp"]:
            if actor is None:  # bytes are missing here: nothing joins across it
                for row in hp.values():
                    row.append([round(t - r.start, 3), None, True])
                continue
            hp[actor].append([round(t - r.start, 3), value, opened])
        hidden = [[round(t - r.start, 3), a, h] for t, a, h in udp["hidden"]]
        for actor, seen in udp["kinds"].items():
            r.kind_of.setdefault(actor, seen[-1][1])
    r.events.sort(key=lambda e: e["t"])
    return {
        "start": datetime.datetime.fromtimestamp(r.start).strftime("%Y-%m-%d %H:%M:%S"),
        "seconds": round(last - r.start), "zone": r.zone or server[1] - UDP_TO_TCP, "map": udp and udp["map"],
        "build": udp and udp["build"], "unread_tapes": udp and udp["unread"], "began": round(r.start, 3),
        "classes": dict(udp["classes"]) if udp else {}, "profile": r.profile,
        "actors": {str(a): k for a, k in r.kind_of.items()},
        "entries": [[*key, len(bodies)] for key, bodies in r.entries.items()],
        "events": r.events, "hp": {str(a): v for a, v in hp.items()}, "hidden": hidden,
        "speeds": {str(k): sorted(c.items()) for k, c in r.speeds.items()},
        "scales": {str(k): sorted(c.items()) for k, c in r.scales.items()},
    }


def read_file(path, known):
    """{"sessions": [...]} of one recording (a file, or the files it was written to one after another).

    `known`: masked monster name -> monster id, only names that one monster alone has.
    """
    udp = udp_sessions(path)
    ports = {s["server"][1] + UDP_TO_TCP for s in udp} | set(TCP_PORTS)
    of = {}

    def start(server, t):
        found = match(server, t, udp)
        reader = Reader(found, t, known)
        of[id(reader)] = found
        return reader

    out, used = [], set()
    for c in connections(path, ports, start):
        found = of[id(c.reader)]
        used.add(id(found))
        out.append(finish(c.reader, found, c.server, c.last or c.reader.start))
    for s in udp:  # a session whose TCP stream cannot be read: the maximum HP is still exact
        if id(s) not in used and s["kinds"]:
            reader = Reader(s, s["session"].first, known)
            for actor, seen in s["kinds"].items():
                for _, monster, most in seen:
                    reader.entries.setdefault((monster, None, most, None, None, None), set()).add(actor)
            out.append(finish(reader, s, (None, s["server"][1] + UDP_TO_TCP), s["session"].last))
    return {"version": VERSION, "sessions": out}

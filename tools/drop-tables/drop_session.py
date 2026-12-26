"""One recording file -> a summary of its zone sessions, as plain JSON without any identity.

Names are masked by the readers (masking.py) and compared in memory only; the summary says "own" or "other". What a
session gives: the character's kills with exp, every box with what was seen of its content and HOW it
was seen, premium and level from the login record, the auto-loot filter, deaths and respawns.

View of a box (what may be said about an item that did not turn up in it):
  full      opened by hand: the client got the whole content
  filtered  emptied without a request (pet, auto-loot): only what the filter lets through is seen
  unknown   never looted or somebody else's: nothing is known, it is never counted as empty
"""

import collections
import datetime
import hashlib

import drop_other
import drop_tables as dt
import zone_state
from layouts import Layouts, Unresolved, read_fields
from zone_udp import GAP, NETWORK_VERSION, Short, parse_datagram, udp_datagrams, walk

SOCIAL, DROP_INFO = "SocialSystemComponent_C", "Client_GetItemDropInfoOnServer"
SOCIAL_INDEX, SOCIAL_COUNT = 27, 210  # catalog/builds/2026-12-04: the reply's index; seen unchanged
GOLD = 900000000
WANTED = {dt.PAWN, dt.NPC, dt.BOX, dt.CONTROLLER, "Pet_C", GAP}
NOTHING = "none of the loot and exp calls occurs"  # what drop_tables.choose_build says
SKETCH, SKETCH_MIN_BYTES = 64, 40
MID_SESSION_DATAGRAMS = 100  # only for the report's wording: a flow this long is worth a line
LOGIN_GAP = 60.0  # s, guessed: longest time between the TCP login and the UDP login of one session
UDP_TO_TCP = 20000  # catalog tcp.port_offset


def is_public(address):
    """An address that is neither this PC nor the home network."""
    a, b = address[0], address[1]
    return not (a in (0, 10, 127) or (a, b) == (192, 168) or (a == 172 and 16 <= b < 32) or (a, b) == (169, 254)
                or a >= 224)


class Sketch:
    """The smallest hashes of a session's server datagrams: equal sessions share them, others none."""

    def __init__(self):
        self.values = set()

    def add(self, data):
        if len(data) >= SKETCH_MIN_BYTES:
            self.values.add(int.from_bytes(hashlib.blake2b(data, digest_size=8).digest(), "big"))
            if len(self.values) > 4 * SKETCH:
                self.values = set(sorted(self.values)[:SKETCH])

    def done(self):
        return sorted(self.values)[:SKETCH]


def survey(path):
    """Per zone flow of the file: sketch, server public or not, login seen or not."""
    flows = {}
    for _, t, src, dst, data in udp_datagrams(path):
        if data is GAP:
            continue
        back = (dst, src) in flows or (src, dst) not in flows and is_public(src[0]) and not is_public(dst[0])
        key, s2c = ((dst, src), True) if back else ((src, dst), False)
        flow = flows.get(key)
        if flow is None:
            flow = flows[key] = {"login": False, "good": 0, "bad": 0, "back": 0, "sketch": Sketch(), "t": t}
        flow["back"] += s2c
        if flow["bad"] and not flow["login"]:
            continue  # not a zone flow
        if not flow["login"]:
            try:
                first = parse_datagram(data, s2c)
                flow["good"] += 1
                if first[:1] == ("handshake",) and first[1] == 0 and first[2] == NETWORK_VERSION:
                    flow["login"] = True
            except Short:
                flow["bad"] += 1
        if s2c:
            flow["sketch"].add(data)
        flow["last"] = t
    return flows


def is_paid(box):
    """Whether the gold of `contents` is what the character got. An opened box shows its gold BEFORE the
    premium (Lepicorn 2026-12-22: 30 to 48 in the window, 54 to 86 paid at +80 %)."""
    return any(s and s[0] == "gold" for s in (box.get("loot") or {"slots": {}})["slots"].values())


def contents(box):
    """(view, items {item: amount or None}, gold or None) of an own box; the paid gold where it is known."""
    loot, offer = box.get("loot"), box.get("offer")
    taken = [s for s in (loot or {"slots": {}})["slots"].values() if s]
    gold = sum(s[1] for s in taken if s[0] == "gold")
    items = {}
    for s in taken:
        if s[0] == "item":
            items[s[1]] = None if items.get(s[1], 0) is None or s[2] is None else items.get(s[1], 0) + s[2]
    if offer is None:
        return ("filtered" if loot and not loot["asked"] else "unknown"), items, gold or None
    seen = collections.Counter()
    for item, amount in offer:
        seen[item] += amount
    early = loot is not None and loot["t"] < box.get("offer_t", loot["t"])
    if early:  # something had been taken before the box was opened by hand
        for item, amount in items.items():
            if item not in seen:
                seen[item] = amount
    out = dict(seen)
    return "full", {i: n for i, n in out.items() if i != GOLD}, gold or out.get(GOLD)


def amounts(calls, bags):
    """Turns the stack totals of ClientReceiveLoot into what came in: {index of the call: amount}.

    The slot's last known total comes from the login record and earlier calls. A stack that was used
    in between can hide some: a total that did not grow gives None, never a number.
    """
    slots, out = dict(bags), {}
    for i, (_, _, name, v, _) in enumerate(calls):
        if name == GAP:
            slots = {}  # what came in or was used meanwhile is not known
        if name != "ClientReceiveLoot" or not v["NewItem"]:
            continue
        item, total, slot = v["NewItem"]["ItemNum"], v["NewItem"]["Amount"], v["NewItem"]["SlotNumber"]
        old = slots.get(slot)
        if total == 1:
            out[i] = 1
        elif old and old[0] == item and total > old[1]:
            out[i] = total - old[1]
        else:
            out[i] = None
        slots[slot] = (item, total)
    return out


def tcp_of(session, streams):
    """The TCP login record that belongs to a UDP session: the nearest one before or at its login."""
    best = None
    for one in streams:
        for t, name, fields in one["records"]:
            if name == "inventory_full_sync" and abs(session.first - t) <= LOGIN_GAP:
                gap = abs(session.first - t)
                if best is None or gap < best[0]:
                    best = (gap, one, fields)
    return (best[1], best[2]) if best else (None, None)


def own_name(d, session, streams):
    """The box owner that is the player: the login record's name, else the owner at the exp events."""
    owners = {b.get("owner") for b in d["boxes"].values()}
    names = {f["player_name"] for one in streams for t, n, f in one["records"]
             if n == "inventory_full_sync" and t <= (session.last or t) + LOGIN_GAP}
    known = {n for n in names if n} & {o for o in owners if o}
    if len(known) == 1:
        return known.pop(), "login record"
    if not any(c[2] == "ChangeExpClinet" for c in d["calls"]):
        return None, "no own box: the login record's name owns none and no kill gave exp"
    try:
        return dt.own_owner(d), "owner of the boxes at the exp events"
    except dt.Stop as stop:
        return None, str(stop)


def monster_levels(d, stream):
    """The official level per monster: the spawn record of the same maximum HP, when all agree on one."""
    out, by_hp = {}, collections.defaultdict(set)
    for hp, level in (stream or {"monsters": ()})["monsters"]:
        by_hp[hp].add(level)
    for monster, hp in set(d["monster"].values()):
        out.setdefault(monster, set()).update(by_hp.get(hp, ()))
    return {str(m): levels.pop() for m, levels in sorted(out.items()) if len(levels) == 1}


def drop_info(event, layouts):
    """The official drop table replies in a field section."""
    for index, bits in read_fields(event["bits"], SOCIAL_COUNT):
        if index == SOCIAL_INDEX:
            v = layouts.params(SOCIAL, DROP_INFO, bits)
            if v["IsFounded"]:
                t = v["MonsterItemTable"]
                yield {"monster": t["sIndex"], "items": t["iItem"], "rates": t["sPercent"], "runes": t["RuinType"]}


def respawns(d):
    """[monster, seconds from the death to the body's end, seconds to the return] per death seen."""
    marks = [(t, g, "death") for t, g in d["deaths"]] + [(t, g, "gone" if h else "back") for t, g, h in d["hidden"]]
    open_, out = {}, []
    marks += [(t, None, GAP) for t, _, n, _, _ in d["calls"] if n == GAP]
    for t, g, what in sorted(marks, key=lambda x: x[0]):
        if what == GAP:
            open_.clear()
            continue
        m = d["monster"].get(g, (None,))[0]
        if what == "death":
            open_[g] = [m, t, None, None]
            out.append(open_[g])
        elif g in open_:
            open_[g][2 if what == "gone" else 3] = round(t - open_[g][1], 3)
            if what == "back":
                del open_[g]
    return [[m, gone, back] for m, _, gone, back in out]


def summary(session, events, streams, layouts, social=(), nodes=None):
    """The session's facts (module documentation), or the reason why it is not counted."""
    try:
        build, d = dt.choose_build(events, argparse_none(), layouts)
    except dt.Stop as stop:
        why = " ".join(str(stop).split())
        idle = NOTHING in why
        return {"counted": False, "why": "no loot or exp call occurs in it" if idle else why}
    stream, login = tcp_of(session, streams)
    t0 = session.first
    bags = {}
    if login:
        for s in login["inventory_list"]:
            bags[s["slot_number"]] = (s["item_num"], s["amount"])
    grown = amounts(d["calls"], bags)
    calls = []
    for i, (t, frame, name, v, pawn) in enumerate(d["calls"]):
        if i in grown:
            v = {**v, "NewItem": {**v["NewItem"], "Amount": grown[i]}}
        calls.append((t, frame, name, v, pawn))
        if name == "TryToLootBox":
            box = v["TargetBox"]
        elif name == "OpenLootContainer" and box in d["boxes"]:
            d["boxes"][box].setdefault("offer_t", t)
    d["calls"] = calls
    owner, how = own_name(d, session, streams)
    own, loose_exp, loose_loot, loots = dt.link(d, owner) if owner else ([], 0, 0, [])
    mine = {b["guid"] for b in own}
    levels = [[round(t - t0, 3), v["Level"]] for t, _, n, v, p in d["calls"]
              if n == "ChangePlayerLvlClinet" and p == d["own_pawn"]]
    out = {
        "counted": True, "build": build, "own_by": how, "checked": d["checked"], "unmapped": d["unmapped"],
        "zone": login and login["zone"], "level": login and login["level"], "levels": levels,
        "premium": login and login["premium_type"],
        "item_bonuses": sorted({(f["item_exp_gain_amount"], f["item_noah_gain_amount"])
                                for _, n, f in (stream or {"records": []})["records"] if n == "char_state_attr_delta"}),
        "filters": [[round(t - t0, 3), v] for t, v in d["filters"]],
        "monster_levels": monster_levels(d, stream), "respawns": respawns(d), "boxes": [], "exp_without_box": [],
        "gaps": [round(t - t0, 3) for t, _, n, _, _ in d["calls"] if n == GAP and t < session.last], "pickups": len(loots), "pickups_without_box": loose_loot,
    }
    deaths = sorted((t, g) for t, g in d["deaths"])
    boxed = {b.get("monster"): b for b in d["boxes"].values()}
    with_box = collections.Counter((b["death"], b["exp"]) for b in own if "exp" in b)
    for t, _, name, v, _ in d["calls"]:
        if name == "ChangeExpClinet":
            if with_box[t, v["iExp"]]:
                with_box[t, v["iExp"]] -= 1
                continue
            near = [g for td, g in deaths if abs(td - t) <= dt.SAME_KILL]
            free = [g for g in near if g not in {b.get("monster") for b in own if b.get("death") == t}]
            late = [boxed[g] for g in free if g in boxed and boxed[g]["guid"] in mine and "exp" not in boxed[g]]
            if len(late) == 1:  # the box opened before the exp call: the same kill
                late[0].update(death=t, exp=v["iExp"])
                continue
            other = [g for g in free if g in boxed and boxed[g]["guid"] not in mine
                     and 0 <= boxed[g]["open"] - t <= dt.SAME_KILL]
            kind = ("no kill at that time (quest, penalty)" if v["iExp"] < 0 or not free else
                    "somebody else's box" if other else "kill without a box in view")
            g = (other or free or [None])[0]
            out["exp_without_box"].append([round(t - t0, 3), d["monster"].get(g, (None,))[0], v["iExp"], kind])
    linked = set()
    for b in d["boxes"].values():
        view, items, gold = contents(b) if b["guid"] in mine else ("unknown", {}, None)
        loot = b.get("loot")
        if loot and b["guid"] in mine:
            linked.add(id(loot))
        out["boxes"].append({
            "t": round(b["open"] - t0, 3), "own": b["guid"] in mine,
            "monster": d["monster"].get(b.get("monster"), (None,))[0], "view": view,
            "exp": b.get("exp"), "killed": round(b.get("death", b["open"]) - t0, 3),
            "items": sorted([i, n] for i, n in items.items()), "gold": gold, "gold_paid": is_paid(b),
            "slots": sorted(loot["slots"]) if loot and b["guid"] in mine else None,
            "nameless": sum(s is None for s in loot["slots"].values()) if loot and b["guid"] in mine else 0,
            "looted": loot and round(loot["t"] - b["open"], 3) if b["guid"] in mine else None,
            "life": round(b["close"] - b["open"], 3) if b.get("reason") == "Destroyed" else None,
        })
    out["items_without_box"] = sorted([s[1], s[2]] for l in loots if id(l) not in linked
                                      for s in l["slots"].values() if s and s[0] == "item")
    frames = {f for _, f, n, _, _ in d["calls"] if n == "DropItemSucces"}
    out["items_not_from_boxes"] = sum(n == "ClientReceiveLoot" and f not in frames for _, f, n, _, _ in d["calls"])
    pets = sorted((t - t0, 1 if k == "open" else -1) for t, k, _ in d["pets"])
    out["received"] = drop_other.received(d["calls"], social, d["requests"], nodes or {}, t0)
    out["attempts"] = drop_other.attempts(social, nodes or {})
    out["exchange_results"] = drop_other.results(social)
    out["pet_in_view"] = bool(pets)
    out["taken"] = {"by hand": sum(l["asked"] for l in loots), "by pet or auto-loot": sum(not l["asked"] for l in loots)}
    return out


def argparse_none():
    """choose_build reads only `build` of the arguments: None tries every known build strictly."""
    return type("Arguments", (), {"build": None})()


def read_file(path):
    """`path`: one file, or the list of files of an interrupted recording.

    {"sessions": [...], "notes": [...]}: every zone session of the file, and why one gave nothing."""
    layouts = Layouts()
    flows = survey(path)
    logins = [(k, f) for k, f in flows.items() if f["login"]]
    out, notes = [], []
    own_server = [f for (_, server), f in logins if not is_public(server[0])]
    official = [(k, f) for k, f in logins if is_public(k[1][0])]
    twins = {h for _, f in official for h in f["sketch"].done()}
    for f in own_server:
        out.append({"counted": False, "server": "own", "sketch": f["sketch"].done(),
                    "why": "copy of an official session through the local proxy" if twins & set(f["sketch"].done())
                    else "server on this PC or in the home network"})
    for (_, server), f in flows.items():
        if not f["login"] and not f["bad"] and f["back"] and f["good"] >= MID_SESSION_DATAGRAMS and is_public(server[0]):
            out.append({"counted": False, "server": "official", "sketch": f["sketch"].done(),
                        "duration": round(f["last"] - f["t"], 1),
                        "why": "recording starts in the middle of the session: its login, and with it the"
                               " names of the actors, is missing"})
    if official:
        events, objects = collections.defaultdict(list), {}
        info, broken = collections.defaultdict(list), {}
        social, nodes, names = collections.defaultdict(list), collections.defaultdict(dict), drop_other.social_names()
        unread = collections.Counter()
        for number, session, e in walk(path, opened=lambda _, s: is_public(s.server[0])):
            objects[number] = session
            cls = e.get("cls") or e["archetype"].removeprefix("Default__")
            if e["kind"] == "fields" and e["s2c"] and cls.removesuffix("_C") == SOCIAL.removesuffix("_C"):
                try:
                    info[number] += drop_info(e, layouts)
                except (Short, Unresolved, OverflowError) as error:
                    broken[number] = str(error)
            if e["kind"] == "open":
                nodes[number][e["guid"]] = cls
            elif e["kind"] == "fields" and cls.removesuffix("_C") == SOCIAL.removesuffix("_C"):
                try:
                    calls, bad = drop_other.social_calls(e, layouts, names)
                    social[number] += calls
                    unread[number] += bad
                except Short:
                    unread[number] += 1
            if cls in WANTED:
                events[number].append(e)
        ports = {k[1][1] + UDP_TO_TCP for k, _ in official}
        streams = zone_state.states(path, is_public, ports)
        by_ends = {(k[0], k[1]): f for k, f in official}
        for number, session in objects.items():
            flow = by_ends[session.client, session.server]
            head = {"server": "official", "sketch": flow["sketch"].done(), "datagrams": session.datagrams,
                    "start": datetime.datetime.fromtimestamp(session.first).strftime("%Y-%m-%d %H:%M"),
                    "duration": round(session.last - session.first, 1), "map": session.map,
                    "problems": session.problems, "official_tables": info[number]}
            facts = summary(session, events.pop(number, []), streams, layouts, social[number], nodes[number])
            facts["social_unread"] = unread[number]
            if number in broken:
                facts["social_problem"] = broken[number]
            out.append({**head, **facts})
        missing = len(official) - len(objects)
        if missing:
            notes.append("%d official logins gave no content" % missing)
    if not out and not notes:
        notes.append("no zone login in the file" if flows else "no UDP datagram in the file")
    return {"sessions": out, "notes": notes}

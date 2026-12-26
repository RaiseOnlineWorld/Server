"""Kills, boxes, loot, gold, exp and respawn per monster from a zone UDP recording.

    python drop_tables.py <capture> [--build 2026-12-04|2026-12-17] [--premium "XP +500 %/+80 %/+20 %"]
        [--monsters monster-info.jsonl] [--items <build snapshot directory>] [--bonus-from S --bonus-to S]

One character's recording from its login on. Without --build every known build is tried; when no
build, or more than one, reads the calls exactly, the script stops and says so: it never counts
with a layout that does not fit. It prints no player name, id or address.

Definitions
  own box      a DropBox_C whose OwnerID is the character's; that name is the owner of the boxes
               that open with the character's exp events (at least 90 % of them, else it stops)
  monster      SpawnSSid of the actor the box names as Instigator
  picked up    by hand: the box the client names and the slots it takes. Without a request: the
               DropItemSucces calls of one frame. A box is destroyed 30.0 s after it is first
               looted (30.0 s after its opening when it never is), which names the box; a box that
               leaves view first is linked only when one is possible
  share        k of n with the 95 % Wilson interval. n is ALL own boxes with a known end; a box that
               was never looted counts as such, because UDP does not tell empty from not visited
"""

import argparse
import collections
import json
import math
import statistics
import tomllib
from pathlib import Path

from layouts import Layouts, Unresolved, load, read_fields
from zone_udp import GAP, Bits, Short, walk

HERE = Path(__file__).resolve().parent
PAWN, NPC, BOX = "ModularPlayerCharacter_C", "BP_NPC_Base_C", "DropBox_C"
CONTROLLER = "MMOPlayerController_C"
GOLD_PICKED_UP = 3  # ChangeGoldClinetSend.TypeValue of a box's gold
AFTER_LOOT = (29.90, 30.20)  # s, measured 29.99..30.15 on 152 boxes (2026-12-22)
EARLY_LOOT = 0.2  # s, a pet empties a box up to 0.10 s before the client hears of the box (2026-12-22)
SAME_KILL = 0.6  # s, longest time between the exp call and the box's opening
USED = ("ChangeExpClinet", "UpdateExpClinet", "ChangeGoldClinetSend", "ClientReceiveLoot", "DropItemSucces",
        "ChangePlayerLvlClinet", "ChangePlayerHelper", "OpenLootContainer", "TryToLootBox", "LootItem")
FILTER = "Client_SetAutoLootingOptionsResult"
OWNER_ONLY = ("ChangePlayerLvlClinet", "ChangeExpClinet", "UpdateExpClinet", "ChangeGoldClinetSend")


class Stop(SystemExit):
    """Nothing is counted; the message says why."""


def build(name):
    """Per class the net cache size and the function names by index."""
    if name != "2026-12-04":
        with open(HERE / "builds" / (name + ".toml"), "rb") as f:
            d = tomllib.load(f)
        return {c["name"]: (c["net_field_count"], {r["index"]: r["name"] for r in c["rpcs"]}) for c in d["class"]}
    classes = load("catalog/builds/2026-12-04/udp/classes.toml")["class"]
    counts = {c["name"]: c.get("net_field_count") for c in classes}
    rpcs = [r for r in load("catalog/builds/2026-12-04/udp/rpcs.toml")["rpc"] if "index" in r]
    pawn = {r["index"]: r["name"] for r in rpcs if r["class"] == PAWN}
    controller = {r["index"]: r["name"] for r in rpcs if r["class"] == CONTROLLER}
    death = {i: n for i, n in pawn.items() if n == "DeathNotify"}  # a shared base layer: same index
    return {PAWN: (counts[PAWN], pawn), NPC: (counts[NPC], death), CONTROLLER: (counts[CONTROLLER], controller)}


def handles(cls):
    types = {}
    for path in ("actor", "modular_player_character_c", "bp_npc_base_c", "dropbox_c"):
        for c in load("catalog/udp/classes/%s.toml" % path)["class"]:
            for f in c["fields"]:
                types[f["name"]] = (f["type"], f.get("bits"))
    for c in load("catalog/builds/2026-12-04/udp/classes.toml")["class"]:
        if c["name"] == cls:
            return {f["handle"]: (f["name"], *types[f["name"]]) for f in c["fields"]}
    raise Stop("class " + cls)


def tape(layouts, table, bits, calls=None):
    """The properties of a block. Calls may follow them in the same block (the engine writes the
    property tape first, then the fields): with `calls` a list, their section is appended to it,
    without it a rest is an error."""
    r = Bits(bits.v, bits.n)
    if r.u(1):
        raise Short("checksum bit")
    out = {}
    while True:
        h = r.packed()
        if h == 0:
            break
        if h not in table:
            raise Short("handle %d" % h)
        name, kind, width = table[h]
        out[name] = layouts.value(r, kind, width)
    if r.left():
        if calls is None:
            raise Short("%d bits left over in a property tape" % r.left())
        calls.append(r.take(r.left()))
    return out


def with_calls(events, layouts, tables):
    """The events, and after a property block the calls it also holds as a block of their own."""
    for e in events:
        yield e
        if e["kind"] == "props" and e["own"] and e["cls"] in tables:
            calls = []
            tape(layouts, tables[e["cls"]], e["bits"], calls)
            for bits in calls:
                yield {**e, "kind": "fields", "bits": bits}


def collect(events, layout, layouts):
    """The timeline of one session, or Short when the build does not read it exactly."""
    npc_table, box_table, pawn_table = handles(NPC), handles(BOX), handles(PAWN)
    count, names = layout[PAWN]
    npc_count, npc_names = layout[NPC]
    d = {"calls": [], "monster": {}, "boxes": {}, "deaths": [], "hidden": [], "pets": [],
         "own_pawn": None, "filters": [], "requests": []}
    unmapped = collections.Counter()
    for e in with_calls(events, layouts, {NPC: npc_table, PAWN: pawn_table}):
        t, kind = e["t"], e["kind"]
        if kind == GAP:  # boxes in view may have been emptied unseen: they end here, their content unknown
            d["calls"].append((t, e["frame"], GAP, {}, None))
            for b in d["boxes"].values():
                b.setdefault("close", t)
                b.setdefault("reason", GAP)
            continue
        cls = e.get("cls") or e["archetype"].removeprefix("Default__")
        if kind in ("open", "close") and cls == BOX:
            if kind == "open":
                d["boxes"][e["guid"]] = {"guid": e["guid"], "open": t, "at": e["location"]}
            elif e["guid"] in d["boxes"]:
                d["boxes"][e["guid"]].update(close=t, reason=e["reason"])
        elif kind in ("open", "close") and cls == "Pet_C":
            d["pets"].append((t, kind, e["guid"]))
        elif kind == "props" and e["own"] and cls == BOX:
            v = tape(layouts, box_table, e["bits"])
            if "OwnerID" in v:
                d["boxes"][e["guid"]].update(owner=v["OwnerID"], monster=v.get("Instigator"))
        elif kind == "props" and e["own"] and cls == NPC:
            v = tape(layouts, npc_table, e["bits"], [])
            if "SpawnSSid" in v:
                d["monster"][e["guid"]] = (v["SpawnSSid"], v.get("MaxHp"))
            if "bHidden" in v and not e["open"]:
                d["hidden"].append((t, e["guid"], v["bHidden"]))
        elif kind == "fields" and cls == NPC and e["s2c"]:
            for index, payload in read_fields(e["bits"], npc_count):
                if npc_names.get(index) == "DeathNotify":
                    layouts.params(PAWN, "DeathNotify", payload)
                    d["deaths"].append((t, e["guid"]))
                else:
                    unmapped["%s %d" % (NPC, index)] += 1
        elif kind == "fields" and cls == CONTROLLER and e["s2c"]:
            size, functions = layout[CONTROLLER]
            for index, payload in read_fields(e["bits"], size):
                if functions.get(index) == FILTER:
                    v = layouts.params(CONTROLLER, FILTER, payload)["LootSettings"]
                    if not d["filters"] or d["filters"][-1][1] != v:
                        d["filters"].append((t, v))
        elif kind == "fields" and cls == PAWN:
            for index, payload in read_fields(e["bits"], count):
                name = names.get(index)
                if name is None:
                    unmapped["%s %d" % (PAWN, index)] += 1
                    continue
                if (layouts.rpcs[PAWN, name]["direction"] == "s2c") != e["s2c"]:
                    raise Short("%s in the wrong direction" % name)
                if not e["s2c"]:
                    d["requests"].append((t, name))
                try:
                    v = layouts.params(PAWN, name, payload)
                except Unresolved:
                    continue
                if name in OWNER_ONLY:
                    d["own_pawn"] = d["own_pawn"] or e["actor"]["guid"]
                if name in USED:
                    d["calls"].append((t, e["frame"], name, v, e["actor"]["guid"]))
    d["unmapped"] = dict(unmapped)
    return d


def check_totals(d):
    """Gold balances and exp totals must follow from the amounts, call by call."""
    gold = exp = change = None
    checked = {"gold": 0, "exp": 0}
    for _, frame, name, v, _ in d["calls"]:
        if name == GAP:
            gold = exp = change = None
        elif name == "ChangeGoldClinetSend":
            if v["TypeValue"] == GOLD_PICKED_UP and gold is not None:
                if v["CurrentGold"] - gold != v["newGold"]:
                    raise Short("gold balance in frame %d does not follow" % frame)
                checked["gold"] += 1
            gold = v["CurrentGold"]  # another reason: the amount's sign depends on the type
        elif name == "ChangePlayerLvlClinet":
            exp, change = v["exp"] or 0, None
        elif name == "UpdateExpClinet":
            change = (exp, v["iExp"] or 0)
            exp = v["iExp"] or 0
        elif name == "ChangeExpClinet" and change:
            if change[0] is not None:
                if change[1] - change[0] != v["iExp"]:
                    raise Short("exp total in frame %d does not follow" % frame)
                checked["exp"] += 1
            change = None
    return checked


def wilson(k, n, z=1.959964):
    if not n:
        return 0.0, 1.0
    p, z2 = k / n, z * z
    mid = (p + z2 / (2 * n)) / (1 + z2 / n)
    half = z * math.sqrt(p * (1 - p) / n + z2 / (4 * n * n)) / (1 + z2 / n)
    return max(0.0, mid - half), min(1.0, mid + half)


def share(k, n):
    low, high = wilson(k, n)
    return "%d of %d = %.1f %% (%.1f to %.1f)" % (k, n, 100 * k / n if n else 0, 100 * low, 100 * high)


def spread(values):
    if not values:
        return "none"
    text = "n %d, min %.6g, median %.6g, mean %.6g, max %.6g" % (
        len(values), min(values), statistics.median(values), statistics.fmean(values), max(values))
    if len(values) > 9:
        q = statistics.quantiles(values, n=10)
        text += ", p10 %.4g, p90 %.4g" % (q[0], q[-1])
    return text


def own_owner(d):
    exps = [c[0] for c in d["calls"] if c[2] == "ChangeExpClinet"]
    votes = collections.Counter(b.get("owner") for b in d["boxes"].values()
                                if any(0 <= b["open"] - t <= SAME_KILL for t in exps))
    if not votes:
        raise Stop("no box opens with an exp event: the character's own boxes cannot be told apart")
    (name, n), total = votes.most_common(1)[0], sum(votes.values())
    if name is None or n < 0.9 * total:
        raise Stop("the owner of the boxes at the exp events is not clear (%d of %d)" % (n, total))
    return name


def pick_ups(d):
    """The loot events: time, frame, slots {slot: gold or item} and, by hand, the box asked for.

    By hand the client names the box (TryToLootBox) and then each slot (LootItem); every slot taken
    from one box is one event. Without a request the slots of one frame are one event.
    """
    out, pending, box, asked, last, by_box, given = [], None, None, 0, None, {}, None
    for t, frame, name, v, _ in d["calls"]:
        if frame != given:  # a box's gold or item comes in the frame of its slot; a quest reward does not
            pending, given = None, frame
        if name == GAP:
            box, asked = None, 0
        elif name == "TryToLootBox":
            box = v["TargetBox"]
        elif name == "OpenLootContainer" and box in d["boxes"]:
            offer = [(i["ItemNum"], i["Amount"]) for i in v["ItemsArray"] or () if i["ItemNum"]]
            d["boxes"][box].setdefault("offer", offer)  # the first opening shows the whole content
        elif name == "LootItem":
            asked += 1
        elif name == "ChangeGoldClinetSend" and v["TypeValue"] == GOLD_PICKED_UP:
            pending = ("gold", v["newGold"])
        elif name == "ClientReceiveLoot" and v["Picket"]:
            pending = ("item", v["NewItem"]["ItemNum"], v["NewItem"]["Amount"])
        elif name == "DropItemSucces":
            slot, target = v["slot"] or 0, box if asked else None
            asked = max(0, asked - 1)
            if target is not None:
                event = by_box.get(target)
            else:
                event = out[-1] if out and frame == last and out[-1]["box"] is None and slot > max(out[-1]["slots"]) else None
            if event is None:
                event = {"t": t, "frame": frame, "slots": {}, "box": target, "asked": target is not None}
                out.append(event)
                if target is not None:
                    by_box[target] = event
            event["slots"][slot] = pending
            last, pending = frame, None
    return out


def link(d, owner):
    """Gives each own box its exp event and its pick-up; returns what could not be linked."""
    own = sorted((b for b in d["boxes"].values() if b.get("owner") == owner), key=lambda b: b["open"])
    exps = [(c[0], c[3]["iExp"]) for c in d["calls"] if c[2] == "ChangeExpClinet"]
    used = set()
    for b in own:
        near = [i for i, (t, _) in enumerate(exps) if i not in used and 0 <= b["open"] - t <= SAME_KILL]
        if near:
            used.add(near[0])
            b["death"], b["exp"] = exps[near[0]]
    loots = pick_ups(d)
    todo = set(range(len(loots)))
    for i, l in enumerate(loots):
        if l["box"] in d["boxes"]:
            d["boxes"][l["box"]]["loot"] = l
            todo.discard(i)
    options = [[b for b in own if b.get("reason") == "Destroyed" and l["t"] >= b["open"] - EARLY_LOOT
                and AFTER_LOOT[0] <= b["close"] - l["t"] <= AFTER_LOOT[1]] or
               [b for b in own if b.get("reason") != "Destroyed" and b["open"] - EARLY_LOOT <= l["t"] <= b.get("close", math.inf)]
               for l in loots]

    def kind(b):
        return d["monster"].get(b.get("monster"), (None,))[0]

    changed = True
    while changed:  # a pick-up with one possible box first; what stays ambiguous stays unlinked
        changed = False
        free = {i: [b for b in options[i] if "loot" not in b] for i in sorted(todo)}
        sure = next((i for i, boxes in free.items() if len(boxes) == 1), None)
        if sure is None:  # several boxes are possible: enough when all are of one kind of monster
            sure = next((i for i, boxes in free.items() if boxes and kind(boxes[0]) is not None
                         and len({kind(b) for b in boxes}) == 1), None)
        if sure is not None:
            min(free[sure], key=lambda b: b.get("close", math.inf))["loot"] = loots[sure]
            todo.discard(sure)
            changed = True
    return own, len(exps) - len(used), len(todo), loots


def name_tables(args):
    monsters, items, bases = {}, collections.defaultdict(set), {}
    if args.monsters:
        with open(args.monsters, encoding="utf8") as f:
            for line in f:
                r = json.loads(line)
                monsters[r["id"]] = r["name"]
    if args.items:
        root = Path(args.items)
        with open(root / "dump_ram_ITEMBASE.jsonl", encoding="utf8") as f:
            for line in f:
                r = json.loads(line)
                bases[r["Num"]] = (r["strName"], r["Ext"])
        for path in root.glob("dump_ram_ITEMEXT_*.jsonl"):
            with open(path, encoding="utf8") as f:
                for line in f:
                    r = json.loads(line)
                    items[r["Num"], r["Ext"]].add(r["strName"])
    return monsters, (items, bases)


def item_name(tables, number):
    items, bases = tables
    base, ext = bases.get(number // 1000 * 1000, ("?", None))
    return "%d %s" % (number, " / ".join(sorted(items.get((number, ext), ()))) or base)


def choose_build(events, args, layouts):
    names = [args.build] if args.build else ["2026-12-04"] + sorted(p.stem for p in (HERE / "builds").glob("*.toml"))
    good, why = [], []
    for name in names:
        try:
            d = collect(events, build(name), layouts)
            d["checked"] = check_totals(d)
            if not d["calls"]:
                raise Short("none of the loot and exp calls occurs")
            good.append((name, d))
        except (Short, OverflowError) as error:
            why.append("%s: %s" % (name, error))
    if len(good) != 1:
        raise Stop("the message layout is not one this script knows.\n  fits: %s\n  %s" % (
            [g[0] for g in good], "\n  ".join(why)))
    return good[0]


def report(number, session, events, args, layouts, monsters, items):
    build_name, d = choose_build(events, args, layouts)
    owner = own_owner(d)
    t0, t1 = events[0]["t"], events[-1]["t"]
    print("## Session %d: %.0f s, build layout %s\n" % (number, t1 - t0, build_name))
    print("- premium or bonus of the run (given, not measured): %s" % (args.premium or "NOT GIVEN"))
    print("- checked call by call: %(gold)d gold balances, %(exp)d exp totals" % d["checked"])
    print("- datagram and channel problems: %s; calls of unmapped indexes: %s" % (
        session.problems or "none", d["unmapped"] or "none"))
    own, loose_exp, loose_loot, loots = link(d, owner)
    lo, hi = args.bonus_from, args.bonus_to
    if lo is not None or hi is not None:
        own = [b for b in own if (lo or 0) <= b["open"] - t0 <= (math.inf if hi is None else hi)]
        print("- only boxes opened from %s to %s s" % (lo, hi))
    ended = [b for b in own if "loot" in b or b.get("reason") == "Destroyed"]
    print("- boxes in view %d, own %d (end known %d); pick-ups %d, not linked to a box %d; exp events without a box %d" % (
        len(d["boxes"]), len(own), len(ended), len(loots), loose_loot, loose_exp))
    levels = [(c[0] - t0, c[3]["Level"]) for c in d["calls"] if c[2] == "ChangePlayerLvlClinet"]
    print("- level-ups of the character: %s" % (", ".join("%.0f s -> %d" % x for x in levels) or "none"))

    def label(m):
        return "not seen" if m is None else "%d %s" % (m, monsters.get(m, "?"))

    groups = collections.defaultdict(list)
    for b in ended:
        groups[d["monster"].get(b.get("monster"), (None,))[0]].append(b)
    order = sorted(groups.items(), key=lambda x: -len(x[1]))
    print("\n### Per monster (own boxes)\n")
    print("| Monster | Boxes | Looted | Gold in a box | Gold amount | Exp per kill (count) |\n|---|---|---|---|---|---|")
    for m, bs in order:
        looted = [b for b in bs if "loot" in b]
        gold = [s[1] for b in looted for s in b["loot"]["slots"].values() if s and s[0] == "gold"]
        exp = collections.Counter(b["exp"] for b in bs if "exp" in b)
        print("| %s | %d | %s | %s | %s | %s |" % (
            label(m), len(bs), share(len(looted), len(bs)), share(len(gold), len(bs)), spread(gold),
            ", ".join("%d (%d)" % x for x in exp.most_common(8))))
    print("\n### Items received per monster\n\n| Monster | Item | Boxes with it |\n|---|---|---|")
    for m, bs in order:
        got = collections.Counter(s[1] for b in bs if "loot" in b for s in b["loot"]["slots"].values() if s and s[0] == "item")
        for num, k in got.most_common():
            print("| %s | %s | %s |" % (label(m), item_name(items, num), share(k, len(bs))))
    print("\nAmounts are not shown: ClientReceiveLoot carries the inventory slot as it is afterwards (a stack's new total).")
    holes = sum(sorted(l["slots"]) != list(range(len(l["slots"]))) for l in loots)
    unnamed = sum(s is None for l in loots for s in l["slots"].values())
    print("Pick-ups that skip a box slot (something was left inside): %d of %d; slots taken without a gold or item call: %d." % (
        holes, len(loots), unnamed))

    print("\n### Pick-up\n")
    switches = [(c[0], c[3]["IsStartHelper"]) for c in d["calls"] if c[2] == "ChangePlayerHelper" and c[4] == d["own_pawn"]]
    by = collections.defaultdict(list)
    for b in own:
        if "loot" in b:
            t = b["loot"]["t"]
            state = [on for at, on in switches if at <= t]
            pets = sum({"open": 1, "close": -1}[k] for at, k, _ in d["pets"] if at <= t)
            by["asked by the client (by hand)" if b["loot"]["asked"] else "without a request",
               "yes" if pets else "no", ("on" if state[-1] else "off") if state else "not switched yet"].append(
                t - b.get("death", b["open"]))
    print("| How | A Pet_C in view | Assistant | Seconds from the death to the pick-up |\n|---|---|---|---|")
    for key, times in sorted(by.items()):
        print("| %s | %s | %s | %s |" % (*key, spread(times)))
    print("\nWithout a request the character's auto-loot filter decides what is taken: %s" % (
        "; ".join("from %.0f s %s" % (t - t0, v) for t, v in d["filters"]) or "not seen in this recording"))
    print("\n### Full contents of the boxes opened by hand (no filter)\n\n| Monster | Boxes | Contents at the first opening |\n|---|---|---|")
    full = collections.defaultdict(list)
    for b in own:
        if "offer" in b:
            full[d["monster"].get(b.get("monster"), (None,))[0]].append(b["offer"])
    for m, offers in sorted(full.items(), key=lambda x: -len(x[1])):
        has = collections.Counter(num for o in offers for num in {i for i, _ in o})
        print("| %s | %d | empty %s; %s |" % (label(m), len(offers), share(sum(not o for o in offers), len(offers)), "; ".join(
            "%s %s" % (item_name(items, num), share(k, len(offers))) for num, k in has.most_common())))

    print("\n### Times (s)\n")
    print("- box never looted, opening to end: %s" % spread(
        [b["close"] - b["open"] for b in own if "loot" not in b and b.get("reason") == "Destroyed"]))
    print("- box looted, pick-up to end: %s" % spread(
        [b["close"] - b["loot"]["t"] for b in own if "loot" in b and b.get("reason") == "Destroyed"]))
    gone, back, died = collections.defaultdict(list), collections.defaultdict(list), {}
    marks = [(t, g, "death") for t, g in d["deaths"]] + [(t, g, "gone" if h else "back") for t, g, h in d["hidden"]]
    for t, g, what in sorted(marks):
        m = d["monster"].get(g, (None,))[0]
        if what == "death":
            died[g] = t
        elif g in died:
            (gone if what == "gone" else back)[m].append(t - died[g])
            if what == "back":
                del died[g]
    print("\n| Monster | Death to the body's end | Death to the respawn |\n|---|---|---|")
    for m in sorted(set(gone) | set(back), key=str):
        print("| %s | %s | %s |" % (label(m), spread(gone[m]), spread(back[m])))
    print("\nLong respawns are under-counted: the monster must stay in view from its death on.\n")


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("capture")
    p.add_argument("--build")
    p.add_argument("--premium", help="what was active, as text; printed above every table")
    p.add_argument("--monsters", help="monster-info.jsonl (id, name)")
    p.add_argument("--items", help="directory with dump_ram_ITEMBASE.jsonl and dump_ram_ITEMEXT_*.jsonl")
    p.add_argument("--bonus-from", type=float, help="count only boxes opened from this second of the session on")
    p.add_argument("--bonus-to", type=float)
    args = p.parse_args()
    layouts = Layouts()
    monsters, items = name_tables(args)
    sessions, objects = collections.defaultdict(list), {}
    for number, session, event in walk(args.capture):
        sessions[number].append(event)
        objects[number] = session
    if not sessions:
        raise Stop("no zone session with its login in the capture")
    for number, events in sessions.items():
        try:
            report(number, objects[number], events, args, layouts, monsters, items)
        except Stop as stop:
            print("## Session %d: NOT COUNTED: %s\n" % (number, stop))


if __name__ == "__main__":
    main()

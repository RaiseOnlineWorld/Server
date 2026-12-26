"""python test_drop_stats.py: the readers on synthetic frames, every rule of the statistics, one golden session.

The golden session needs the recording of 2026-12-12 (RO_RECORDINGS, default C:/riseonlinepoc); a missing
recording is a failure, never a skip. All addresses here are documentation or private ones."""

import collections
import json
import struct
import tempfile
import unittest
from pathlib import Path

import drop_exp
import drop_gate
import drop_gold
import drop_other
import drop_rates
import drop_session
import drop_tables as dt
import drop_values
import recordings
import zone_state
import zone_udp
from drop_session import GOLD
from layouts import Layouts
from loot_filter import lets_through
from zone_udp import NETWORK_VERSION, Bits, Short

PC, SERVER, HOME = b"\xc0\xa8\x01\x02", b"\xcb\x00\x71\x07", b"\xc0\xa8\x01\x09"
OPEN_FILTER = {"ItemKindList": list(range(1, 14)), "ItemClassList": [1, 2, 3], "IsCounteableLoot": True, "MinSellPrice": 0}


class Writer:
    """The mirror of zone_udp.Bits."""

    def __init__(self):
        self.v = self.n = 0

    def u(self, value, n):
        self.v |= value << self.n
        self.n += n
        return self

    def packed(self, value):
        while True:
            self.u((value & 127) << 1 | (value > 127), 8)
            value >>= 7
            if not value:
                return self

    def wrapped(self, value, maximum):
        got, mask = 0, 1
        while got + mask < maximum:
            bit = bool(value & mask)
            self.u(bit, 1)
            got += mask * bit
            mask <<= 1
        return self

    def text(self, value):
        raw = value.encode() + b"\0"
        self.u(len(raw), 32)
        return self.u(int.from_bytes(raw, "little"), 8 * len(raw))

    def bits(self):
        return Bits(self.v, self.n)

    def datagram(self, ends):
        self.u((1 << ends) - 1, ends)
        return self.v.to_bytes((self.n + 7) // 8, "little")


def handshake():
    return Writer().u(0, 5).u(1, 1).u(0, 17).u(0, 8).u(0, 8).u(NETWORK_VERSION, 32).datagram(1)


def packet(number, *bunches):
    w = Writer().u(0, 5).u(0, 1).u(0, 4).u(number, 28).u(0, 32).u(0, 16).u(0, 1)
    for channel, sequence, body, part in bunches:  # part: None, or 1 = first, 2 = last piece
        w.u(0, 1).u(0, 1).u(1, 1).packed(channel).u(0, 1).u(0, 1)
        w.u(part is not None, 1).wrapped(sequence, 1024)
        if part is not None:
            w.u(part & 1, 1).u(0, 1).u(part >> 1, 1)
        w.u(1, 1).packed(255).wrapped(body.n, 8192).u(body.v, body.n)
    return w.datagram(2)


def welcome(name):
    return Writer().u(1, 8).text("/Game/Maps/X/%s?a=1" % name).text("mode").text("")


def ip(src, dst, data, fragment=0):
    udp = struct.pack(">HHHH", *(50000 if a == PC else 7000 for a in (src, dst)), 8 + len(data), 0) + data
    return struct.pack(">BBHHHBBH4s4s", 0x45, 0, 20 + len(udp), 0, fragment, 64, 17, 0, src, dst) + udp


def pcap(frames, link=1):
    head = b"\0" * 12 + b"\x08\x00" if link == 1 else b"\x02\0\0\0"
    out = struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, link)
    for i, one in enumerate(frames):
        out += struct.pack("<IIII", 1000 + i, 0, len(head + one), len(head + one)) + head + one
    return out


def pcapng(frames):
    def block(kind, body):
        body += b"\0" * (-len(body) % 4)
        return struct.pack("<II", kind, len(body) + 12) + body + struct.pack("<I", len(body) + 12)

    out = block(0x0A0D0D0A, struct.pack("<IHHq", 0x1A2B3C4D, 1, 0, -1)) + block(1, struct.pack("<HHI", 101, 0, 0))
    for i, one in enumerate(frames):
        stamp = (1000 + i) * 10**6
        out += block(6, struct.pack("<IIIII", 0, stamp >> 32, stamp & 0xFFFFFFFF, len(one), len(one)) + one)
    return out


def written(data):
    folder = tempfile.TemporaryDirectory()
    path = Path(folder.name) / "x.pcap"
    path.write_bytes(data)
    return folder, path


def login(server, name="L_Test"):
    return [ip(PC, server, handshake()), ip(server, PC, packet(1, (0, 1, welcome(name), None))),
            ip(server, PC, packet(2, (0, 2, Writer().u(5, 400), None)))]


class Frames(unittest.TestCase):
    def read(self, data):
        folder, path = written(data)
        with folder:
            return list(zone_udp.udp_datagrams(path))

    def test_both_file_forms_give_the_same_datagrams(self):
        frames = login(SERVER)
        a, b = self.read(pcap(frames)), self.read(pcapng(frames))
        self.assertEqual([x[2:] for x in a], [x[2:] for x in b])
        self.assertEqual([round(x[1], 6) for x in a], [1000, 1001, 1002])
        self.assertEqual([round(x[1], 6) for x in b], [1000, 1001, 1002])
        self.assertEqual([x[2:] for x in self.read(pcap(frames, link=0))], [x[2:] for x in a])

    def test_a_file_cut_inside_a_frame_keeps_what_is_whole(self):
        for data in (pcap(login(SERVER)), pcapng(login(SERVER))):
            self.assertEqual(len(self.read(data[:-5])), 2)

    def test_a_fragment_is_not_a_datagram(self):
        self.assertEqual(self.read(pcap([ip(PC, SERVER, handshake(), fragment=1)])), [])

    def walk(self, frames):
        folder, path = written(pcap(frames))
        opened = []
        with folder:
            self.assertEqual(list(zone_udp.walk(path, opened=lambda n, s: opened.append(s) or True)), [])
        return opened

    def test_the_welcome_names_the_map_also_in_parts(self):
        body, cut = welcome("L_Test").bits(), 80
        first, rest = Bits(body.v & (1 << cut) - 1, cut), Bits(body.v >> cut, body.n - cut)
        whole = [packet(1, (0, 1, body, None))]
        parts = [packet(1, (0, 1, first, 1)), packet(2, (0, 2, rest, 2))]
        for sent in (whole, parts):
            got = self.walk(login(SERVER)[:1] + [ip(SERVER, PC, x) for x in sent])
            self.assertEqual([(s.map, s.problems) for s in got], [("L_Test", {})])

    def test_a_repeated_datagram_counts_once(self):
        frames = login(SERVER)
        self.assertEqual([s.datagrams for s in self.walk(frames + frames[1:])], [3])


class Files(unittest.TestCase):
    def read(self, frames):
        folder, path = written(pcap(frames))
        with folder:
            return drop_session.read_file(path)

    def test_our_own_server_is_never_counted(self):
        got = self.read(login(HOME))["sessions"]
        self.assertEqual([(s["server"], s["counted"], s["why"]) for s in got],
                         [("own", False, "server on this PC or in the home network")])

    def test_the_proxy_copy_of_an_official_session_is_named(self):
        got = self.read(login(SERVER) + login(HOME))["sessions"]
        self.assertEqual([s["why"] for s in got if s["server"] == "own"],
                         ["copy of an official session through the local proxy"])

    def test_an_official_login_without_loot_says_so(self):
        got = self.read(login(SERVER))
        self.assertFalse(any(s["counted"] for s in got["sessions"]))
        self.assertEqual(got["notes"], ["1 official logins gave no content"])

    def test_a_file_without_a_session_says_why(self):
        self.assertEqual(self.read([])["notes"], ["no UDP datagram in the file"])
        self.assertEqual(self.read([ip(PC, SERVER, b"\0")])["notes"], ["no zone login in the file"])

    def test_the_run_stops_when_a_file_is_silent(self):
        good = {"name": "a", "sessions": [], "notes": ["reason"]}
        recordings.check_reasons([good, {"name": "b", "same_as": "a"}])
        for sessions in ([], [{"counted": False}]):
            with self.assertRaises(SystemExit):
                recordings.check_reasons([good, {"name": "c", "sessions": sessions, "notes": []}])

    def test_private_addresses(self):
        for address in (PC, HOME, b"\x7f\0\0\1", b"\x0a\1\1\1", b"\xac\x10\1\1", b"\xe0\0\0\1"):
            self.assertFalse(drop_session.is_public(address))
        for address in (SERVER, b"\xac\x20\1\1", b"\xc0\xa9\1\1"):
            self.assertTrue(drop_session.is_public(address))


class Build(unittest.TestCase):
    """The build is found by a strict fit of the calls, not by the date."""

    def event(self, t, index, count, cut=0):
        kind = {p["name"]: p["type"] for p in Layouts().rpcs[dt.PAWN, "ChangeExpClinet"]["params"]}
        self.assertEqual(list(kind), ["iExp"])
        value = Writer().u(1, 1).u(45, {"i32": 32, "i64": 64}[kind["iExp"]])
        w = Writer().wrapped(index, count + 1).packed(value.n).u(value.v, value.n)
        return {"kind": "fields", "cls": dt.PAWN, "s2c": True, "t": t, "frame": t, "own": True, "open": False,
                "actor": {"guid": 8}, "guid": 8, "bits": Bits(w.v, w.n - cut)}

    def test_each_build_is_recognised(self):
        for name in ("2026-12-04", "2026-12-17"):
            count, names = dt.build(name)[dt.PAWN]
            index = next(i for i, n in names.items() if n == "ChangeExpClinet")
            events = [self.event(1, index, count), self.event(2, index, count)]
            got, d = dt.choose_build(events, drop_session.argparse_none(), Layouts())
            self.assertEqual((got, [c[3]["iExp"] for c in d["calls"]]), (name, [45, 45]))

    def test_calls_no_build_reads_stop(self):
        count, _ = dt.build("2026-12-04")[dt.PAWN]
        with self.assertRaises(dt.Stop):
            dt.choose_build([self.event(1, 77, count, cut=3)], drop_session.argparse_none(), Layouts())


class Blocks(unittest.TestCase):
    def test_calls_behind_the_properties_are_read_too(self):
        w = Writer().u(0, 1).packed(63).u(7, 32).packed(0)
        table = {dt.NPC: {63: ("hp", "i32", None)}}
        event = {"kind": "props", "own": True, "cls": dt.NPC, "bits": w.bits()}
        self.assertEqual(list(dt.with_calls([event], Layouts(), table)), [event])
        event = {**event, "bits": w.u(0b1011, 4).bits()}
        parts = list(dt.with_calls([event], Layouts(), table))
        self.assertEqual([(p["kind"], p["bits"].n) for p in parts], [("props", w.n), ("fields", 4)])


class Gaps(unittest.TestCase):
    """A recording that was stopped and went on is one session with a hole."""

    def test_joined_files_are_one_session_with_one_gap(self):
        frames = login(SERVER)
        (a, first), (b, second) = written(pcap(frames[:2])), written(pcap(frames[2:]))
        with a, b:
            opened = []
            got = list(zone_udp.walk([first, second], opened=lambda n, s: opened.append(s) or True))
            self.assertEqual([(e["kind"], e["t"]) for _, _, e in got], [("gap", 1001)])
            self.assertEqual([(s.map, s.datagrams) for s in opened], [("L_Test", 3)])

    def test_after_a_gap_only_the_players_channels_stay_and_numbers_start_anew(self):
        s = zone_udp.Session(1, 2)
        s.actors = {3: {"guid": 1, "archetype": "Default__ModularPlayerCharacter_C"}, 4: {"guid": 2, "archetype": "Default__BP_NPC_Base_C"}}
        s.side[True].accept(3, 1000)
        s.gap(1, 1)
        self.assertEqual(list(s.actors), [3])
        self.assertTrue(s.side[True].accept(3, 100))

    def test_boxes_and_totals_end_at_the_gap(self):
        def gold(t, amount, total):
            return (t, t, "ChangeGoldClinetSend", {"TypeValue": 3, "newGold": amount, "CurrentGold": total}, 1)
        gap = (3, 3, "gap", {}, None)
        self.assertEqual(dt.check_totals({"calls": [gold(1, 5, 5), gold(2, 5, 10), gap, gold(4, 5, 99), gold(5, 1, 100)]}),
                         {"gold": 2, "exp": 0})
        with self.assertRaises(Short):
            dt.check_totals({"calls": [gold(1, 5, 5), gold(4, 5, 99)]})
        d = {"calls": [gap], "deaths": [(1, "g"), (5, "h")], "hidden": [(4, "g", False), (6, "h", True)], "monster": {"g": (7, 1), "h": (7, 1)}}
        self.assertEqual(drop_session.respawns(d), [[7, None, None], [7, 1, None]])

    def test_a_tcp_stream_goes_on_after_a_hole(self):
        f = zone_state.facts()
        def frame(body):
            return struct.pack(">H", f["tcp.frame.stx"]) + struct.pack("<H", len(body)) + body + b"\0" + struct.pack(">H", f["tcp.frame.etx"])
        got = []
        s = zone_state.Stream(f, lambda payload, ciphered, t: got.append(payload))
        s.segment(10, True, 0, b"")
        whole = frame(b"one") + frame(b"two")
        s.segment(11 + 5, False, 0, whole[5:])
        s.segment(11, False, 0, whole[:5])
        self.assertEqual(got, [b"one", b"two"])
        s.lost()
        s.segment(9000, False, 0, b"\0rest" + frame(b"three")[3:] + frame(b"four"))
        self.assertEqual(got[2:], [b"four"])

    def test_copies_of_other_files_are_left_out(self):
        for name, want in (("official-drop-backup-1_00001_20260101000000.pcapng", True), ("official-drop-all-MERGED.pcapng", True),
                           ("official-drop-all-1_00001_20260101000000.pcapng", False)):
            self.assertIs(bool(recordings.LEFT_OUT.match(name)), want)

    def test_files_of_one_recording_are_found_by_name(self):
        names = ["a_00001_20260101000000.pcapng", "b_00001_20260101000000.pcapng", "a_00001_20260101000500.pcapng", "c.pcap"]
        self.assertEqual([[p.name for p in x] for x in recordings.joined([Path(n) for n in names])],
                         [[names[0], names[2]], [names[1]], [names[3]]])


def item(number, kind=11, cls=0, extension=1, countable=0, quality=1):
    return {"item_id": number, "kind": kind, "class": cls, "extension_number": extension, "countable": countable,
            "item_class": quality}


class Filter(unittest.TestCase):
    def test_gold_and_the_open_filter(self):
        self.assertIs(lets_through({**OPEN_FILTER, "ItemKindList": [1]}, item(GOLD, kind=0)), True)
        self.assertIs(lets_through(OPEN_FILTER, item(1)), True)
        self.assertIs(lets_through({**OPEN_FILTER, "ItemKindList": []}, item(1)), True)

    def test_class_countable_and_price(self):
        self.assertIs(lets_through(OPEN_FILTER, item(1, quality=9)), False)
        self.assertIs(lets_through({**OPEN_FILTER, "IsCounteableLoot": False}, item(1, countable=1)), False)
        self.assertIs(lets_through(OPEN_FILTER, item(1, countable=1, quality=9)), True)
        self.assertIsNone(lets_through({**OPEN_FILTER, "MinSellPrice": 5}, item(1)))
        self.assertIsNone(lets_through(OPEN_FILTER, None))
        self.assertIsNone(lets_through(None, item(1)))

    def test_groups(self):
        cases = ((1, {"kind": 11}, True), (1, {"kind": 230}, False), (2, {"kind": 230}, True), (3, {"kind": 61}, True),
                 (4, {"kind": 93}, True), (4, {"kind": 95}, False), (13, {"kind": 93}, False), (13, {"kind": 190}, True),
                 (13, {"kind": 97}, True), (13, {"kind": 11, "extension": 22}, True), (5, {"kind": 210, "cls": 1}, True),
                 (5, {"kind": 210, "cls": 2}, False), (6, {"kind": 11, "cls": 0}, True), (8, {"kind": 11, "cls": 0}, False),
                 (8, {"kind": 11, "cls": 7}, True), (9, {"kind": 230, "cls": 3}, True), (10, {"kind": 180, "cls": 9}, True),
                 (11, {"kind": 240, "cls": 12}, True), (12, {"kind": 61, "cls": 0}, True))
        for group, row, want in cases:
            with self.subTest(group=group, row=row):
                got = lets_through({**OPEN_FILTER, "ItemKindList": [group]}, item(1, **row))
                self.assertIs(got, want)


class Boxes(unittest.TestCase):
    def test_the_view_of_a_box(self):
        by_pet = {"loot": {"t": 5, "asked": False, "slots": {0: ("gold", 9), 1: ("item", 7, 2)}}}
        self.assertEqual(drop_session.contents(by_pet), ("filtered", {7: 2}, 9))
        self.assertEqual(drop_session.contents({}), ("unknown", {}, None))
        self.assertEqual(drop_session.contents({"offer": [(GOLD, 9), (7, 2)], "offer_t": 1}), ("full", {7: 2}, 9))
        self.assertEqual(drop_session.contents({"offer": [], "offer_t": 1}), ("full", {}, None))

    def test_the_window_shows_gold_before_the_premium_and_the_paid_amount_wins(self):
        window = {"offer": [(GOLD, 30), (7, 2)], "offer_t": 1}
        self.assertEqual(drop_session.contents(window), ("full", {7: 2}, 30))
        self.assertFalse(drop_session.is_paid(window))
        paid = {**window, "loot": {"t": 2, "asked": True, "slots": {0: ("gold", 54)}}}
        self.assertEqual((drop_session.contents(paid), drop_session.is_paid(paid)), (("full", {7: 2}, 54), True))

    def test_what_was_taken_before_the_opening_belongs_to_the_full_view(self):
        box = {"loot": {"t": 1, "asked": False, "slots": {0: ("gold", 9), 1: ("item", 7, 1)}}, "offer": [(8, 3)], "offer_t": 2}
        self.assertEqual(drop_session.contents(box), ("full", {7: 1, 8: 3}, 9))

    def test_amounts_come_from_the_growth_of_the_stack(self):
        def got(slot, number, total):
            return (0, 0, "ClientReceiveLoot", {"NewItem": {"ItemNum": number, "Amount": total, "SlotNumber": slot}}, 0)

        calls = [got(0, 7, 41), got(0, 7, 42), got(1, 8, 1), got(2, 9, 5), got(0, 7, 40)]
        self.assertEqual(drop_session.amounts(calls, {0: (7, 39)}), {0: 2, 1: 1, 2: 1, 3: None, 4: None})

    def test_a_quest_reward_is_not_loot(self):
        def received(frame, number):
            return (frame, frame, "ClientReceiveLoot", {"Picket": True, "NewItem": {"ItemNum": number, "Amount": 1}}, 1)

        def loot(*calls):
            return [x["slots"] for x in dt.pick_ups({"calls": list(calls), "boxes": {}, "monster": {}})]

        slot = (3, 3, "DropItemSucces", {"slot": 1}, 1)
        self.assertEqual(loot(received(2, 77), slot), [{1: None}])
        self.assertEqual(loot(received(2, 77), received(3, 5), slot), [{1: ("item", 5, 1)}])

    def link(self, boxes, loot_times):
        d = {"calls": [], "monster": {"m": (52001, 20), "n": (52002, 20)}, "own_pawn": 1,
             "boxes": {i: {"guid": i, "owner": "me", **b} for i, b in enumerate(boxes)}}
        for t in loot_times:
            d["calls"] += [(t, t, "ChangeGoldClinetSend", {"TypeValue": 3, "newGold": 5, "CurrentGold": 5}, 1),
                           (t, t, "DropItemSucces", {"slot": None}, 1)]
        own, _, loose, _ = dt.link(d, "me")
        return [b["loot"]["t"] if "loot" in b else None for b in own], loose

    def test_a_pet_may_loot_before_the_box_is_announced(self):
        box = {"open": 10.1, "close": 40.05, "reason": "Destroyed", "monster": "m"}
        self.assertEqual(self.link([box], [10.0]), ([10.0], 0))

    def test_boxes_of_one_monster_may_stand_for_each_other_but_not_of_two(self):
        gone = {"open": 1, "close": 30, "reason": "Relevancy"}
        self.assertEqual(self.link([{**gone, "monster": "m"}, {**gone, "monster": "m"}], [5, 6])[1], 0)
        self.assertEqual(self.link([{**gone, "monster": "m"}, {**gone, "monster": "n"}], [5]), ([None, None], 1))


def session(**more):
    return {"file": "f", "number": 0, "id": "f #0", "counted": True, "server": "official", "sketch": [1, 2], "datagrams": 10,
            "level": 15, "levels": [], "received": [], "attempts": {}, "premium": 4, "build": "b", "start": "2026-01-02 10:00", "filters": [[0, OPEN_FILTER]], "boxes": [],
            "exp_without_box": [], "respawns": [], "monster_levels": {}, **more}


def box(t=1, monster=5, view="full", items=(), gold=9, exp=None, own=True):
    return {"t": t, "killed": t, "monster": monster, "view": view, "items": [list(i) for i in items], "gold": gold, "gold_paid": True,
            "exp": exp, "own": own, "slots": [0], "life": None}


class FakeContent:
    monsters = {5: {"level": 5, "maximum_gold_drop_level": 15, "experience": 20, "money": 100}}
    items = {7: item(7), 8: item(8, quality=9)}
    premium = {0: {"drop_percent": 0, "noah_percent": 0}, 4: {"drop_percent": 20, "noah_percent": 80}}
    slots = {5: [{"slot_number": 1, "item_id": 7, "drop_group_id": None, "drop_rate": 5000},
                 {"slot_number": 2, "item_id": None, "drop_group_id": 3, "drop_rate": 1000}]}

    def members(self, slot):
        return {7: 1.0} if slot["item_id"] else {8: 0.5, 9: 0.5}

    def chances(self, monster):
        return {7: 0.5, 8: 0.05, 9: 0.05} if monster == 5 else {}

    def exp_percent(self, premium, level):
        return 0

    def monster_name(self, monster):
        return str(monster)


class Rates(unittest.TestCase):
    def test_wilson(self):
        for k, n, low, high in ((0, 10, 0.0, 0.2775), (5, 10, 0.2366, 0.7634), (10, 10, 0.7225, 1.0)):
            got = drop_rates.wilson(k, n)
            self.assertAlmostEqual(got[0], low, 4)
            self.assertAlmostEqual(got[1], high, 4)
        self.assertEqual(drop_rates.wilson(0, 0), (0.0, 1.0))

    def test_the_boxes_needed(self):
        self.assertEqual(drop_rates.boxes_needed(0.2, 0.25), 246)
        self.assertIsNone(drop_rates.boxes_needed(0))

    def test_each_item_has_the_denominator_it_could_be_seen_in(self):
        boxes = [box(items=[(8, 1)]), box(items=[(7, 2)], view="filtered"), box(view="filtered"), box(view="unknown", gold=None)]
        found, *_ = drop_rates.groups([session(boxes=boxes)], FakeContent())
        rows = {r["item"]: r for r in drop_rates.item_rows(found[5, 4, "b"], FakeContent())}
        self.assertEqual((rows[7]["boxes_with"], rows[7]["boxes_seeable"]), (1, 3))
        self.assertEqual((rows[8]["boxes_with"], rows[8]["boxes_seeable"]), (1, 1))  # class 9 is filtered out
        self.assertEqual((rows[9]["boxes_with"], rows[9]["boxes_seeable"]), (0, 1))  # unknown item: only full views
        self.assertAlmostEqual(rows[7]["ours_with_premium"], 0.6)
        self.assertAlmostEqual(rows[7]["derived_rate"], 1 / 3 / 1.2)
        self.assertEqual(rows[7]["amounts"], {2: 1})

    def test_one_find_is_never_called_outside(self):
        for hits, want in ((1, "one find"), (5, "outside")):
            many = [box(items=[(8, 1)])] * hits + [box()] * (9 - hits)
            found, *_ = drop_rates.groups([session(boxes=many)], FakeContent())
            rows = {r["item"]: r for r in drop_rates.item_rows(found[5, 4, "b"], FakeContent())}
            self.assertEqual(rows[8]["verdict"], want)

    def test_premiums_and_other_players_are_kept_apart(self):
        a = session(boxes=[box(), box(own=False, view="unknown", gold=None)])
        b = session(premium=0, sketch=[9], boxes=[box()])
        found, *_ = drop_rates.groups([a, b], FakeContent())
        self.assertEqual({k: g.kills() for k, g in found.items()}, {(5, 4, "b"): 1, (5, 0, "b"): 1})
        self.assertEqual(drop_rates.world_rows([a])[5]["boxes_other"], 1)

    def test_a_session_recorded_twice_counts_once(self):
        a, b, c = session(), session(file="g", sketch=[2, 3], datagrams=99), session(file="h", sketch=[7])
        drop_rates.dedupe([a, b, c])
        self.assertEqual([s["counted"] for s in (a, b, c)], [False, True, True])
        self.assertEqual(a["why"], "the same session as g #0")

    def test_the_slot_model_counts_pairs_and_group_doubles(self):
        boxes = [box(items=[(7, 1), (8, 1)]), box(items=[(8, 1), (9, 1)]), box(), box()]
        found, *_ = drop_rates.groups([session(boxes=boxes)], FakeContent())
        got = drop_rates.slot_model(found.values(), FakeContent())
        self.assertEqual((got["pairs_observed"], got["pairs_expected"]), (1, 4 * 0.25 * 0.5))
        self.assertEqual(got["group_doubles"], [(5, 2, 2)])

    def test_the_official_table_is_compared_with_its_premium(self):
        boxes = [box(items=[(7, 1)])] * 18 + [box()] * 82
        found, *_ = drop_rates.groups([session(boxes=boxes)], FakeContent())
        got = drop_rates.official_check([{"monster": 1, "items": [7, 0], "rates": [1500, 0]}], found.values(), FakeContent())
        self.assertEqual([(r["k"], r["n"], round(r["with_premium"], 4), r["inside"]) for r in got], [(18, 100, 0.18, True)])


class Gate(unittest.TestCase):
    def groups(self, *boxes, levels=((10, 40), (20, 41), (30, 42))):
        s = session(boxes=list(boxes), levels=[list(x) for x in levels], level=30, monster_levels={"5": 12})
        return drop_rates.groups([s], FakeContent())

    def test_a_kill_has_the_level_before_its_own_level_up(self):
        s = session(level=30, levels=[[10, 31]])
        self.assertEqual([drop_rates.level_at(s, t) for t in (9, 10, 10.1)], [30, 30, 31])

    def test_kills_behind_the_gate_leave_numerator_and_denominator(self):
        found, behind, findings, gates = self.groups(
            box(t=15), box(t=25, items=[(7, 1)]), box(t=35, gold=None, items=[(7, 1)]), box(t=36, gold=None),
            box(t=37, gold=None, view="unknown"))
        self.assertEqual(gates[5, "b"], {"last_gold": 41, "first_none": 42, "how": "measured"})
        self.assertEqual((found[5, 4, "b"].kills(), len(behind), len(findings)), (2, 3, 0))

    def test_a_box_that_vanished_shows_the_gate_too(self):
        gone = {**box(t=35, gold=None, view="unknown"), "life": 0.3}
        found, behind, findings, gates = self.groups(box(t=25), gone)
        self.assertEqual((gates[5, "b"]["first_none"], len(behind), len(findings)), (42, 1, 0))

    def test_no_gold_before_the_gate_is_a_finding_and_stays(self):
        found, behind, findings, _ = self.groups(box(t=5, gold=None), box(t=15))
        self.assertEqual((found[5, 4, "b"].kills(), len(behind), len(findings)), (2, 0, 1))

    def test_without_any_gold_the_gap_rule_decides(self):
        for level, want in ((42, (0, 1)), (43, (1, 0))):  # monster level 12 + 30
            _, behind, findings, _ = self.groups(box(t=5, gold=None), levels=((1, level),))
            self.assertEqual((len(behind), len(findings)), want)

    def test_a_box_that_vanishes_at_once_is_told_from_one_nobody_took(self):
        cases = (("unknown", 0.4, True), ("unknown", 29.9, False), ("unknown", None, False), ("full", 0.4, False))
        for view, life, want in cases:
            self.assertIs(drop_gate.vanished({"view": view, "life": life}), want)

    def test_the_gold_limit_is_bounded_by_what_was_seen(self):
        def kill(level, gold, view="full", life=None):
            return {**box(gold=gold, view=view), "life": life, "level": level, "build": "b", "start": "2026-12-22 20:00"}
        cases = (([kill(56, 9), kill(57, None)], (56, 56, "good")), ([kill(40, 9), kill(42, None, "unknown", 0.3)], (40, 41, "rough")),
                 ([kill(40, 9), kill(42, None, "unknown", 29.9)], (40, None, "only seen")))
        for kills, want in cases:
            (row,) = drop_gate.limit_rows(kills, {5: 12}, FakeContent())
            self.assertEqual((row["value"], row["high"], row["confidence"]), want)
            self.assertTrue(row["ours_contradicted"])
        self.assertEqual(drop_gate.limit_rows([kill(57, None)], {}, FakeContent()), [])

    def test_our_rule(self):
        cases = ((42, 0, True), (43, 0, False), (23, 22, False), (22, 22, True), (None, 0, None))
        for character, column, want in cases:
            self.assertIs(drop_gate.our_rule(character, 12, column), want)


class Exp(unittest.TestCase):
    def test_the_band_and_the_half(self):
        self.assertEqual([drop_exp.band(d) for d in (-5, 7, 8, 9, 10, 19, 20, 60)], [100, 100, 75, 75, 50, 50, 25, 25])
        self.assertEqual([drop_exp.reduced(b, p) for b, p in ((30, 75), (55, 50), (71, 50), (53, 75))], [22, 28, 36, 40])

    def test_a_base_must_hold_for_both_ways_to_round_a_half(self):
        self.assertEqual(drop_exp.either_way({30}, [(9, 800, 198), (10, 800, 135)]), set())  # 22.5: 22 or 23
        self.assertEqual(drop_exp.either_way({55}, [(9, 800, 369), (10, 800, 252)]), {55})
        self.assertEqual(drop_exp.either_way({71}, [(9, 800, 477), (10, 800, 324)]), {71})

    def test_an_extra_that_changes_is_found_and_a_foreign_amount_is_left_over(self):
        kills = [(1, "a", 9, 500, 198), (2, "a", 10, 500, 135), (3, "b", 9, 500, 369), (4, "b", 10, 500, 252),
                 (5, "c", 5, 500, 2304), (6, "c", 6, 500, 2355), (7, "c", 6, 500, 700), (8, "c", 8, 500, 1766)]
        known, stretches, missed = drop_exp.solve(kills)
        self.assertEqual((known["a"], known["b"], known["c"]), ({30}, {55}, {256}))
        self.assertEqual((stretches, missed), ([(1, 300), (6, 320)], [(7, "c", 6, 500, 700)]))


class Other(unittest.TestCase):
    """Items that did not come out of a monster's box."""

    def got(self, t, number, frame=None):
        return (t, frame or t, "ClientReceiveLoot", {"NewItem": {"ItemNum": number, "Amount": 2}}, 1)

    def test_an_item_counts_for_the_last_request_before_it(self):
        calls = [self.got(5, 7), self.got(8, 8), self.got(9, 9), (9, 9, "DropItemSucces", {"slot": 0}, 1), self.got(50, 6)]
        social = [(4, 4, "Server_PossesObject", {"PossesObject": 3})]
        rows = drop_other.received(calls, social, [(7, "TurnInQuest"), (7.5, "LootItem")], {3: "Tree_C"}, 0)
        self.assertEqual([(r["item"], r["amount"], r["cause"], r["node"]) for r in rows],
                         [(7, 2, "gathering", "Tree_C"), (8, 2, "quest", None), (6, 2, "no request", None)])

    def test_yields_have_the_attempts_as_their_number(self):
        content = FakeContent()
        content.item_name = str
        s = session(attempts={"gathering": {"Tree_C": 4, "Rock_C": 2}},
                    received=[{"t": 1, "item": 7, "amount": a, "cause": "gathering", "node": "Tree_C", "asked": None} for a in (2, 3, None)])
        rows = drop_values.other_rows([s], content)
        self.assertEqual([(r["from"], r["times"], r["attempts"], r.get("share_pct"), r.get("pieces_min"), r.get("pieces_max")) for r in rows],
                         [("Tree_C", 3, 4, 75.0, 2, 3), ("Rock_C", 0, 2, None, None, None)])

    def test_attempts_are_counted_with_and_without_a_yield(self):
        social = [(1, 1, "Server_PossesObject", {"PossesObject": 3}), (2, 2, "Server_PossesObject", {"PossesObject": 3}),
                  (3, 3, "Server_ExchangeItemRun", {"RequiredItemID": 77, "pTargetNpc": None})]
        self.assertEqual(drop_other.attempts(social, {3: "Tree_C"}), {"gathering": {"Tree_C": 2}, "exchange or chest": {"77": 1}})


class Gold(unittest.TestCase):
    def test_the_amounts_of_a_small_money(self):
        self.assertEqual(sorted(drop_gold.possible(10, 0)), [7, 8, 9, 10])
        self.assertEqual((min(drop_gold.possible(100, 80)), max(drop_gold.possible(100, 80))), (127, 196))
        self.assertAlmostEqual(sum(drop_gold.possible(37, 80).values()), 1)

    def test_only_a_money_that_gives_every_amount_stays(self):
        self.assertEqual([m for m, _ in drop_gold.fits((12, 18), 80)], [11, 10])
        self.assertEqual(drop_gold.fits((12, 100), 80), [])
        self.assertEqual(drop_gold.fits((), 80), [])

    def test_window_amounts_are_read_without_the_premium(self):
        self.assertEqual(drop_gold.fits((54, 86, 30), 80), [])
        both = [m for m, _ in drop_gold.fits((54, 86), 80, (30, 48))]
        self.assertEqual((min(both), max(both)), (39, 42))


class Values(unittest.TestCase):
    def test_equal_chances(self):
        self.assertTrue(drop_values.equal([(5, 50), (6, 50)])[0])
        self.assertFalse(drop_values.equal([(1, 50), (25, 50)])[0])
        self.assertTrue(drop_values.equal([(0, 5), (0, 9)])[0])

    def test_one_monster_against_the_others(self):
        self.assertAlmostEqual(drop_values.against_rest(0, 5, 5, 10), 2 / 252)
        self.assertEqual(drop_values.against_rest(3, 9, 3, 9), 1.0)

    def test_an_item_in_two_slots_is_counted_once_and_gets_no_chance(self):
        found, *_ = drop_rates.groups([session(boxes=[box(items=[(7, 1)])] * 9)], FakeContent())
        content = FakeContent()
        content.item_name = str
        content.slots = {5: [{"slot_number": n, "item_id": 7, "drop_group_id": None, "drop_rate": 1} for n in (1, 2)]}
        rows = drop_values.chance_rows(list(found.values()), content, [])
        self.assertEqual([(r["times_dropped"], r["boxes_counted"], r["chance_10000"], r["confidence"]) for r in rows],
                         [(9, 9, None, "only seen")] * 2)

    def test_a_published_list_fills_equal_slots_in_order_and_forgets_nothing(self):
        content = FakeContent()
        content.item_name = str
        content.slots = {5: [{"slot_number": n, "item_id": i, "drop_group_id": None} for n, i in ((1, 7), (2, 7), (3, 9))]}
        table = {"monster": 5, "items": [7, 7], "rates": [5000, 2000], "date": "d", "build": "b", "source": "notes"}
        rows = drop_values.official_rows([table], content)
        self.assertEqual([(r["slot_number"], r["chance_10000"], r["confidence"]) for r in rows],
                         [(1, 5000, "official table"), (2, 2000, "official table"), (3, None, "not seen")])
        self.assertTrue(all(len(t["items"]) == len(t["rates"]) and t["source"] for t in drop_values.published()))

    def test_exp_from_before_the_patch_is_outdated_only_where_it_changed(self):
        cases = (("2026-12-12 17:46", "L_HaddarLighlands", True), ("2026-12-22 20:11", "L_HaddarLighlands", False),
                 ("2026-12-12 17:36", "L_Dorion", False))
        for start, name, want in cases:
            self.assertIs(drop_values.outdated({"start": start, "map": name}), want)

    def rows(self, hits, boxes, official=(), start="2027-01-02 10:00"):
        many = [box(items=[(7, 1)])] * hits + [box()] * (boxes - hits)
        found, *_ = drop_rates.groups([session(boxes=many, start=start)], FakeContent())
        content = FakeContent()
        content.item_name = str
        content.slots = {5: [{"slot_number": 2, "item_id": 7, "drop_group_id": None, "drop_rate": 5000}]}
        return drop_values.chance_rows(list(found.values()), content, official)[0]

    def test_the_premium_is_taken_out_and_the_confidence_is_named(self):
        r = self.rows(18, 100)
        self.assertEqual((r["drop_table_id"], r["slot_number"], r["chance_10000"], r["measured_pct"]), (5, 2, 1500, 18.0))
        for hits, want in ((0, "not seen"), (1, "only seen"), (4, "rough"), (18, "rough")):
            self.assertEqual(self.rows(hits, 100)["confidence"], want)
        self.assertIsNone(self.rows(0, 100)["chance_10000"])
        self.assertEqual(self.rows(60, 300)["confidence"], "good")  # the interval is narrow enough

    def test_before_the_patch_only_the_official_table_makes_a_chance_good(self):
        for rate, want in ((1500, "good"), (4000, "rough")):
            self.assertEqual(self.rows(60, 300, start="2026-12-12 10:00", official=[{"monster": 9, "items": [7], "rates": [rate], "date": "d", "build": "b"}])["confidence"], want)

    def test_a_row_names_its_origin_and_the_official_reply_is_exact(self):
        r = self.rows(18, 100)
        self.assertEqual((r["capture_dates"], r["builds"], r["premium"]), ("2027-01-02", "b", "type 4: +20 % drop"))
        content = FakeContent()
        content.item_name = str
        rows = drop_values.official_rows([{"monster": 5, "items": [0, 7], "rates": [0, 1500], "date": "d", "build": "b"}], content)
        self.assertEqual([(x["slot_number"], x["official_slot"], x["item_id"], x["drop_group_id"], x["chance_10000"]) for x in rows],
                         [(1, 2, None, 7, 1500), (2, None, None, 3, 0)])  # numbers up to 1,000,000 name a group


class Golden(unittest.TestCase):
    """The longest session of 2026-12-12: numbers only."""

    def test_the_session_of_december_12(self):
        path = recordings.PROTOTYPE / "captures/phase3-official-20261212-173003_00001_20261212173003.pcapng"
        self.assertTrue(path.is_file(), "the golden recording is missing")
        got = [s for s in drop_session.read_file(path)["sessions"] if s["counted"]]
        self.assertEqual(len(got), 5)
        s = max(got, key=lambda x: x["datagrams"])
        own = [b for b in s["boxes"] if b["own"]]
        self.assertEqual((s["build"], s["map"], s["zone"], s["level"], s["premium"], s["datagrams"]),
                         ("2026-12-04", "L_HaddarLighlands", 3000, 82, 0, 107637))
        self.assertEqual(s["checked"], {"gold": 16, "exp": 18})
        self.assertEqual((len(s["boxes"]), len(own), s["pickups"], s["pickups_without_box"]), (78, 18, 17, 0))
        self.assertEqual(collections.Counter((b["monster"], b["exp"]) for b in own), {(70002, 4692): 17, (70003, 11956): 1})
        gold = [b["gold"] for b in own if b["gold"]]
        self.assertEqual((len(gold), min(gold), max(gold)), (17, 1164, 1573))
        json.dumps(got)  # a masked text could not be written


if __name__ == "__main__":
    unittest.main()

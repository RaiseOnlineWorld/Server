"""python -m unittest discover -s tools/recording-pipeline: the driver's own rules, on made-up files."""

import json
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "drop-tables"), str(HERE.parent / "capture-inventory")]

import new_recording  # noqa: E402
import recordings  # noqa: E402
import rule_check  # noqa: E402
import summary  # noqa: E402
import zone_udp  # noqa: E402

RING = "a_%05d_2026122320%02d00.pcapng"


def pcap(times):
    out = struct.pack("<IHHiIII", 0xA1B2C3D4, 2, 4, 0, 0, 65535, 101)
    for t in times:
        out += struct.pack("<IIII", t, 0, 1, 1) + b"x"
    return out


class Files(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.at = Path(self.folder.name)

    def put(self, name, times=(1,)):
        (self.at / name).write_bytes(pcap(times))
        return self.at / name

    def test_a_ring_goes_on_without_a_gap_and_a_new_start_has_one(self):
        one, two = self.put(RING % (1, 1), (1, 2)), self.put(RING % (2, 2), (3,))
        again = self.put(RING % (1, 30), (50,))
        got = [(t, raw is zone_udp.GAP) for _, t, _, raw in zone_udp.packets([one, two, again])]
        self.assertEqual(got, [(1, False), (2, False), (3, False), (3, True), (50, False)])

    def test_a_missing_file_of_the_ring_is_a_gap(self):
        self.assertFalse(zone_udp.follows(RING % (1, 1), RING % (3, 3)))
        self.assertFalse(zone_udp.follows(RING % (1, 1), "b_00002_20261223200200.pcapng"))
        self.assertTrue(zone_udp.follows(RING % (9, 1), RING % (10, 2)))

    def test_a_file_that_is_being_written_is_left_out(self):
        one, two = self.put(RING % (1, 1)), self.put(RING % (2, 2))
        with open(two, "ab"):
            self.assertEqual(recordings.whole([(one, two)]), ([(one,)], [two]))
            self.assertEqual(recordings.whole([(two,)]), ([], [two]))
        self.assertEqual(recordings.whole([(one, two)]), ([(one, two)], []))

    def test_only_a_change_makes_it_read_again(self):
        one = self.put(RING % (1, 1))
        first = new_recording.state_of([(one,)])
        self.assertEqual(new_recording.state_of([(one,)]), first)
        self.put(RING % (1, 1), (1, 2))
        self.assertNotEqual(new_recording.state_of([(one,)]), first)

    def test_what_is_missing_is_said_before_anything_is_read(self):
        run = subprocess.run([sys.executable, HERE / "new_recording.py", self.put(RING % (1, 1)), "--root", self.at, "--out", self.at / "out"],
                             capture_output=True, text=True)
        self.assertEqual(run.returncode, 1)
        self.assertIn("missing: ", run.stderr)
        self.assertFalse((self.at / "out").exists())

    def test_a_key_file_is_refused(self):
        run = subprocess.run([sys.executable, HERE / "new_recording.py", self.at / "session-keys-1.pcapng"], capture_output=True, text=True)
        self.assertEqual(run.returncode, 2)
        self.assertIn("never read", run.stderr)


class Compare(unittest.TestCase):
    def test_messages_are_compared_only_for_official_traffic_of_the_new_client(self):
        def row(name, start, status="counted"):
            return {"file": name, "start": start, "status": status}
        series = [(Path("new.pcapng"),), (Path("old.pcapng"),), (Path("mixed.pcapng"), Path("mixed2.pcapng")), (Path("none.pcapng"),)]
        rows = [row("new.pcapng", "2026-12-23 20:00"), row("old.pcapng", "2026-12-12 17:00"),
                row("mixed.pcapng + 1 more", "2026-12-23 20:00"), row("mixed.pcapng + 1 more", "", "own server")]
        self.assertEqual(new_recording.to_compare(series, rows), series[:1])


def value(monster, column, number, confidence="good"):
    return {"npc_id": monster, "column": column, "value": str(number), "confidence": confidence, "builds": "b"}


class Rule(unittest.TestCase):
    def test_the_ratio_to_the_rule_per_kind(self):
        rule = rule_check.rule().POWER
        want = rule["damage"][0] * 50 ** rule["damage"][1]
        values = [value("1", "level", 50), value("1", "damage", round(want)), value("2", "level", 50), value("2", "damage", round(3 * want)),
                  value("3", "level", 50), value("3", "damage", 9, "only seen"), value("4", "level", 50), value("4", "defense", 1000, "rough")]
        table = rule_check.rows(values, {"1": "0", "2": "0", "4": "255"}, {"2"}, {"2": "Big"})
        self.assertEqual([(r["npc_id"], r["kind"], r.get("attack_ratio")) for r in table],
                         [("1", "ordinary", 1.0), ("2", "boss", 3.0), ("4", "elite", None)])
        self.assertEqual(rule_check.groups(table)["boss"], {"attack": (1, 3.0, 3.0, 3.0), "defence": None})
        self.assertIn("- Big (boss, seviye 50): saldırı 3.0 kat, savunma ? kat", summary.rule_lines(table))


class Text(unittest.TestCase):
    def facts(self, **more):
        return {"new": ["n.pcapng"], "all": ["n.pcapng"], "open": [], "unknown": [], "preview": {"chances": [], "values": [], "refused": []},
                "rule": [], "made": "now", **more}

    def data(self):
        return {"sessions": [{"file": "n.pcapng", "status": "counted", "map": "L_X", "minutes": "61.2", "character_level": "43", "own_boxes": "9",
                              "looted": "8", "why": "", "start": "2026-12-23 20:00"}],
                "chances": [{"npc_id": "5", "monster": "Goblin", "slot_number": "1", "gives": "group 3", "confidence": "rough", "times_dropped": "6",
                             "boxes_counted": "100"}],
                "coverage": [{"npc_id": "6", "name": "Beast", "maps": "L_X L_Y", "level_hp_mp": "good", "attack": "missing", "defence": "missing", "boss": "False",
                              "more_hits_taken": "10", "more_hits_dealt": "4"},
                             {"npc_id": "9", "name": "King", "maps": "L_X", "level_hp_mp": "missing", "attack": "missing", "defence": "missing",
                              "boss": "True", "more_hits_taken": "10", "more_hits_dealt": "10"},
                             {"npc_id": "7", "name": "Far", "maps": "L_Z", "level_hp_mp": "missing", "attack": "missing", "defence": "missing"}],
                "seen": [{"monster_id": "5", "name": "Goblin", "level": "37", "hp": "2000"}, {"monster_id": "8", "name": "Old", "level": "1", "hp": "1"}],
                "tracked": [{"npc_id": "8"}]}

    def test_every_part_is_told(self):
        text = summary.text_of(self.facts(
            open=["o.pcapng"], unknown=[("n.pcapng", {"A": [("NEW", "tcp:0x99:s2c: 3 times"), ("entered", "tcp:0x98:s2c: 1 times")]})],
            preview={"chances": [{"npc_id": 5, "slot": 1, "item_id": None, "group": 3, "old": 0, "new": 512, "status": "guessed"}],
                     "values": [{"npc_id": 5, "column": "level", "old": 40, "new": 37, "status": "observed", "confidence": "good"},
                                {"npc_id": 9, "column": "damage", "old": 1, "new": 2, "status": "guessed", "confidence": "rule"}], "refused": []}), self.data())
        for line in ("- n.pcapng: 61 dakika, X, seviye 43, 9 kutumuz, 8 tanesi toplandı", "- o.pcapng hâlâ yazılıyor, bu seferlik dışarıda.",
                     "## Yeni canavarlar: 1", "- Goblin: seviye 37, can 2000", "- Goblin, grup 3: 0 % → 5.12 % (kaba)", "- Goblin: seviye 40 → 37",
                     "## Değişecek canavar değerleri: 1 canavar", "## Bilinmeyen paketler: 1", "- tcp:0x99:s2c: 3 times",
                     "- 1 tanesi zaten listemizde, adı aranıyor.", "- boss: henüz ölçülen yok", "- Beast: saldırı, savunma eksik; 10 vuruş yenecek, 4 vuruş vurulacak",
                     "Gezilen haritalarda değeri tam ölçülmemiş canavar: 1 (ayrıca 1 boss)",
                     "- grup 3: 100 kutuda 6 kez, yaklaşık 863 kutu daha"):
            self.assertIn(line, text.splitlines())
        self.assertNotIn("Far", text)

    def test_nothing_new_and_a_refused_file_are_said(self):
        text = summary.text_of(self.facts(new=[], preview={"error": "line 3"}), self.data())
        self.assertIn("- Yeni kayıt yok; önceki 1 kayıt geçerli.", text.splitlines())
        self.assertIn("- Üretici dosyaları kabul etmedi: line 3", text.splitlines())

    def test_recordings_without_a_game_are_told_in_one_line(self):
        rows = [{"file": n, "status": "not counted", "why": "no UDP datagram in the file"} for n in "ab"] + [
            {"file": "c", "status": "duplicate", "why": "the same session as x #0"}]
        self.assertEqual(summary.recorded(rows, list("abc")),
                         ["- Oyun sayılmayan 3 kayıt: oyun trafiği yok (2); aynı kayıt başka dosyada da var (1)"])

    def test_a_long_list_is_cut_and_counted(self):
        self.assertEqual(summary.shorten(["x"] * 15)[-1], "- … ve 3 satır daha (CSV dosyalarında)")


if __name__ == "__main__":
    unittest.main()

"""python -m unittest discover -s tools/capture-content (plain Python, no database)."""

import csv
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import base  # noqa: E402
import generate  # noqa: E402
import rules  # noqa: E402
from base import InputError  # noqa: E402

REPOSITORY = HERE.parents[1]
STATS = """INSERT INTO content.npc_stat (npc_id, level, maximum_health, damage, experience, money, maximum_gold_drop_level) VALUES
    (52018, 24, 365, 39, 127.0, 661.0, 34), -- a remark; with a semicolon
    (70002, 60, 16480, 1806, 4692.0, 1613.0, 0);
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at) VALUES
    (70002, 'money', 'observed', 'it''s (seen)', TIMESTAMPTZ '2026-12-15 00:00:00+00');
"""
DECIDED = "drop_table_id,slot_number,item_id,drop_group_id,chance_10000,status,recorded_on,source\n"


def chance(npc=52018, slot=1, item="", group="3", value="717", confidence="good", **more):
    return {"npc_id": str(npc), "drop_table_id": str(npc), "slot_number": str(slot), "item_id": item, "drop_group_id": group,
            "chance_10000": value, "low_10000": "369", "high_10000": "1339", "confidence": confidence, "times_dropped": "8",
            "boxes_counted": "93", "pooled": "no", "premium": "type 4: +20 % drop", "bonus": "", "capture_dates": "2026-12-22",
            "builds": "2026-12-17", **more}


def stat(npc=52018, column="maximum_health", value="1850", confidence="good", **more):
    return {"npc_id": str(npc), "column": column, "value": value, "low": value, "high": value, "observations": "20",
            "confidence": confidence, "basis": "spawn entry", "capture_dates": "2026-12-22", "builds": "2026-12-17", **more}


def exp_gold(npc=52018, **more):
    return {"npc_id": str(npc), "experience": "900", "experience_low": "899", "experience_high": "901", "experience_kills": "9",
            "experience_bonus": "proven", "experience_confidence": "good", "money": "431", "money_low": "425", "money_high": "455",
            "gold_boxes": "8", "gold_bonus": "proven", "gold_confidence": "good", "gold_premium_percent": "80",
            "capture_dates": "2026-12-22", "builds": "2026-12-17", **more}


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.put(generate.MIGRATIONS + "/0035_stats.sql", STATS)
        self.put(base.DROP_LIST, "".join(json.dumps({"id": i, "MonsterID": m, "ItemID": t, "ServerID": "0"}) + "\n" for i, (m, t) in enumerate(
            [(52018, 3), (52018, 614200000), (70002, 3), (70002, 608800000), (62002, 379400000), (62002, 379400000)])))
        self.decide()

    def put(self, name, text):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf8", newline="\n")

    def decide(self, *lines):
        self.put(generate.FOLDER + "/decided-chances.csv", DECIDED + "".join(line + "\n" for line in lines))

    def run_it(self, **inputs):
        return generate.run(self.root, **inputs)

    def state(self):
        return {str(p.relative_to(self.root)): p.read_bytes() for p in self.root.rglob("*") if p.is_file()}

    def migration(self, number=9001):
        return (self.root / generate.MIGRATIONS / ("%d_official_values.sql" % number)).read_text(encoding="utf8")

    def rows(self, name):
        return generate.read(self.root / generate.FOLDER / name)


class Generator(Folder):
    def test_the_first_run_takes_the_placeholders_down_and_sets_what_was_found(self):
        self.decide("70002,2,608800000,,5000,placeholder,,quest item")
        self.run_it(chances=[chance()], monsters=[stat()])
        text = self.migration()
        self.assertIn("(52018, 1, NULL, 3, 5000, 717, '2026-12-22')", text)
        self.assertIn("(70002, 2, 608800000, NULL, 5000, 5000, NULL)", text)
        self.assertIn("SET drop_rate = 0\nWHERE s.drop_rate = 5000 AND s.verified_on IS NULL", text)
        self.assertIn("(52018, 'maximum_health', 365, 1850, 'observed', 'K238 good: spawn entry; 20 observation(s); recorded 2026-12-22, "
                      "client build 2026-12-17')", text)

    def test_the_same_input_again_writes_nothing(self):
        written = self.run_it(chances=[chance()], monsters=[stat()], exp_gold=[exp_gold()])
        self.assertEqual(len(written), 6)
        before = self.state()
        self.assertEqual(self.run_it(chances=[chance()], monsters=[stat()], exp_gold=[exp_gold()]), [])
        self.assertEqual(self.run_it(), [])
        self.assertEqual(self.state(), before)

    def test_the_same_input_gives_the_same_bytes_in_any_order(self):
        rows = [chance(), chance(slot=2, item="614200000", group="")]
        self.run_it(chances=rows, monsters=[stat(), stat(column="level", value="22")])
        first = {k: v for k, v in self.state().items() if "official" in k}
        for name in first:
            if "decided" not in name:
                (self.root / name).unlink()
        self.run_it(chances=rows[::-1], monsters=[stat(column="level", value="22"), stat()])
        self.assertEqual({k: v for k, v in self.state().items() if "official" in k}, first)

    def test_a_second_recording_is_a_new_migration_with_the_difference_alone(self):
        self.run_it(chances=[chance()], monsters=[stat()])
        first = self.migration()
        self.run_it(chances=[chance(value="800", boxes_counted="200"), chance(slot=2, item="614200000", group="", value="1649")],
                    monsters=[stat(observations="40")])
        second = self.migration(9002)
        self.assertEqual(self.migration(), first)
        self.assertIn("(52018, 1, NULL, 3, 717, 800, '2026-12-22')", second)
        self.assertIn("(52018, 2, 614200000, NULL, 0, 1649, '2026-12-22')", second)
        self.assertNotIn("WHERE s.drop_rate = 5000", second)
        self.assertNotIn("official_value", second)

    def test_a_weaker_or_smaller_measurement_replaces_nothing(self):
        self.run_it(chances=[chance()], monsters=[stat()])
        self.assertEqual(self.run_it(chances=[chance(value="900", confidence="rough", boxes_counted="999", capture_dates="2026-12-23")],
                                     monsters=[stat(value="1900", observations="3", capture_dates="2026-12-23")]), [])

    def test_the_same_recordings_read_again_replace_the_older_reading(self):
        self.run_it(chances=[chance()])
        self.run_it(chances=[chance(value="650", confidence="rough", boxes_counted="80")])
        self.assertIn("(52018, 1, NULL, 3, 717, 650, '2026-12-22')", self.migration(9002))

    def test_an_outdated_value_is_never_written_and_one_already_written_becomes_a_guess(self):
        outdated = stat(confidence="outdated", builds="2026-12-04")
        self.run_it(monsters=[outdated, stat(column="level", value="22", builds="2026-12-04")])
        self.assertEqual([(r["column_name"], r["status"]) for r in self.rows("monster-values.csv")],
                         [("level", "observed"), ("maximum_health", "listed")])
        self.run_it(monsters=[outdated, stat(column="level", value="22", builds="2026-12-04", confidence="outdated")])
        self.assertEqual([(r["column_name"], r["status"]) for r in self.rows("monster-values.csv")],
                         [("level", "guessed"), ("maximum_health", "listed")])
        self.assertIn("(52018, 'level', 22, 22, 'guessed', 'K238 outdated:", self.migration(9002))
        self.assertEqual(self.run_it(), [])

    def test_a_level_limit_is_written_only_when_the_recording_refutes_ours(self):
        def limit(low, high, npc=52018, **more):
            return stat(npc=npc, column="maximum_gold_drop_level", value=low, low=low, high=high, confidence="rough", **more)

        for low, high, npc, wanted in (("24", "47", 52018, "listed"), ("40", "41", 52018, "guessed"), ("20", "30", 52018, "guessed"),
                                       ("40", "41", 70002, "guessed"), ("40", "", 70002, "listed")):  # ours 34, and 0 = no limit
            with self.subTest(low=low, high=high, npc=npc):
                self.setUp()
                self.run_it(monsters=[limit(low, high, npc)])
                self.assertEqual([r["status"] for r in self.rows("monster-values.csv")], [wanted])
        self.setUp()
        self.run_it(monsters=[limit("40", "41")])
        self.assertEqual(self.run_it(monsters=[limit("40", "41")]), [])  # ours is 40 now: still ours to keep
        self.run_it(monsters=[limit("41", "41", observations="30")])
        self.assertIn("(52018, 'maximum_gold_drop_level', 40, 41, 'guessed'", self.migration(9002))

    def test_the_status_follows_the_confidence(self):
        self.run_it(chances=[chance(confidence="rough"), chance(slot=2, item="614200000", group="", confidence="only seen", value="100")],
                    monsters=[stat(confidence="rough", low="1800", high="1900"), stat(column="damage", value="80", confidence="only seen")])
        chances = {r["slot_number"]: r for r in self.rows("drop-chances.csv")}
        self.assertEqual((chances["1"]["status"], chances["1"]["chance"]), ("guessed", "717"))
        self.assertEqual((chances["2"]["status"], chances["2"]["chance"], chances["2"]["seen_chance"]), ("listed", "0", "100"))
        text = self.migration()
        self.assertIn("'guessed', 'K238 rough: spawn entry; 20 observation(s), interval 1800 to 1900;", text)
        self.assertNotIn("'damage'", text)

    def test_a_value_with_a_source_is_reported_and_stays(self):
        self.run_it(monsters=[stat(npc=70002, column="money", value="1638")])
        self.assertEqual([r["status"] for r in self.rows("monster-values.csv")], ["conflict"])
        self.assertFalse((self.root / generate.MIGRATIONS / "9001_official_values.sql").exists())
        self.assertIn("| 70002 | money | 1638 |", (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8"))

    def test_a_decision_stands_over_a_measurement_and_a_measurement_over_a_quest_placeholder(self):
        self.decide("52018,1,,3,300,observed,2026-12-12,K238", "52018,2,614200000,,5000,placeholder,,quest item")
        self.run_it(chances=[chance(), chance(slot=2, item="614200000", group="", value="1649")])
        self.assertEqual([r["chance"] for r in self.rows("drop-chances.csv")], ["300", "1649"])
        self.assertIn("300 by its source, but 717 (369 to 1339) measured", (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8"))

    def test_a_chance_carries_the_last_day_of_its_recordings_and_only_a_recording_gives_a_day(self):
        self.decide("52018,1,,3,300,observed,2026-12-12,K238", "70002,1,,3,1500,verified,,patch notes", "70002,2,608800000,,5000,placeholder,,quest item")
        self.run_it(chances=[chance(slot=2, item="614200000", group="", confidence="rough", capture_dates="2026-12-24;2026-12-22"),
                             ])
        self.assertEqual([(r["status"], r["verified_on"]) for r in self.rows("drop-chances.csv")],
                         [("observed", "2026-12-12"), ("guessed", "2026-12-24"), ("verified", ""), ("placeholder", "")])
        self.run_it(chances=[chance(slot=2, item="614200000", group="", confidence="rough", capture_dates="2027-01-02")])
        self.assertIn("(52018, 2, 614200000, NULL, 717, 717, '2027-01-02')", self.migration(9002))
        self.assertEqual(self.migration(9002).count("(52018, "), 1)

    def test_the_servers_own_table_is_taken_and_a_zero_has_no_day(self):
        official = {"confidence": "official table", "times_dropped": "", "boxes_counted": "", "premium": "none: the table itself",
                    "bonus": "the server's own reply"}
        self.run_it(chances=[chance(value="300", **official), chance(slot=2, item="614200000", group="", value="0", **official)])
        self.assertEqual([(r["chance"], r["status"], r["verified_on"]) for r in self.rows("drop-chances.csv")],
                         [("300", "observed", "2026-12-22"), ("0", "observed", "")])
        self.assertEqual(self.run_it(chances=[chance(value="999", boxes_counted="5000", capture_dates="2026-12-23")]), [])

    def test_a_published_list_is_no_recording(self):
        self.run_it(chances=[chance(value="5000", confidence="official table", bonus="official patch notes")])
        self.assertEqual(self.rows("drop-chances.csv"), [])
        self.assertIn("a published list is no recording", (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8"))

    def test_taking_a_quest_exception_back_sets_its_slot_to_zero(self):
        self.decide("52018,2,614200000,,5000,placeholder,,quest item")
        self.run_it()
        self.decide()
        self.run_it()
        self.assertIn("(52018, 2, 614200000, NULL, 5000, 0, NULL)", self.migration(9002))

    def test_a_monster_without_a_row_waits_for_one(self):
        self.run_it(monsters=[stat(npc=70009)])
        self.assertEqual([r["status"] for r in self.rows("monster-values.csv")], ["no row"])
        self.put(generate.MIGRATIONS + "/0111_maps.sql", STATS.split(";\nINSERT")[0].replace("52018", "70009").replace("70002", "70010") + ";\n")
        self.run_it()
        self.assertIn("(70009, 'maximum_health', 365, 1850,", self.migration())

    def test_a_resistance_comes_only_with_the_defence_it_was_solved_with(self):
        resistance = stat(column="poison_resistance", value="45")
        for confidence, wanted in (("outdated", "listed"), ("good", "observed")):
            self.run_it(monsters=[resistance, stat(column="defense", value="160", confidence=confidence)])
            self.assertEqual({r["column_name"]: r["status"] for r in self.rows("monster-values.csv")}["poison_resistance"], wanted)

    def decide_values(self, *lines):
        self.put(generate.FOLDER + "/decided-values.csv", generate.DECIDED_VALUES_HEADER + "".join(line + "\n" for line in lines))

    def test_a_decided_value_stands_over_a_measurement_and_the_outdated_rule(self):
        self.decide_values("70002,defense,377,observed,K267: fitted to the recorded hits",
                           "70002,poison_resistance,147,observed,K267: fitted to the recorded hits")
        self.run_it(monsters=[stat(npc=70002, column="defense", value="350", confidence="outdated", builds="2026-12-04"),
                              stat(npc=70002, column="poison_resistance", value="191", confidence="good")])
        rows = {r["column_name"]: r for r in self.rows("monster-values.csv") if r["npc_id"] == "70002"}
        self.assertEqual({c: (rows[c]["value"], rows[c]["status"], rows[c]["confidence"]) for c in ("defense", "poison_resistance")},
                         {"defense": ("377", "observed", "decision"), "poison_resistance": ("147", "observed", "decision")})
        text = self.migration()
        self.assertIn("(70002, 'defense', NULL, 377, 'observed', 'decided: K267: fitted to the recorded hits')", text)
        self.assertIn("(70002, 'poison_resistance', NULL, 147, 'observed', 'decided: K267: fitted to the recorded hits')", text)
        # the measurement is kept beside it, and the same state again writes nothing
        self.assertEqual({r["value"] for r in self.rows("measured-values.csv") if r["column_name"] == "defense"}, {"350"})
        self.assertEqual(self.run_it(), [])

    def test_a_decided_value_needs_a_source_a_status_and_a_row_of_ours(self):
        for line in ("70002,defense,377,observed,", "70002,defense,377,listed,K267", "70002,height,3,observed,K267",
                     "99999,defense,377,observed,K267", "70002,defense,1.5,observed,K267"):
            self.decide_values(line)
            with self.assertRaises(InputError, msg=line):
                self.run_it()
        self.decide_values("70002,defense,377,observed,K267", "70002,defense,378,observed,K267")
        with self.assertRaises(InputError):
            self.run_it()

    def test_a_hand_written_correction_is_read_with_its_status(self):
        self.put(generate.MIGRATIONS + "/0161_limits.sql", """UPDATE content.npc_stat AS s SET experience = v.experience, money = v.money
FROM (VALUES (70002, 4692, 9384, 1700), (52018, 127, 127, 5)) AS v (npc_id, old_experience, experience, money) WHERE s.npc_id = v.npc_id;
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT v.npc_id, v.column_name, v.value_status, v.value_basis, TIMESTAMPTZ '2026-12-22 00:00:00+00'
FROM (VALUES (70002, 'money', 'guessed', 'half, (calculated)', 1700)) AS v (npc_id, column_name, value_status, value_basis, new_value)
JOIN content.npc_stat AS s USING (npc_id);
""")
        stats = base.monster_stats(self.root / generate.MIGRATIONS)
        self.assertEqual((stats[70002]["experience"], stats[70002]["money"]), ((9384, "guessed"), (1700, "guessed")))
        self.assertEqual(stats[52018]["money"][0], 5)
        self.assertNotIn("old_experience", stats[70002])

    def test_an_update_of_one_npc_without_a_monster_row_is_passed_over(self):
        # Content 0542: a quest NPC's row (no `damage`) set by `WHERE npc_id = <n>`; a monster's is refused.
        update = """UPDATE content.npc_stat SET
    name = 'Ayaz Ata', npc_type = 0, level = 70, maximum_health = 1000000
WHERE npc_id = %d;
"""
        self.put(generate.MIGRATIONS + "/0542_event.sql", update % 62019)
        stats = base.monster_stats(self.root / generate.MIGRATIONS)
        self.assertNotIn(62019, stats)
        self.assertEqual(stats[70002]["maximum_health"][0], 16480)
        self.put(generate.MIGRATIONS + "/0542_event.sql", update % 70002)
        with self.assertRaises(InputError):
            base.monster_stats(self.root / generate.MIGRATIONS)

    def test_an_update_of_a_column_nobody_reads_is_passed_over(self):
        # Content 1041: the guard tower's `npc_type` on a monster row; the same UPDATE of a read column is refused.
        update = "UPDATE content.npc_stat SET %s = 62 WHERE npc_id = 70002 AND npc_type IS NULL;\n"
        self.put(generate.MIGRATIONS + "/1041_tower.sql", update % "npc_type")
        stats = base.monster_stats(self.root / generate.MIGRATIONS)
        self.assertEqual(stats[70002]["maximum_health"][0], 16480, "vacuum guard: the monster row is read")
        self.assertNotIn("npc_type", stats[70002])
        self.put(generate.MIGRATIONS + "/1041_tower.sql", update % "level")
        with self.assertRaises(InputError):
            base.monster_stats(self.root / generate.MIGRATIONS)

    def test_a_limit_the_general_rule_explains_is_only_listed(self):
        level = stat(npc=70002, column="level", value="60")
        limit = stat(npc=70002, column="maximum_gold_drop_level", value="90", low="90", high="90")
        self.run_it(monsters=[level, limit])  # 30 levels above: loot/roll.rs says the same for every monster
        self.assertEqual({r["column_name"]: r["status"] for r in self.rows("monster-values.csv")}["maximum_gold_drop_level"], "listed")

    def test_the_rule_fills_what_nobody_measured_and_nothing_else(self):
        self.put(generate.MIGRATIONS + "/0036_more.sql", """INSERT INTO content.npc_stat (npc_id, level, damage, defense) VALUES
    (1, 20, 24, 105), (2, 20, 24, 105), (3, 20, 24, 105), (4, 20, 24, 105);
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM (VALUES (1, ARRAY['a', 'b', 'c']), (2, ARRAY['a', 'b', 'c']), (3, ARRAY['a', 'd', 'd']), (4, ARRAY['a', 'e', 'f'])) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(ARRAY['level', 'damage', 'defense'], r.codes) AS c (column_name, code)
JOIN (VALUES ('a', 'guessed', 'level'), ('b', 'guessed', 'K161 guessed, rule r4 (x)'), ('c', 'guessed', 'K161 guessed, rule r5 (x)'),
      ('d', 'guessed', 'K161 guessed (fit)'), ('e', 'guessed', 'K161 guessed, rule r4 (x): own fit: the middle of 1 .. 2'),
      ('f', 'guessed', 'K161 guessed, rule r5 (x): own fit of 2 recorded hits dealt')) AS b (code, value_status, value_basis) ON b.code = c.code;
""")
        self.run_it(monsters=[stat(npc=1, column="level", value="16"), stat(npc=1, column="defense", value="174"),
                              stat(npc=2, column="damage", value="9", confidence="only seen")])
        rows = {(r["npc_id"], r["column_name"]): (r["value"], r["status"], r["confidence"]) for r in self.rows("monster-values.csv")}
        self.assertEqual(rows["1", "damage"], (str(rules.value("damage", 16)), "guessed", "rule"))  # at the measured level
        self.assertEqual(rows["1", "defense"], ("174", "observed", "good"))
        self.assertEqual(rows["2", "damage"], (str(rules.value("damage", 20)), "guessed", "rule"))
        self.assertNotIn(("3", "damage"), rows)  # fitted to recorded hits
        # content 0111 names a fit to recorded hits under rule r4 or r5 ("own fit"): it is no rule value either
        self.assertNotIn(("4", "damage"), rows)
        self.assertNotIn(("4", "defense"), rows)
        self.assertIn("(2, 'defense', 105, 150, 'guessed', 'K244 (3), rule: 7.99 x level^0.98 at level 20')", self.migration())
        self.assertEqual(self.run_it(), [])
        self.run_it(monsters=[stat(npc=2, column="damage", value="150")])
        self.assertIn("(2, 'damage', 122, 150, 'observed',", self.migration(9002))

    def test_a_family_estimate_stands_in_front_of_the_rule_and_a_measurement_in_front_of_it(self):
        self.put(generate.MIGRATIONS + "/0036_more.sql", """INSERT INTO content.npc_stat (npc_id, level, maximum_health, damage, defense) VALUES
    (1, 20, 500, 24, 105), (2, 20, 500, 24, 105), (3, 20, 500, 24, 105);
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM (VALUES (1, ARRAY['a', 'h', 'b', 'c']), (2, ARRAY['a', 'h', 'b', 'c']), (3, ARRAY['a', 'o', 'b', 'c'])) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(ARRAY['level', 'maximum_health', 'damage', 'defense'], r.codes) AS c (column_name, code)
JOIN (VALUES ('a', 'guessed', 'level'), ('h', 'guessed', 'K161 guessed, rule r2 (x)'), ('o', 'observed', 'seen'),
      ('b', 'guessed', 'K161 guessed, rule r4 (x)'), ('c', 'guessed', 'K161 guessed, rule r5 (x)')) AS b (code, value_status, value_basis)
ON b.code = c.code;
""")
        self.put(generate.FOLDER + "/" + rules.ESTIMATES, "npc_id,column_name,value,level,basis\n"
                 "1,maximum_health,900,20,K355 family Orc (26) x0.5 over 5 measured\n"
                 "1,damage,150,20,K355 family Orc (26) x0.8 over 2 measured\n"
                 "3,maximum_health,900,20,K355 family Orc (26) x0.5 over 5 measured\n")
        self.run_it()
        rows = {(r["npc_id"], r["column_name"]): (r["value"], r["status"], r["confidence"]) for r in self.rows("monster-values.csv")}
        self.assertEqual(rows["1", "maximum_health"], ("900", "guessed", "family"))
        self.assertEqual(rows["1", "damage"], ("150", "guessed", "family"))
        self.assertEqual(rows["1", "defense"], (str(rules.value("defense", 20)), "guessed", "rule"))  # no estimate: the rule
        self.assertNotIn(("2", "maximum_health"), rows)  # rule r2 without an estimate stays as written
        self.assertNotIn(("3", "maximum_health"), rows)  # observed: an estimate never touches it
        migration = self.migration()
        self.assertIn("(1, 'maximum_health', 500, 900, 'guessed', 'K355 family Orc (26) x0.5 over 5 measured')", migration)
        self.assertIn("TIMESTAMPTZ '2026-12-26 00:00:00+00'", migration)
        self.assertEqual(self.run_it(), [])  # the same files again: nothing new
        self.run_it(monsters=[stat(npc=1, column="maximum_health", value="777")])
        self.assertIn("(1, 'maximum_health', 900, 777, 'observed',", self.migration(9002))

    def test_a_calibrated_value_stands_in_front_of_the_family_estimate_and_a_measurement_in_front_of_it(self):
        # K400: tools/monster-calibration writes calibrated-values.csv; its rows carry the day of the newest measurement
        self.put(generate.MIGRATIONS + "/0036_more.sql", """INSERT INTO content.npc_stat (npc_id, level, maximum_health, damage, defense) VALUES
    (1, 20, 500, 24, 105), (3, 20, 500, 24, 105);
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM (VALUES (1, ARRAY['a', 'h', 'b', 'c']), (3, ARRAY['a', 'o', 'b', 'c'])) AS r (npc_id, codes)
CROSS JOIN LATERAL unnest(ARRAY['level', 'maximum_health', 'damage', 'defense'], r.codes) AS c (column_name, code)
JOIN (VALUES ('a', 'guessed', 'level'), ('h', 'guessed', 'K161 guessed, rule r2 (x)'), ('o', 'observed', 'seen'),
      ('b', 'guessed', 'K161 guessed, rule r4 (x)'), ('c', 'guessed', 'K161 guessed, rule r5 (x)')) AS b (code, value_status, value_basis)
ON b.code = c.code;
""")
        self.put(generate.FOLDER + "/" + rules.ESTIMATES, "npc_id,column_name,value,level,basis\n"
                 "1,maximum_health,900,20,K355 family Orc (26) x0.5 over 5 measured\n"
                 "1,damage,150,20,K355 family Orc (26) x0.8 over 2 measured\n")
        self.put(generate.FOLDER + "/" + rules.CALIBRATED, "npc_id,column_name,value,level,day,basis\n"
                 "1,maximum_health,1100,20,2026-12-27,K400 fit to 2026-12-27: HP\n"
                 "3,maximum_health,1100,20,2026-12-27,K400 fit to 2026-12-27: HP\n")
        self.run_it()
        rows = {(r["npc_id"], r["column_name"]): (r["value"], r["status"], r["confidence"]) for r in self.rows("monster-values.csv")}
        self.assertEqual(rows["1", "maximum_health"], ("1100", "guessed", "calibrated"))
        self.assertEqual(rows["1", "damage"], ("150", "guessed", "family"))  # no calibration: the family estimate
        self.assertNotIn(("3", "maximum_health"), rows)  # observed: the calibration never touches it
        migration = self.migration()
        self.assertIn("(1, 'maximum_health', 500, 1100, 'guessed', 'K400 fit to 2026-12-27: HP')", migration)
        self.assertIn("TIMESTAMPTZ '2026-12-27 00:00:00+00'", migration)
        self.assertEqual(self.run_it(), [])
        self.run_it(monsters=[stat(npc=1, column="maximum_health", value="777")])
        self.assertIn("(1, 'maximum_health', 1100, 777, 'observed',", self.migration(9002))

    def test_a_calibrated_migration_is_no_hand_written_row(self):
        before = base.monster_stats(self.root / generate.MIGRATIONS)
        update = "UPDATE content.npc_stat AS s SET damage = v.new_value FROM official_value AS v WHERE v.npc_id = s.npc_id;\n"
        self.put(generate.MIGRATIONS + "/9003_monster_calibration.sql", base.CALIBRATED + "; not edited by hand.\n" + update)
        self.assertEqual(base.monster_stats(self.root / generate.MIGRATIONS), before)
        self.put(generate.MIGRATIONS + "/9003_monster_calibration.sql", "-- written by hand\n" + update)
        with self.assertRaises(InputError):  # the same statement in a hand-written file is refused
            base.monster_stats(self.root / generate.MIGRATIONS)

    def test_a_seen_value_that_disagrees_with_the_rule_stays_visible(self):
        self.put(generate.MIGRATIONS + "/0036_more.sql", """INSERT INTO content.npc_stat (npc_id, level, damage) VALUES (1, 20, 24), (2, 20, 24);
INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT r.npc_id, c.column_name, b.value_status, b.value_basis, TIMESTAMPTZ '2026-12-15 00:00:00+00'
FROM (VALUES (1, ARRAY['b']), (2, ARRAY['b'])) AS r (npc_id, codes) CROSS JOIN LATERAL unnest(ARRAY['damage'], r.codes) AS c (column_name, code)
JOIN (VALUES ('b', 'guessed', 'K161 guessed, rule r4 (x)')) AS b (code, value_status, value_basis) ON b.code = c.code;
""")
        self.run_it(monsters=[stat(npc=1, column="damage", value="400", low="300", high="500", observations="2", confidence="only seen"),
                              stat(npc=2, column="damage", value="130", low="100", high="150", observations="3", confidence="only seen")])
        page = (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8")
        self.assertIn("| 1 | damage | 122 | 400 | 300 to 500 | 2 | disagrees |", page)
        self.assertIn("| 2 | damage | 122 | 130 | 100 to 150 | 3 | fits |", page)

    def test_a_decided_slot_waits_for_nothing(self):
        self.decide("52018,1,,3,450,guessed,2026-12-22,the group's chance")
        self.run_it(chances=[chance(warning="its own count differs")])
        self.assertNotIn("waits for a decision", (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8"))
        self.assertEqual([(r["chance"], r["verified_on"]) for r in self.rows("drop-chances.csv")], [("450", "2026-12-22")])

    def test_the_rule_gives_the_approved_numbers(self):
        self.assertEqual([(rules.value("damage", n), rules.value("defense", n)) for n in (1, 20, 64)],
                         [(0, 7), (122, 150), (1409, 470)])

    def test_an_unproven_premium_state_is_refused(self):
        self.run_it(chances=[chance(premium="")], exp_gold=[exp_gold(experience_bonus="extra bonus not proven", gold_bonus="")])
        self.assertEqual(self.rows("drop-chances.csv") + self.rows("monster-values.csv"), [])
        page = (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8")
        for line in ("the premium of the recording is not known", "extra bonus not proven", "the bonus of the recording is not known"):
            self.assertIn(line, page)

    def test_a_row_with_a_warning_waits_for_a_decision(self):
        self.run_it(chances=[chance(warning="its own count differs")])
        self.assertEqual(self.rows("drop-chances.csv"), [])
        self.assertIn("monster 52018 slot 1: waits for a decision: its own count differs",
                      (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8"))

    def test_two_slots_that_give_the_same_cannot_be_told_apart(self):
        self.run_it(chances=[chance(npc=62002, slot=n, item="379400000", group="", value="8333") for n in (1, 2)])
        self.assertEqual(self.rows("drop-chances.csv"), [])

    def test_a_wrong_input_writes_nothing(self):
        before = self.state()
        for inputs in ({"chances": [chance(npc=99999)]}, {"chances": [chance(group="4")]}, {"chances": [chance(value="10001")]},
                       {"chances": [chance(value="-1")]}, {"chances": [chance(value="7.5")]}, {"chances": [chance(), chance()]},
                       {"chances": [chance(capture_dates="")]}, {"monsters": [stat(builds="")]}, {"monsters": [stat(value="0")]}, {"monsters": [stat(column="name")]}, {"monsters": [stat(), stat()]}):
            with self.subTest(inputs), self.assertRaises(InputError):
                self.run_it(**inputs)
        self.assertEqual(self.state(), before)

    def test_private_data_and_missing_columns_are_refused(self):
        path = self.root / "in.csv"
        for row in (stat(basis="seen at 10.1.2.3"), stat(basis="from a.pcapng"), stat(capture_dates="today")):
            with open(path, "w", encoding="utf8", newline="") as f:
                w = csv.DictWriter(f, list(row))
                w.writeheader()
                w.writerow(row)
            with self.subTest(row), self.assertRaises(InputError):
                generate.read(path, ("basis", "capture_dates", "builds"))
        with self.assertRaises(InputError):
            generate.read(path, ("low_10000",))

    def test_a_check_writes_nothing(self):
        before = self.state()
        self.assertTrue(self.run_it(chances=[chance()], check=True))
        self.assertEqual(self.state(), before)


class Repository(unittest.TestCase):
    """The tracked files of this repository."""

    def test_the_hand_written_rows_are_the_documented_ones(self):
        stats = base.monster_stats(REPOSITORY / generate.MIGRATIONS)
        cells = [v for row in stats.values() for v in row.values()]
        self.assertGreaterEqual(len(stats), 140)  # npc_stat.md section 7
        # 77 of content 0035 and 0036, less the two experiences content 0161 calculated anew
        self.assertGreaterEqual(sum(s == "observed" for _, s in cells), 75)
        self.assertEqual(stats[70002]["experience"], (9384, "guessed"))
        self.assertEqual([stats[npc]["maximum_gold_drop_level"][0] for npc in (52018, 40039)], [0, 81])
        self.assertEqual(stats[70002]["money"], (1613, "observed"))
        self.assertEqual(stats[40038]["attack_delay"], (1170, "observed"))
        self.assertEqual(stats[52018]["maximum_health"], (365, "guessed"))

    def test_the_tracked_files_and_the_migrations_are_in_step(self):
        self.assertIsNone(generate.plan(REPOSITORY))

    def test_no_placeholder_is_left_but_the_named_quest_items(self):
        rows = generate.read(REPOSITORY / generate.FOLDER / "drop-chances.csv")
        self.assertGreater(len(rows), 100)
        for row in rows:
            if row["chance"] == "5000" and row["status"] not in ("verified", "guessed"):
                self.assertEqual((row["status"], row["verified_on"]), ("placeholder", ""))
                self.assertIn("quest item", row["basis"])
        official = {(r["drop_table_id"], r["slot_number"]) for r in rows if r["chance"] == "5000" and r["status"] != "placeholder"}
        # the publisher's own 50 %: Snowball and Present; and K410 (14), the three lists of Titan's Arena's boss
        # (forum thread 20957: 50 % without Farm Premium)
        self.assertEqual(official, {("62001", "1"), ("62002", "1"), ("62018", "1"), ("62020", "1"),
                                    ("21005", "3"), ("21005", "4"), ("21005", "5")})


if __name__ == "__main__":
    unittest.main()

"""Tests of the recording adapter (plain Python: python -m unittest discover -s tools/monster-family).

The hits are made forwards with the forms of tools/monster-stats/formulas.py and solved backwards."""

import statistics
import unittest

import estimate as E
import session as S


def swings(attack, defence, greats=0):
    """Every normal hit of a monster's swing once (r = 0..hitB), and `greats` great successes."""
    hb = attack * 200 // (defence + 240)
    normal = [max(int(0.85 * hb + 0.3 * r), 1) for r in range(hb + 1)]
    return normal + [v * 150 // 100 for v in normal[-greats:]] if greats else normal


def plain_hits(attack, defence):
    hb = attack * 200 // (defence + 240)
    return [int(0.3 * r + 0.85 * hb) for r in range(int(0.2 * hb) + 1)]


def row(npc, column, hits, difficulty="", date="2026-12-26"):
    return {"npc_id": str(npc), "column_name": column, "value": str(statistics.median(hits)),
            "observations": "%d/%d/%d test" % (min(hits), max(hits), len(hits)), "capture_date": date,
            "build": "2026-12-23", "difficulty": difficulty}


PLAYER = [{"capture_date": "2026-12-26", "build": "2026-12-23", "difficulty": "", "level": "80", "class": "rogue",
           "attack": "900", "defence": "641"}]


class Solve(unittest.TestCase):
    def test_the_attack_of_a_swing_lies_in_the_solved_interval(self):
        for attack, defence, greats in ((151, 170, 8), (1812, 641, 20), (24, 13, 0)):
            hits = swings(attack, defence, greats)
            best, low, high = S.monster_attack(statistics.median(hits), min(hits), max(hits), defence)
            self.assertLessEqual(low, attack)
            self.assertGreaterEqual(high, attack)
            self.assertLessEqual(abs(best - attack) / attack, 0.05, (attack, best))

    def test_the_defence_of_a_monster_lies_in_the_solved_interval(self):
        for attack, defence in ((900, 375), (289, 160), (2500, 1016)):
            hits = plain_hits(attack, defence)
            best, low, high = S.monster_defence(statistics.median(hits), min(hits), max(hits), attack)
            self.assertLessEqual(low, defence, (attack, defence, best, low, high))
            self.assertGreaterEqual(high, defence, (attack, defence, best, low, high))

    def test_a_file_becomes_values_with_their_difficulty_and_few_hits_are_only_seen(self):
        rows = [row(70002, "max_hp", [15870] * 3), row(70002, "hit_on_player:basic", swings(1812, 641, 5)),
                row(70002, "hit_on_player:skill:29979225", [12, 13, 14]), row(70002, "hit_by_player:basic", plain_hits(900, 375)),
                row(70002, "hit_by_player:29951001", [500, 600]), row(84001, "max_hp", [9304], difficulty="Easy"),
                row(70003, "hit_on_player:basic", [300, 310])]
        values, skills, listed = S.derive(rows, PLAYER)
        by = {(v["npc_id"], v["column"]): v for v in values}
        self.assertEqual(by[70002, "maximum_health"]["value"], 15870)
        self.assertEqual(by[70002, "maximum_health"]["confidence"], "good")
        self.assertEqual(by[70002, "damage"]["confidence"], "rough")
        self.assertEqual(by[84001, "maximum_health"]["difficulty"], "easy")
        self.assertEqual(by[70003, "damage"]["confidence"], "only seen")
        self.assertEqual(skills[0]["skill_id"], "29979225")
        self.assertEqual([l[1] for l in listed], ["hit_by_player:29951001"])
        exported = S.measured_rows(values)
        self.assertNotIn(84001, [r["npc_id"] for r in exported])  # a dungeon value never goes to the generator
        self.assertEqual(set(exported[0]), set(S.MEASURED_COLUMNS))

    def test_the_dominant_stat_state_of_a_capture_stands_and_a_capture_without_one_is_refused(self):
        states = PLAYER * 3 + [dict(PLAYER[0], attack="113", defence="700")]  # one state without the weapon
        self.assertEqual(S.player_row(states, "2026-12-26", "2026-12-23", "")["defence"], "641")
        with self.assertRaises(S.SessionError):
            S.derive([row(70002, "hit_on_player:basic", swings(1812, 641), date="2026-12-27")], states)

    def test_an_unknown_column_is_refused(self):
        with self.assertRaises(S.SessionError):
            S.derive([row(1, "hp", [1])], PLAYER)


class Native(unittest.TestCase):
    def test_a_monster_stats_file_keeps_the_dungeon_out_and_the_isle_in(self):
        base = {"column": "maximum_health", "value": "4128", "low": "4128", "high": "4128", "observations": "3",
                "confidence": "good", "basis": "read from the server's spawn entry", "capture_dates": "2026-12-25",
                "builds": "2026-12-17"}
        values = S.native([dict(base, npc_id="60004", difficulty="conquest"), dict(base, npc_id="91001", difficulty="easy"),
                           dict(base, npc_id="40001", difficulty="field")])
        self.assertEqual([(v["npc_id"], v["difficulty"]) for v in values], [(60004, ""), (91001, "easy"), (40001, "")])
        self.assertEqual([r["npc_id"] for r in S.measured_rows(values)], [60004, 40001])


class Points(unittest.TestCase):
    def test_a_dungeon_value_enters_no_fit_and_an_open_world_one_replaces_an_older_measurement(self):
        c = E.Content.__new__(E.Content)
        c.hand, c.generated, c.decided, c.health_bonus = {}, {}, {}, set()
        c.measured = [{"npc_id": "70002", "column_name": "level", "value": "60", "confidence": "good", "observations": "9",
                       "capture_dates": "2026-12-12", "builds": "2026-12-04"},
                      {"npc_id": "70002", "column_name": "damage", "value": "1812", "confidence": "good", "observations": "133",
                       "capture_dates": "2026-12-12", "builds": "2026-12-04"}]
        values, _, _ = S.derive([row(70002, "hit_on_player:basic", swings(2000, 641, 5)),
                                 row(70002, "max_hp", [9304], difficulty="easy")], PLAYER)
        tpl = {70002: {"name": "Mountain Harpie", "family": 20, "rank": 0}}
        points, _, _ = E.measured_points(c, values, tpl)
        self.assertEqual(points["maximum_health"], [])
        self.assertEqual(len(points["damage"]), 1)
        self.assertGreater(points["damage"][0]["value"], 1900)
        self.assertIn("session", points["damage"][0]["source"])


if __name__ == "__main__":
    unittest.main()

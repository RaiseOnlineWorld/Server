"""Tests of the K355 family estimator (plain Python: python -m unittest discover -s tools/monster-family).

The synthetic cases build the monster rows in memory; the real case runs the tool on its pinned inputs and checks
that the committed outputs are the ones it writes, with a lower bound on what it compared (R-TEST-3).
"""

import math
import tempfile
import unittest
from pathlib import Path

import estimate as E


def point(npc, level, value, family, rank=0):
    return {"npc": npc, "level": level, "value": value, "family": family, "rank": rank, "name": "m%d" % npc,
            "dates": "2026-12-22", "source": "test"}


def content(hand, generated=(), measured=(), decided=(), bonus=()):
    c = E.Content.__new__(E.Content)
    c.health_bonus = set(bonus)
    c.hand = hand
    c.generated = {(r["npc_id"], r["column_name"]): r for r in generated}
    c.measured = list(measured)
    c.decided = {(r["npc_id"], r["column_name"]): r for r in decided}
    return c


class Fit(unittest.TestCase):
    def test_a_log_polynomial_recovers_an_exact_power(self):
        pts = [point(i, level, 3 * level ** 2, 0) for i, level in enumerate((2, 5, 10, 40, 70))]
        c0, c1 = E.log_poly_fit(pts, 1)
        self.assertAlmostEqual(math.exp(c0), 3.0, places=9)
        self.assertAlmostEqual(c1, 2.0, places=9)
        c = E.log_poly_fit(pts, 2)
        self.assertAlmostEqual(c[2], 0.0, places=9)

    def test_the_base_of_attack_and_defence_is_the_k244_rule(self):
        curve, basis = E.base_curve("damage", [])
        self.assertEqual(basis, "K244 (3)")
        self.assertAlmostEqual(E.base_value(curve, 60), 0.227 * 60 ** 2.10, places=6)

    def test_a_family_factor_is_pulled_towards_one(self):
        curve = (0.0, 1.0)  # value = level
        pts = [point(1, 10, 40, 26), point(2, 20, 20, 30), point(3, 30, 30, 30)]
        factors = E.family_factors(pts, curve, minimum=1, shrink=1.0)
        self.assertAlmostEqual(factors[26][0], 2.0)  # one monster 4 x the base: exp(ln 4 / 2)
        self.assertAlmostEqual(factors[30][0], 1.0)
        self.assertEqual(factors[26][1], 1)
        too_few = E.family_factors(pts, curve, minimum=2, shrink=1.0)
        self.assertEqual(too_few[26][0], 1.0)

    def test_a_family_without_a_measured_monster_keeps_the_base(self):
        pts = [point(i, 10 + i, 100 + i, 26) for i in range(3)]
        model = E.fit("defense", pts, True, 1, 1.0)
        self.assertEqual(E.predict(model, 50, 99), E.base_value(model["curve"], 50))

    def test_leave_one_out_never_sees_the_point_it_predicts(self):
        pts = [point(1, 10, 1000, 26), point(2, 10, 10, 30), point(3, 20, 20, 30), point(4, 30, 30, 30)]
        errors = E.leave_one_out("damage", pts, True, 1, 1.0)
        # the only Orc (26) is predicted without a family factor, so by the K244 curve alone
        self.assertAlmostEqual(errors[0], math.log(1000 / E.base_value(E.base_curve("damage", [])[0], 10)))


class Templates(unittest.TestCase):
    def test_the_plain_row_key_wins_over_a_suffixed_copy(self):
        import json, tempfile, os
        rows = [{"id": 20005, "rowKey": "20005", "name": "Bloodspiller", "familyType": 9, "npcRank": 255},
                {"id": 20005, "rowKey": "20005_0", "name": "Cobrak", "familyType": 0, "npcRank": 0},
                {"id": 5605, "rowKey": "5605_0", "name": "Harpy", "familyType": 0, "npcRank": 0}]
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "m.jsonl")
            with open(path, "w", encoding="utf8") as f:
                f.write("".join(json.dumps(r) + "\n" for r in rows))
            tpl = E.templates(path)
        self.assertEqual(tpl[20005], {"name": "Bloodspiller", "family": 9, "rank": 255})
        self.assertEqual(tpl[5605]["name"], "Harpy")

    def test_the_catalog_fills_only_what_the_snapshot_lacks_and_agrees_elsewhere(self):
        tpl = {20005: {"name": "Bloodspiller", "family": 9, "rank": 255}}
        catalog = [{"npc_id": "20005", "name": "Bloodspiller", "family_type": "9", "npc_rank": "255"},
                   {"npc_id": "20005_0", "name": "Cobrak", "family_type": "0", "npc_rank": "0"},
                   {"npc_id": "777", "name": "New", "family_type": "26", "npc_rank": "0"}]
        merged, disagree = E.with_catalog(tpl, catalog)
        self.assertEqual(merged[20005]["name"], "Bloodspiller")
        self.assertEqual(merged[777], {"name": "New", "family": 26, "rank": 0})
        self.assertEqual(disagree, [])
        _, disagree = E.with_catalog({20005: {"name": "X", "family": 1, "rank": 0}}, catalog)
        self.assertEqual(disagree, [20005])


class Targets(unittest.TestCase):
    def rows(self, bonus=()):
        hand = {
            1: {"level": (50, "guessed"), "maximum_health": (5000, "guessed"), "damage": (400, "guessed"),
                "defense": (300, "guessed")},
            2: {"level": (60, "observed"), "maximum_health": (9000, "observed"), "damage": (900, "guessed"),
                "defense": (330, "guessed")},
            3: {"level": (90, "guessed"), "maximum_health": (166812, "guessed"), "damage": (2000, "guessed"),
                "defense": (600, "guessed")},
            505050: {"level": (1, "guessed"), "maximum_health": (10, "guessed"), "damage": (1, "guessed"),
                     "defense": (1, "guessed")},
        }
        generated = [{"npc_id": 2, "column_name": "damage", "value": "950", "status": "guessed", "confidence": "rough"},
                     {"npc_id": 1, "column_name": "damage", "value": "500", "status": "guessed", "confidence": "rule"}]
        decided = [{"npc_id": 1, "column_name": "defense", "value": "310", "status": "observed", "source": "K0: test"}]
        c = content(hand, generated, decided=decided, bonus=bonus)
        tpl = {1: {"name": "a", "family": 26, "rank": 0}, 2: {"name": "b", "family": 26, "rank": 0},
               3: {"name": "c", "family": 9, "rank": E.BOSS_RANK}, 505050: {"name": "d", "family": 0, "rank": 0}}
        pts = {col: [point(10 + i, 20 + 10 * i, (1000, 100, 100)[k] * (i + 1), 26) for i in range(4)]
               for k, col in enumerate(E.COLUMNS)}
        models = {col: E.fit(col, pts[col], True, 1, 1.0) for col in E.COLUMNS}
        measured = {(2, "defense")}
        return E.estimates(c, tpl, models, pts, measured)

    def test_only_guessed_and_never_measured_cells_are_targets(self):
        cells = {(r["npc_id"], r["column_name"]) for r in self.rows()}
        self.assertIn((1, "maximum_health"), cells)
        self.assertIn((1, "damage"), cells)  # the K244 rule's value is a target
        self.assertNotIn((1, "defense"), cells)  # decided
        self.assertNotIn((2, "maximum_health"), cells)  # observed
        self.assertNotIn((2, "damage"), cells)  # a rough measurement stands
        self.assertNotIn((2, "defense"), cells)  # measured
        self.assertFalse(any(r["npc_id"] == 505050 for r in self.rows()))  # training dummy

    def test_death_valley_hp_gets_its_twenty_percent_on_top(self):
        plain = {(r["npc_id"], r["column_name"]): r for r in self.rows()}
        more = {(r["npc_id"], r["column_name"]): r for r in self.rows(bonus={1})}
        self.assertEqual(more[1, "maximum_health"]["estimate"], plain[1, "maximum_health"]["estimate"] * 6 // 5)
        self.assertIn("K325", more[1, "maximum_health"]["basis"])
        self.assertEqual(more[1, "damage"]["estimate"], plain[1, "damage"]["estimate"])
        with tempfile.TemporaryDirectory() as tmp:
            Path(tmp, "0551_x.sql").write_text("-- x\nUPDATE content.npc_stat AS s SET maximum_health = v.maximum_health\n"
                                               "FROM (VALUES\n    (20007, 322978),\n    (60004, 20143)\n) AS v;\n", encoding="utf8")
            self.assertEqual(E.health_bonus(tmp), {20007, 60004})

    def test_boss_hp_and_hp_beyond_the_measured_levels_are_held(self):
        rows = {(r["npc_id"], r["column_name"]): r for r in self.rows()}
        self.assertIn("boss", rows[3, "maximum_health"]["held"])
        self.assertEqual(rows[3, "damage"]["held"], "")
        self.assertEqual(rows[1, "maximum_health"]["held"], "")
        self.assertEqual(E.held("maximum_health", 51, 0, 50), "level 51 above the highest measured HP level 50")
        # K357 (2): above level 72 the HP waits for a recording, however high the measured levels go
        self.assertEqual(E.held("maximum_health", 72, 0, 90), "")
        self.assertIn("K357 (2)", E.held("maximum_health", 73, 0, 90))
        self.assertEqual(E.held("damage", 88, 0, 90), "")

    def test_every_estimate_has_its_basis_and_the_generator_file_carries_no_held_cell(self):
        rows = self.rows()
        pts = {col: [point(10 + i, 20 + 10 * i, 100 * (i + 1), 26) for i in range(4)] for col in E.COLUMNS}
        models = {col: E.fit(col, pts[col], True, 1, 1.0) for col in E.COLUMNS}
        text = E.render_estimates(rows, models)
        self.assertTrue(text.startswith("npc_id,column_name,value,level,basis\n"))
        for r in rows:
            self.assertIn("K355", r["basis"])
            self.assertIn("measured 2026-12-22 to 2026-12-22", r["basis"])
            line = "%d,%s,%d," % (r["npc_id"], r["column_name"], r["estimate"])
            self.assertEqual(line in text, E.accepted(r, models), r)
            if r["held"]:
                self.assertNotIn(line, text)
        # a family without a measured monster: attack and defence stay with the K244 rule of the generator
        unmeasured = dict(rows[0], family=99, family_points=0, column_name="damage", held="")
        self.assertFalse(E.accepted(unmeasured, models))
        self.assertTrue(E.accepted(dict(unmeasured, column_name="maximum_health"), models))


class Skills(unittest.TestCase):
    def test_one_monster_or_an_event_monster_gives_no_skill_factor(self):
        type3 = {7: {"FirstDamage": -100, "TimeDamage": 0}}
        tpl = {62002: {"name": "s", "family": 0, "rank": 0}, 5: {"name": "a", "family": 0, "rank": 0},
               6: {"name": "b", "family": 0, "rank": 0}}
        rows = [{"npc_id": "62002", "skill_id": "7", "first_damage": "20 to 20"},
                {"npc_id": "5", "skill_id": "7", "first_damage": "50 to 50"}]
        self.assertEqual(E.skill_factors(E.skill_points(rows, type3, tpl)), {})
        rows.append({"npc_id": "6", "skill_id": "7", "first_damage": "50 to 50"})
        factor, monsters = E.skill_factors(E.skill_points(rows, type3, tpl))[0, "first"]
        self.assertEqual(monsters, 2)
        self.assertAlmostEqual(factor, 0.5)  # the geometric mean, not pulled towards 1

    def test_a_tick_is_measured_against_the_whole_time_damage(self):
        type3 = {8: {"FirstDamage": 0, "TimeDamage": -5000}, 9: {"FirstDamage": 0, "TimeDamage": -10000}}
        tpl = {70002: {"name": "a", "family": 20, "rank": 0}, 70003: {"name": "b", "family": 20, "rank": 0}}
        rows = [{"npc_id": "70002", "skill_id": "8", "first_damage": "0", "tick_damage": "11 to 11"},
                {"npc_id": "70003", "skill_id": "9", "first_damage": "0", "tick_damage": "24 to 26"}]
        points = E.skill_points(rows, type3, tpl)
        self.assertEqual([(p["kind"], p["ratio"]) for p in points], [("tick", 11 / 5000), ("tick", 25 / 10000)])
        factor, monsters = E.skill_factors(points)[20, "tick"]
        self.assertEqual(monsters, 2)
        self.assertAlmostEqual(factor, math.sqrt(11 / 5000 * 25 / 10000))


class Real(unittest.TestCase):
    def test_the_committed_outputs_are_what_the_pinned_inputs_give(self):
        self.assertEqual(E.main(["--check"]), 0, "run python tools/monster-family/estimate.py and commit its outputs")
        rows = E.read_csv(E.OUT_CSV)
        self.assertGreaterEqual(len(rows), 400, "vacuum guard: estimated cells")
        report = E.OUT_REPORT.read_text(encoding="utf8")
        self.assertIn("| max HP | 72 |", report, "vacuum guard: measured HP monsters in the fit (K357 included)")
        self.assertIn("| attack | 25 |", report)
        self.assertIn("| defence | 20 |", report)


if __name__ == "__main__":
    unittest.main()

"""Tests of the K400 calibration (plain Python: python -m unittest discover -s tools/monster-calibration).

The synthetic cases check the fits and the chance rules on made-up points; the real cases check the tracked outputs
of this repository against a fresh run (they need the snapshot of the served build in data/builds, looked for upwards).
"""

import csv
import io
import math
import types
import unittest
from pathlib import Path

import calibrate
import fit

ROOT = Path(__file__).resolve().parents[2]


def point(level, value, family=0, weight=1.0):
    return {"level": level, "value": value, "family": family, "weight": weight}


def slot(target, klass="equipment group", category="equipment", family=0, band=(1, 29)):
    return {"target": target, "class": klass, "category": category, "family": family, "band": band}


def evidence(target, chance, klass="equipment group", category="equipment", family=0, band=(1, 29)):
    return {**slot(target, klass, category, family, band), "chance": chance, "dates": ["2026-12-22"], "source": "x"}


class CurveTest(unittest.TestCase):
    def test_a_power_curve_is_recovered_from_its_own_points(self):
        points = [point(level, 3.0 * level ** 1.5) for level in (2, 5, 10, 20, 40, 80)]
        c = fit.fit_curve("power", points)
        self.assertAlmostEqual(math.exp(c[0]), 3.0, places=9)
        self.assertAlmostEqual(c[1], 1.5, places=9)

    def test_a_curved_cloud_chooses_the_log_quadratic_and_a_flat_one_the_constant(self):
        curved = [point(level, math.exp(1 + 0.2 * math.log(level) + 0.4 * math.log(level) ** 2) * (1.02 if level % 2 else 0.98))
                  for level in range(2, 90, 7)]
        self.assertEqual(fit.choose(curved, ("power", "logquad"))["kind"], "logquad")
        flat = [point(level, 2300 * (1.03 if i % 2 else 0.97)) for i, level in enumerate(range(5, 90, 6))]
        self.assertEqual(fit.choose(flat, ("constant", "power"))["kind"], "constant")

    def test_too_few_points_for_a_form_leave_it_out_and_none_at_all_is_refused(self):
        model = fit.choose([point(10, 100), point(20, 400), point(40, 1600), point(60, 3700)], ("power", "logquad"))
        self.assertEqual(list(model["loo"]), ["power"])
        with self.assertRaises(fit.FitError):
            fit.choose([point(10, 100), point(20, 400)], ("power", "logquad"))

    def test_a_level_outside_every_band_is_refused(self):
        self.assertEqual(fit.band_of(29), (1, 29))
        self.assertEqual(fit.band_of(80), (80, 255))
        with self.assertRaises(fit.FitError):
            fit.band_of(0)


class FactorTest(unittest.TestCase):
    def test_a_family_factor_is_shrunk_towards_1_and_an_unmeasured_family_keeps_1(self):
        self.assertEqual(fit.shrunk_factor([]), (1.0, 0))
        factor, n = fit.shrunk_factor([(math.log(2.0), 1.0)])
        self.assertEqual(n, 1)
        self.assertAlmostEqual(factor, math.sqrt(2.0))  # one point against one pseudo-point at 1
        factor, _ = fit.shrunk_factor([(math.log(2.0), 1.0)] * 99)
        self.assertAlmostEqual(factor, 2.0 ** 0.99)

    def test_a_wild_factor_stays_inside_its_range(self):
        self.assertEqual(fit.shrunk_factor([(math.log(1000.0), 1.0)] * 9)[0], fit.FACTOR_RANGE[1])

    def test_a_strong_family_is_predicted_stronger_and_an_unknown_one_by_the_base(self):
        points = [point(level, 10.0 * level ** 2) for level in (5, 10, 20, 40)]
        points += [point(level, 30.0 * level ** 2, family=13) for level in (10, 20, 30)]
        model = fit.fit_model(points, "power")
        strong = fit.predict(model, 25, 13)
        plain = fit.predict(model, 25, 0)
        unknown = fit.predict(model, 25, 99)
        self.assertGreater(strong[0], 1.5 * plain[0])
        self.assertEqual((unknown[1], unknown[2]), (1.0, 0))


class ChanceTest(unittest.TestCase):
    def test_the_same_target_wins_then_the_class_then_the_category_then_every_target(self):
        model = fit.chance_model([evidence(("group", 1), 800), evidence(("group", 1), 900), evidence(("group", 2), 700),
                                  evidence(("group", 9), 450, "potion group", "potion")])
        self.assertEqual(fit.fitted_chance(model, slot(("group", 1)))[:2], (850, "target"))
        self.assertEqual(fit.fitted_chance(model, slot(("group", 5)))[:2], (775, "class and family"))
        self.assertEqual(fit.fitted_chance(model, slot(("item", 7), "potion item", "potion"))[:2], (450, "category"))
        self.assertEqual(fit.fitted_chance(model, slot(("item", 8), "other item", "other"))[:2], (700, "every target"))
        self.assertIsNone(fit.fitted_chance(fit.chance_model([]), slot(("group", 1))))

    def test_a_band_with_two_targets_refines_its_class(self):
        model = fit.chance_model([evidence(("group", 1), 800, family=1), evidence(("group", 2), 600, family=2),
                                  evidence(("group", 3), 100, family=3, band=(60, 79)),
                                  evidence(("group", 4), 300, family=4, band=(60, 79))])
        self.assertEqual(fit.fitted_chance(model, slot(("group", 5), family=5, band=(60, 79)))[:2], (200, "class and band"))
        self.assertEqual(fit.fitted_chance(model, slot(("group", 5), family=5, band=(30, 59)))[:2], (450, "class"))


def row(entry_id, value, monster=100):
    return {"id": entry_id, "MonsterID": monster, "ItemID": value, "Amount": 1}


def fake_inputs(chances, previous=(), lists=None):
    """An Inputs stand-in for the chance rules: the chance file rows, the earlier fit and the lists."""
    lists = lists or calibrate.lists_mod.Lists(
        [row(1, 1), row(2, 610000000),
         row(3, 2)], [])
    head = ["drop_table_id", "slot_number", "item_id", "drop_group_id", "chance", "verified_on", "status", "high", "basis"]
    rows = list(csv.DictReader(io.StringIO(",".join(head) + "\n" + chances)))
    return types.SimpleNamespace(chances=rows, lists=lists,
                                 previous={(int(r["drop_table_id"]), int(r["slot_number"])): r for r in previous})


class ChanceFileTest(unittest.TestCase):
    def test_a_fitted_row_over_a_listed_count_gives_the_count_back(self):
        inp = fake_inputs("100,1,,1,782,,guessed,2703,K400 fit to 2026-12-22: 7.82 %; own count: looted boxes\n"
                          "100,3,,2,782,,guessed,,K400 fit to 2026-12-22: 7.82 %\n")
        own = calibrate.own_rows(inp)
        self.assertEqual(sorted(own), [(100, 1)])
        self.assertEqual((own[100, 1]["status"], own[100, 1]["chance"], own[100, 1]["basis"], own[100, 1]["high"]),
                         ("listed", "0", "looted boxes", "2703"))

    def test_a_database_copied_before_moves_from_the_copys_0_and_from_the_last_fit_only(self):
        inp = fake_inputs("100,2,610000000,,300,2026-12-22,observed,,measured\n",
                          previous=[{"drop_table_id": "100", "slot_number": "1", "chance": "700"},
                                    {"drop_table_id": "100", "slot_number": "2", "chance": "500"}])
        fitted = [{"drop_table_id": 100, "slot_number": 1, "chance": 800},
                  {"drop_table_id": 100, "slot_number": 3, "chance": 450}]
        changes = [(e.slot, old, new, verified) for e, old, new, verified in calibrate.chance_changes(inp, fitted)]
        # slot 1: the last fit's 700 becomes 800; slot 2: measured since, its 300 replaces the fit's 500; slot 3: new
        self.assertEqual(changes, [(1, 700, 800, None), (2, 500, 300, "2026-12-22"), (3, 0, 450, None)])

    def test_a_slot_another_build_numbers_differently_is_not_fitted(self):
        older = calibrate.lists_mod.Lists([row(1, 1),
                                           row(9, 610000000)], [])
        newer = calibrate.lists_mod.Lists([row(1, 1),
                                           row(2, 2),
                                           row(3, 3)], [])
        same = [calibrate.same_slot(older, 100, e) for e in newer.entries[100]]
        self.assertEqual(same, [True, False, True])


class TargetTest(unittest.TestCase):
    def inputs(self, written=None, decided=(), fitted=()):
        return types.SimpleNamespace(hand={1: {"damage": (10, "guessed"), "defense": (20, "observed")}},
                                     written=written or {}, decided=set(decided), fitted=set(fitted))

    def test_only_a_guessed_cell_nobody_measured_decided_or_fitted_is_a_target(self):
        self.assertTrue(calibrate.is_target(self.inputs(), 1, "damage"))
        self.assertFalse(calibrate.is_target(self.inputs(), 1, "defense"))  # a source of its own
        self.assertFalse(calibrate.is_target(self.inputs(), 1, "maximum_health"))  # no row
        self.assertFalse(calibrate.is_target(self.inputs(decided=[(1, "damage")]), 1, "damage"))
        self.assertFalse(calibrate.is_target(self.inputs(fitted=[(1, "damage")]), 1, "damage"))
        rough = {(1, "damage"): {"status": "guessed", "confidence": "rough"}}
        self.assertFalse(calibrate.is_target(self.inputs(rough), 1, "damage"))
        for estimated in ("rule", "family", "calibrated"):
            row = {(1, "damage"): {"status": "guessed", "confidence": estimated}}
            self.assertTrue(calibrate.is_target(self.inputs(row), 1, "damage"), estimated)


class RewardTest(unittest.TestCase):
    def test_a_reward_of_0_written_by_hand_is_a_decision_and_no_target(self):
        inp = types.SimpleNamespace(hand={1: {"experience": (0, "guessed"), "money": (12, "guessed")}}, written={},
                                    decided=set(), fitted=set())
        self.assertFalse(calibrate.is_target(inp, 1, "experience"))
        self.assertTrue(calibrate.is_target(inp, 1, "money"))

    def test_experience_is_a_share_of_the_monsters_own_hp(self):
        plan = TrackedTest.plan if hasattr(TrackedTest, "plan") else calibrate.plan(ROOT)
        values = {(v["npc_id"], v["column_name"]): v["value"] for v in plan["values"]}
        inp = plan["inputs"]
        checked = 0
        for (npc, column), value in values.items():
            if column != "experience":
                continue
            hp = values.get((npc, "maximum_health")) or inp.current(npc, "maximum_health")[0]
            share = value / hp
            self.assertTrue(0.05 < share < 2.0, (npc, value, hp))
            checked += 1
        self.assertGreater(checked, 100, "vacuum guard")


def wolf_band(plan):
    return calibrate.level_band(plan["inputs"], 55001)


class TrackedTest(unittest.TestCase):
    """The tracked outputs of this repository against a fresh run."""

    @classmethod
    def setUpClass(cls):
        cls.plan = calibrate.plan(ROOT)

    def test_the_tracked_files_are_what_a_run_gives(self):
        stale = [str(p) for p, text in self.plan["files"].items() if not p.is_file() or p.read_text(encoding="utf8") != text]
        self.assertEqual(stale, [])
        self.assertIsNone(self.plan["migration"], "a run would write a migration: run calibrate.py")
        self.assertEqual(calibrate.run(ROOT, check=True), [])

    def test_every_guessed_value_nobody_measured_has_a_value_of_the_fit_and_no_measured_one_has(self):
        inp = self.plan["inputs"]
        written = {(v["npc_id"], v["column_name"]) for v in self.plan["values"]}
        wanted = set()
        for npc in inp.hand:
            level = inp.current(npc, "level")
            if npc in calibrate.EXCLUDED or not level or level[0] <= 0:
                continue
            wanted |= {(npc, c) for c in calibrate.COLUMNS if calibrate.is_target(inp, npc, c)}
        self.assertEqual(written, wanted)
        self.assertGreater(len(written), 400, "vacuum guard")
        self.assertFalse(written & set(inp.decided) | written & inp.fitted)
        self.assertTrue(all(v["basis"].startswith(calibrate.MARK) and v["value"] >= 1 for v in self.plan["values"]))

    def test_a_fitted_value_is_never_below_its_floor(self):
        floors = {f["npc_id"]: f for f in self.plan["floors"]}
        checked = 0
        for v in self.plan["values"]:
            if v["column_name"] in ("maximum_health", "damage"):
                self.assertGreaterEqual(v["value"], floors[v["npc_id"]][v["column_name"] + "_floor"], v)
                checked += 1
        self.assertGreater(checked, 200, "vacuum guard")

    def test_every_monster_of_ours_with_a_list_drops_something(self):
        inp = self.plan["inputs"]
        text = self.plan["files"][ROOT / calibrate.CHANCES]
        dropping = {int(r["drop_table_id"]) for r in csv.DictReader(io.StringIO(text)) if int(r["chance"]) > 0}
        listed = {npc for npc in inp.hand if npc in inp.lists.entries and npc not in calibrate.EXCLUDED
                  and inp.family(npc) not in calibrate.NO_BOX_FAMILIES}
        self.assertGreater(len(listed), 150, "vacuum guard")
        self.assertEqual(sorted(listed - dropping), [])

    def test_the_skill_book_keeps_its_15_percent_only_on_the_four_mini_bosses(self):
        # K404 (4): K236's chance is no evidence for other monsters; their Skill Book slots take a lower fitted rate
        text = self.plan["files"][ROOT / calibrate.CHANCES]
        books = [r for r in csv.DictReader(io.StringIO(text)) if r["item_id"] == "389044000"]
        bosses = {int(r["drop_table_id"]): int(r["chance"]) for r in books if int(r["drop_table_id"]) in range(62010, 62014)}
        self.assertEqual(bosses, {62010: 1500, 62011: 1500, 62012: 1500, 62013: 1500})
        others = [int(r["chance"]) for r in books if int(r["drop_table_id"]) not in bosses]
        self.assertGreater(len(others), 50, "vacuum guard")
        self.assertTrue(all(0 < chance < 1500 for chance in others), sorted(set(others)))
        self.assertFalse(any(e["target"] == ("item", 389044000) for e in self.plan["evidence"]))

    def test_the_titans_arena_lists_keep_their_half_and_are_no_evidence(self):
        # K410 (14): the forum's 50 % (100 % with Farm Premium) holds for the boss's own three lists only; other
        # monsters' equipment groups keep the fit of the field evidence
        text = self.plan["files"][ROOT / calibrate.CHANCES]
        rows = {(int(r["drop_table_id"]), int(r["slot_number"])): int(r["chance"]) for r in csv.DictReader(io.StringIO(text))}
        self.assertEqual({slot: rows[21005, slot] for slot in (3, 4, 5)}, {3: 5000, 4: 5000, 5: 5000})
        self.assertFalse(any(e["target"] in (("group", 56000), ("group", 501), ("group", 56002))
                             for e in self.plan["evidence"]))
        self.assertEqual(rows[20002, 1], 717, "vacuum guard: a field monster's equipment group keeps its fit")

    def test_a_butchery_animal_drops_now_and_then_at_half_the_fit(self):
        # K402 (1): a share of the fit, named in the basis
        fitted = [f for f in self.plan["fitted"] if f["drop_table_id"] in calibrate.BUTCHERY_ANIMALS]
        self.assertGreater(len(fitted), 40, "vacuum guard")
        for f in fitted:
            self.assertIn("K402 (1)", f["basis"])
        model = self.plan["chance_model"]
        wolf = next(f for f in fitted if (f["drop_table_id"], f["slot_number"]) == (55001, 1))
        full = fit.fitted_chance(model, {"target": ("group", 55001), "class": wolf["class"], "category": "other",
                                         "family": 25, "band": wolf_band(self.plan)})[0]
        self.assertEqual(wolf["chance"], max(1, round(full * calibrate.BUTCHERY_SHARE)))

    def test_the_solvers_bound_and_the_easy_dungeon_stay_out_of_the_fit(self):
        refused = {(npc, column): why for npc, column, _, why in self.plan["refused"]}
        self.assertIn("bound", refused[70008, "defense"])
        self.assertIn("EASY", refused[91001, "damage"])
        self.assertFalse(any(p["npc"] == 91001 for p in self.plan["points"]["damage"]))


if __name__ == "__main__":
    unittest.main()

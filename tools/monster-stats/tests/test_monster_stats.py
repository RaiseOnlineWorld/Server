"""python -m unittest discover -s tools/monster-stats/tests

Made-up fights with known answers: the backwards formulas must find the values that made the hits.
"""

import random
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import fights  # noqa: E402
import formulas  # noqa: E402
import monster_stats  # noqa: E402


def draw(rng, chances):
    return rng.choices(list(chances), list(chances.values()))[0]


def tally(values):
    out = {}
    for v in values:
        out[v] = out.get(v, 0) + 1
    return out


class Forward(unittest.TestCase):
    def test_the_worked_examples_of_the_formula_documents(self):
        # formulas-attack-defence.md section 2.7, rows 1, 2 and 4
        for attack, defence, low, high in ((511, 136, 230, 246), (1332, 341, 389, 416), (511, 20, 334, 357)):
            hits = formulas.own_hit("plain", 100, formulas.hit_base(attack, defence))
            self.assertEqual((min(hits), max(hits)), (low, high))
            self.assertAlmostEqual(sum(hits.values()), 1.0)
        # the skill vector: hit 290, attack 1332, defence 50
        hits = formulas.own_hit("strike", 290, formulas.hit_base(1332, 50))
        self.assertEqual((min(hits), max(hits)), (2662, 2822))

    def test_a_strike_adds_its_flat_part_and_a_broken_defence_counts_its_percent(self):
        # K224: the AddDamage of the type-1 row is added to every landed strike (Superior Impact: 50)
        plain = formulas.own_hit("strike", 290, formulas.hit_base(1332, 377))
        flat = formulas.own_hit("strike", 290, formulas.hit_base(1332, 377), 50)
        self.assertEqual(sorted(flat), [v + 50 for v in sorted(plain)])
        # the recorded group of 2026-12-12 at attack 1332 on Mountain Harpie (377, poison 147: 125 more)
        self.assertEqual((min(flat) + 125, max(flat) + 125), (1424, 1499))
        # Torture leaves 70 % of the defence (type_1_apply.rs: attack x 200 / (defence x 70 / 100 + 240))
        self.assertEqual(formulas.hit_base(2176, 377, ac_percent=70), 2176 * 200 // (377 * 70 // 100 + 240))

    def test_the_elemental_term_of_the_formula_document(self):
        # formulas-skill-damage.md section 4.7: 83, 201, 447 - 378
        self.assertEqual(formulas.element(57, 42, 0), 83)
        self.assertEqual(formulas.element(82, 70, 0), 201)
        self.assertEqual(formulas.element(57, 42, 50), 69)

    def test_a_monsters_hit_spans_85_to_115_percent(self):
        normal, great = formulas.monster_hit(100)
        self.assertEqual((min(normal), max(normal), max(great)), (85, 115, 172))


class Backward(unittest.TestCase):
    def test_the_attack_is_found_from_hits_at_three_defences(self):
        rng, groups = random.Random(5), []
        for defence in (60, 140, 170):
            normal, great = formulas.monster_hit(formulas.hit_base(700, defence))
            groups.append((defence, tally(draw(rng, great if rng.random() < 0.05 else normal) for _ in range(40))))
        fit = formulas.solve_attack(groups)
        self.assertLessEqual(fit["low"], 700)
        self.assertGreaterEqual(fit["high"], 700)
        self.assertLess(fit["high"] - fit["low"], 20)
        self.assertEqual(fit["misfits"], 0)

    def test_the_class_passive_is_undone(self):
        rng = random.Random(6)
        normal, _ = formulas.monster_hit(formulas.hit_base(1806, 641))
        groups = [(641, tally(draw(rng, normal) * 85 // 100 for _ in range(100)))]
        fit = formulas.solve_attack(groups, 85)
        self.assertTrue(fit["low"] <= 1806 <= fit["high"])
        self.assertEqual(fit["misfits"], 0)

    def test_the_right_form_wins(self):
        rng = random.Random(7)
        ratio, flat = [], []
        for defence in (60, 170):
            ratio.append((defence, tally(draw(rng, formulas.ratio_form(700)(defence)[0]) for _ in range(40))))
            flat.append((defence, tally(draw(rng, formulas.flat_form(700)(defence)[0]) for _ in range(40))))
        for groups, right, wrong in ((ratio, formulas.ratio_form, formulas.flat_form),
                                     (flat, formulas.flat_form, formulas.ratio_form)):
            self.assertGreater(formulas.solve_attack(groups, form=right)["score"],
                               formulas.solve_attack(groups, form=wrong)["score"] + 10)

    def test_defence_and_resistance_are_found_with_misses_and_killing_hits(self):
        rng, groups, weapons = random.Random(8), [], {(20, 26): (20, 26), (40, 34): (40, 34)}
        for attack, key in ((300, (20, 26)), (900, (40, 34))):
            e = formulas.element(*weapons[key], 15)
            body = formulas.own_hit("arrow", 110, formulas.hit_base(attack, 170))
            hits = [e if rng.random() < 0.04 else draw(rng, body) + e for _ in range(60)]
            groups.append(("arrow", 110, attack, key, tally(hits[:50]), tally(h // 2 for h in hits[50:])))
        fit = formulas.solve_defence(groups, weapons, 600)
        self.assertTrue(fit["low"] <= 170 <= fit["high"], fit)
        self.assertTrue(fit["r_low"] <= 15 <= fit["r_high"], fit)
        self.assertEqual(fit["misfits"], 0)

    def test_defence_is_found_from_strikes_with_a_flat_part_and_under_a_broken_defence(self):
        rng, groups, weapons = random.Random(9), [], {(82, 70): (82, 70)}
        e = formulas.element(82, 70, 147)
        for attack, ac in ((1332, 100), (2176, 100), (2176, 70)):
            body = formulas.own_hit("strike", 290, formulas.hit_base(attack, 377, ac_percent=ac), 50)
            groups.append(("strike", 290, attack, (82, 70), tally(draw(rng, body) + e for _ in range(40)), {}, 50, ac))
        plain = formulas.own_hit("plain", 100, formulas.hit_base(1332, 377))
        groups.append(("plain", 100, 1332, (82, 70), tally(draw(rng, plain) + e for _ in range(40)), {}))
        fit = formulas.solve_defence(groups, weapons, 600)
        self.assertTrue(fit["low"] <= 377 <= fit["high"], fit)
        self.assertTrue(fit["r_low"] <= 147 <= fit["r_high"], fit)
        self.assertEqual(fit["misfits"], 0)
        # without the flat part the strikes and the plain hits do not fit one defence as well
        without = [(*g[:6], 0, g[7]) if len(g) == 8 else g for g in groups]
        self.assertLess(formulas.solve_defence(without, weapons, 600)["score"], fit["score"])

    def test_a_hit_the_formula_cannot_give_is_a_misfit(self):
        normal = formulas.own_hit("plain", 100, formulas.hit_base(500, 100))
        hits = tally([min(normal)] * 10 + [max(normal)] * 10 + [max(normal) * 3])
        fit = formulas.solve_defence([("plain", 100, 500, (10, 0), hits, {})], {(10, 0): (10, 0)}, 400)
        self.assertEqual(fit["misfits"], 1)

    def test_no_hits_give_no_value(self):
        self.assertIsNone(formulas.solve_attack([(100, {})]))
        self.assertIsNone(formulas.solve_defence([("plain", 100, 500, 1, {}, {5: 1})], {1: (10, 0)}))


def session(events, **more):
    return {"actors": {"7": 52015, "8": 52015, "9": 52011}, "profile": {"level": 20, "class": 207}, "hp": {},
            "entries": [], "events": [
                {"t": 0, "what": "level", "level": 20}, {"t": 0, "what": "weapon", "items": [0, 1]},
                {"t": 0, "what": "attributes", "attack": 90, "defence": 60, "attack_bonus": 0, "defence_bonus": 0},
                *events], **more}


def swing(t, actor):
    return {"t": t, "what": "swing", "actor": actor, "index": 0, "away": 200}


def taken(t, damage, by=52015, worn=True):
    return {"t": t, "what": "taken", "by": [by], "damage": damage, "hp": 100, "worn": worn}


class Pairing(unittest.TestCase):
    tables = fights.Tables({1: {"fire_damage": 0, "ice_damage": 0, "lightning_damage": 0, "poison_damage": 26}},
                           {}, {5: {"additional_damage_against_kurians": 110}},
                           {66: {"defense": 0, "defense_percent": 70}, 67: {"defense": 300, "defense_percent": 100}})

    def read(self, events, **more):
        import collections
        facts = collections.defaultdict(fights.new_facts)
        fights.read_session(session(events, **more), self.tables, facts)
        return facts

    def test_each_hit_belongs_to_one_swing_and_a_swing_between_hits_is_a_miss(self):
        f = self.read([swing(1, 7), taken(1.5, 40), swing(3.2, 7), swing(5.4, 7), taken(5.9, 42)])[52015]
        self.assertEqual(sum(f["taken"].values()), 2)
        self.assertEqual((f["swings"], f["missed"]), (3, 1))
        self.assertEqual(f["gaps"], [2.2, 2.2])

    def test_a_hit_without_a_swing_and_a_skill_hit_stay_apart(self):
        skill = {"t": 10.2, "what": "monster_skill", "actor": 7, "call": "AIFlyAtack", "skill": 5}
        f = self.read([taken(5, 40), swing(10, 7), skill, taken(10.6, 90)])[52015]
        self.assertEqual(sum(f["taken"].values()), 0)
        self.assertEqual(sum(f["other_hits"].values()), 1)
        self.assertEqual(sum(f["skill_hits"].values()), 1)

    def test_a_curse_takes_its_swing_and_its_ticks_are_no_hits(self):
        curse = {"t": 1.7, "what": "curse", "skill": 99}
        f = self.read([swing(0.1, 7), taken(0.7, 40), swing(1, 7), curse, swing(3, 7), taken(3.4, 12, worn=False),
                       taken(3.7, 41)])[52015]
        self.assertEqual(sorted(k[3] for k in f["taken"]), [40, 41])
        self.assertEqual((dict(f["ticks"]), dict(f["curses"])), ({12: 1}, {99: 1}))
        self.assertEqual((f["swings"], f["missed"]), (3, 0))

    def test_a_curse_outlives_the_change_of_the_zone(self):
        import collections
        facts, buffs = collections.defaultdict(fights.new_facts), {}
        tick = taken(3, 12, worn=False)
        for began, events in ((1000, [{"t": 2, "what": "curse", "skill": 99}]), (1050, [tick]), (1400, [tick])):
            fights.read_session(session(events, began=began), self.tables, facts, buffs)
        self.assertEqual(dict(facts[52015]["ticks"]), {12: 1})

    def test_who_struck_first(self):
        entries = [[52015, 16, 850, 642, 3, 0, 1]]
        hp = {"7": [[0, 850, True], [5, 800, False]], "8": [[0, 850, True], [5, 800, False], [6, 0, False], [7, 850, False]]}
        f = self.read([swing(1, 7), swing(5.5, 8), swing(8, 8)], hp=hp, entries=entries)[52015]
        self.assertEqual((f["unhurt"], f["hurt"]), (2, 1))

    def test_nothing_joins_across_missing_bytes(self):
        f = self.read([], hp={"7": [[0, 850, True], [1, 500, False], [2, None, True], [9, 542, False]]},
                      entries=[[52015, 16, 850, 642, 3, 0, 1]])[52015]
        self.assertEqual(f["rises"], [])

    def test_a_defence_change_starts_a_new_group(self):
        change = {"t": 2, "what": "attributes", "attack": 90, "defence": 143, "attack_bonus": 0, "defence_bonus": 0}
        f = self.read([swing(1, 7), taken(1.5, 45), change, swing(3, 7), taken(3.5, 33)])[52015]
        self.assertEqual({k[0] for k in f["taken"]}, {60, 143})

    def test_buffed_hits_count_at_the_displayed_attack_and_pet_hits_are_not_used(self):
        # K268: the server's hit uses the displayed attack also under an attack buff (K224 removed the
        # difference of G-P3-111), so a buffed hit counts with the attack of its moment
        def hit(t, skill):
            return {"t": t, "what": "dealt", "actor": 7, "damage": 48, "hp": 300, "skill": skill}
        buff = {"t": 2, "what": "buff", "actor": None, "skill": 77, "kind": 4, "seconds": 10}
        stronger = {"t": 2.1, "what": "attributes", "attack": 120, "defence": 60, "attack_bonus": 0, "defence_bonus": 0}
        f = self.read([hit(1, 5), hit(1.5, None), buff, stronger, hit(3, 5), hit(20, 5)])[52015]
        self.assertEqual(sum(f["dealt"].values()), 3)
        self.assertEqual(sorted({k[4] for k in f["dealt"]}), [90, 120])
        self.assertEqual(sum(f["aside"].values()), 1)

    def test_a_broken_defence_files_the_hit_with_the_percent_that_is_left(self):
        def hit(t):
            return {"t": t, "what": "dealt", "actor": 7, "damage": 48, "hp": 300, "skill": 5}
        torture = {"t": 2, "what": "buff", "actor": 7, "skill": 66, "kind": 2, "seconds": 10}
        lowered = {"t": 2, "what": "buff", "actor": 8, "skill": 67, "kind": 2, "seconds": 10}
        f = self.read([hit(1), torture, hit(3), hit(20), lowered, {**hit(4), "actor": 8}])
        self.assertEqual(sorted(k[3] for k in f[52015]["dealt"] for _ in range(f[52015]["dealt"][k])), [70, 100, 100])
        # a defence lowered by an amount has no percent: set aside
        self.assertEqual(dict(f[52015]["aside"]), {"monster's defence lowered by an amount": 1})

    def test_a_fixed_damage_has_no_defence(self):
        hits = [{"t": t, "what": "dealt", "actor": 7, "damage": 20, "hp": 200 - 20 * t, "skill": 5} for t in range(1, 7)]
        f = self.read(hits)[52015]
        self.assertEqual(fights.fixed_damage(f), 20)
        self.assertIsNone(monster_stats.defence_of(f))

    def test_regeneration_rises(self):
        f = self.read([], hp={"7": [[0, 850, True], [1, 500, False], [9, 542, False], [18, 584, False]]},
                      entries=[[52015, 16, 850, 642, 3, 0, 1]])[52015]
        self.assertEqual(f["rises"], [[42, 850], [42, 850]])
        self.assertEqual(f["rise_gaps"], [9])


class Export(unittest.TestCase):
    def entry(self, **more):
        return {"level": {16}, "hp": {850}, "mp": {642}, "seen": 3, "days": {"2026-12-22"}, **more}

    def test_two_values_in_one_build_are_a_contradiction_and_the_newest_build_counts(self):
        import export
        entries = {"2026-12-04": self.entry(hp={800}), "2026-12-17": self.entry(level={16, 17})}
        rows = export.value_rows(1, "", entries, {b: (None, None, fights.new_facts()) for b in entries})
        got = {(r["column"], r["value"]): r["confidence"] for r in rows}
        self.assertEqual(got, {("level", 16): "contradiction", ("level", 17): "contradiction",
                               ("maximum_health", 850): "good", ("maximum_mana", 642): "good"})
        self.assertIn("800", next(r["basis"] for r in rows if r["column"] == "maximum_health"))

    def test_a_value_the_patch_changed_is_outdated(self):
        import export
        old = {"2026-12-04": self.entry()}
        facts = fights.new_facts()
        facts["gaps"] = [1.24] * 9
        rows = export.value_rows(70002, "Mountain Harpie", old, {"2026-12-04": (None, None, facts)})
        got = {r["column"]: (r["value"], r["confidence"]) for r in rows}
        self.assertEqual(got, {"level": (16, "good"), "maximum_health": (850, "outdated"), "maximum_mana": (642, "good"),
                               "attack_delay": (1860, "rough")})

    def test_a_curse_is_a_skill_with_its_chance_and_hp(self):
        import export
        curse = {"t": 1.7, "what": "curse", "skill": 99}
        import collections
        facts = collections.defaultdict(fights.new_facts)
        events = [swing(0.1, 7), taken(0.7, 40), swing(1, 7), curse, swing(3, 7), taken(3.7, 41)]
        fights.read_session(session(events), Pairing.tables, facts)
        row = export.skill_rows(52015, facts[52015], lambda *a: 425, {"2026-12-22"}, ["2026-12-17"], 850)[0]
        self.assertEqual((row["skill_id"], row["kind"], row["times_seen"], row["chance_percent"], row["hp_percent_low"]),
                         (99, "cast", 1, 33.3, 50))

    def test_the_coverage_asks_again_for_what_the_patch_may_have_changed(self):
        import export
        value = {"confidence": "good", "observations": 50, "builds": "2026-12-04"}
        place = {"maps": {"L"}, "boss": False, "bodies": 3}
        old = export.coverage_row(1, "", place, {"maximum_health": value, "damage": value})
        self.assertEqual((old["sight_needed"], old["more_hits_taken"], old["more_hits_dealt"]), ("yes", 10, 10))
        now = export.coverage_row(1, "", place, {c: {**value, "builds": "2026-12-17"} for c in ("maximum_health", "damage")})
        self.assertEqual((now["sight_needed"], now["more_hits_taken"], now["more_hits_dealt"]), ("no", 0, 10))

    def test_the_grades(self):
        import export
        self.assertEqual([export.grade(*x) for x in ((4, 0, 0), (5, 2, 0), (5, 2.1, 0), (50, 0, 1))],
                         ["only seen", "good", "rough", "rough"])


class Files(unittest.TestCase):
    def test_a_recording_without_monsters_says_so(self):
        with self.assertRaises(SystemExit) as stop:
            monster_stats.evaluate([("empty.pcapng", [])])
        self.assertIn("no monster in any recording", str(stop.exception))

    def test_the_same_session_in_two_files_counts_once(self):
        s = {"zone": 7000, "start": "2026-12-22 20:11:00", "events": [1, 2]}
        kept, dropped = monster_stats.once([("a", [s]), ("b", [{**s, "events": [1]}])])
        self.assertEqual((len(kept), dropped, kept[0]["file"]), (1, 1, "a"))


if __name__ == "__main__":
    unittest.main()

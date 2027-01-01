"""Tests of the dungeon monster rows (plain Python: python -m unittest discover -s tools/monster-calibration).

The synthetic cases check the level rule on made-up spawners; the real cases check the committed migration against a
fresh run over the snapshot of the served build (data/builds, looked for upwards) and the recording of 2026-12-26.
"""

import json
import math
import tempfile
import unittest
from pathlib import Path

import dungeon_rows as rows

ROOT = Path(__file__).resolve().parents[2]


def entry(npc, slot, difficulty, rank=0, final=False):
    return rows.Entry(npc=npc, slot=slot, difficulty=difficulty, rank=rank, is_final_boss=final)


class LevelRuleTest(unittest.TestCase):
    RANGES = {1: ["55-85", "60-85", "65-85", "70-85"], 2: ["80-85", "85-85", "NOT ACTIVE", "NOT ACTIVE"],
              3: ["1-85", "1-85"]}

    def test_the_base_level_is_the_lowest_entry_level_and_the_top_where_anyone_enters(self):
        self.assertEqual(rows.base_level("55-85"), 55)
        self.assertEqual(rows.base_level("1-85"), 85)
        self.assertIsNone(rows.base_level("NOT ACTIVE"))

    def test_only_the_difficulties_the_window_offers_count(self):
        self.assertEqual(rows.selectable(self.RANGES[2]), {0: 80, 1: 85})
        self.assertEqual(rows.selectable(self.RANGES[1]), {0: 55, 1: 60, 2: 65, 3: 70})

    def test_the_offsets_come_from_the_measured_dungeon(self):
        entries = [entry(1, "A", 0), entry(2, "B", 0), entry(3, "Boss", 0, rank=255, final=True)]
        measured = {1: 50, 2: 54, 3: 64}
        self.assertEqual(rows.offsets(entries, measured, 55), (-3, 9))

    def test_a_harder_difficulty_of_the_measured_dungeon_steps_the_easy_level_of_its_slot(self):
        entries = [entry(1, "A", 0), entry(11, "A", 1), entry(21, "A", 3), entry(3, "Boss", 0, 255, True),
                   entry(13, "Boss", 1, 255, True)]
        levels = rows.levels_of(entries, {0: 55, 1: 60, 3: 70}, {1: 44, 3: 64}, (-3, 9))
        self.assertEqual(levels[1], (44, "measured"))
        self.assertEqual(levels[11], (49, "step"))
        self.assertEqual(levels[21], (59, "step"))
        self.assertEqual(levels[13], (69, "step"))

    def test_an_unmeasured_dungeon_takes_its_base_level_with_the_offset_of_its_rank(self):
        entries = [entry(5, "A", 0), entry(5, "A", 1), entry(6, "Boss", 1, 255, True), entry(7, "C", 2)]
        levels = rows.levels_of(entries, {0: 80, 1: 85}, {}, (-3, 9))
        self.assertEqual(levels[5], (77, "regular"))  # in two difficulties: the lowest
        self.assertEqual(levels[6], (94, "boss"))
        self.assertNotIn(7, levels)  # a difficulty nobody can choose spawns nothing


class FillRuleTest(unittest.TestCase):
    def test_the_values_follow_npc_stat_section_7_and_k244(self):
        v = rows.values(88, {"title": 0, "family": 0, "rank": 0})
        # the Sevenfold rows of content 0304 at level 88
        self.assertEqual((v["maximum_health"], v["maximum_mana"], v["damage"], v["defense"]), (166812, 12468, 2750, 642))
        self.assertEqual((v["hit_rate"], v["evade_rate"], v["fire_resistance"], v["sword_resistance"]), (257, 448, 341, 0))
        self.assertEqual((v["experience"], v["money"], v["attack_delay"]), (58217.0, 2424.0, 1240.0))


class TwinTest(unittest.TestCase):
    def test_the_factor_is_the_ratio_of_the_fit_curve(self):
        # HP: exp(-1.0407 ln L + 0.5996 ln^2 L), defence L^1.150
        hp = rows.ratio("maximum_health", 44, 49)
        self.assertAlmostEqual(hp, math.exp(-1.0407 * math.log(49 / 44)
                                            + 0.5996 * (math.log(49) ** 2 - math.log(44) ** 2)), places=12)
        self.assertAlmostEqual(rows.ratio("defense", 50, 60), (60 / 50) ** 1.150, places=12)
        for column in rows.TWIN_CURVES:
            self.assertGreater(rows.ratio(column, 44, 49), 1.0, column)
            self.assertEqual(rows.ratio(column, 44, 44), 1.0, column)

    def test_a_harder_twin_takes_the_easy_value_times_the_factor_and_keeps_the_easy_swing(self):
        row = rows.values(49, {"title": 0, "family": 24, "rank": 0})
        easy = {"maximum_health": 7011, "maximum_mana": 5492, "defense": 244, "attack_delay": 3068}
        derived = rows.derive(row, 91001, easy, 44)
        self.assertEqual(row["maximum_health"], math.trunc(7011 * rows.ratio("maximum_health", 44, 49)))
        self.assertEqual(row["defense"], math.trunc(244 * rows.ratio("defense", 44, 49)))
        self.assertEqual(row["maximum_mana"], math.trunc(5492 * rows.ratio("maximum_mana", 44, 49)))
        self.assertEqual(row["attack_delay"], 3068.0)
        # attack was not measured well enough (only seen): the rule value stays, the K400 fit takes it
        self.assertEqual(row["damage"], math.trunc(0.227 * 49 ** 2.10))
        self.assertEqual(sorted(derived), ["attack_delay", "defense", "maximum_health", "maximum_mana"])


class ExclusionTest(unittest.TestCase):
    """A monster another spawner also places gets no row here (review tools-1): the served snapshot holds no such
    monster, so a made-up level export in the shapes of the served one brings one, and the rule is seen leaving it
    out."""
    SHARED, OWN, FIELD = 91001, 91002, 20105  # in the dungeon and a boss point; the dungeon only; a field point only

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        root = Path(folder.name)
        export = root / rows.LEVEL_EXPORT
        export.parent.mkdir(parents=True)
        level = {"path": "RiseOnline/Content/Maps/L_SoloDungeon.umap", "exports": [
            {"name": "dungeonSpawner_1", "class": rows.DUNGEON_CLASS,
             "properties": {"SlotObjeName": "A", "SIDSlotAIList": [{"SSid_2_AB12": self.SHARED},
                                                                   {"SSid_2_AB12": self.OWN}]}},
            # a boss point holds one SlotAIInfo struct, no list (every bossSpawner_C of the served export)
            {"name": "bossSpawner_1", "class": "bossSpawner_C",
             "properties": {"SIDSlotAIList": {"SSid_2_CD34": self.SHARED, "Count_4_EF56": 1}}},
            {"name": "BP_SpawnerSlot_1", "class": "BP_SpawnerSlot_C", "properties": {"SpawnSId": self.FIELD}},
        ]}
        export.write_text(json.dumps(level) + "\n", encoding="utf8")
        self.entries, self.elsewhere = rows.spawners(root, {})
        self.found = rows.levels_of(self.entries[rows.SOLO_LEVEL], {0: 55, 1: 60}, {}, (-3, 9))

    def test_the_other_spawners_fill_elsewhere_and_the_dungeon_spawner_the_entries(self):
        self.assertEqual([(e.npc, e.slot, e.difficulty) for e in self.entries[rows.SOLO_LEVEL]],
                         [(self.SHARED, "A", 0), (self.OWN, "A", 1)])
        self.assertEqual(self.elsewhere, {self.SHARED, self.FIELD})

    def test_a_monster_another_spawner_also_places_gets_no_row(self):
        # vacuum guard: the level rule gives both dungeon monsters a level, so only the exclusion drops one
        self.assertEqual(self.found, {self.SHARED: (52, "regular"), self.OWN: (57, "regular")})
        self.assertEqual(rows.owned(self.found, {}, self.elsewhere), [(self.OWN, (57, "regular"))])

    def test_a_monster_with_a_hand_written_row_gets_no_row(self):
        self.assertEqual(rows.owned(self.found, {self.OWN: {}}, set()), [(self.SHARED, (52, "regular"))])


class RealTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.out = rows.compute(ROOT)

    def test_the_committed_migration_is_what_a_run_writes(self):
        path = ROOT / rows.MIGRATION
        self.assertTrue(path.is_file(), path)
        self.assertEqual(path.read_text(encoding="utf8"), rows.migration(self.out))

    def test_every_monster_land_of_despair_can_spawn_has_a_row(self):
        solo = [e for e in self.out.entries[rows.SOLO_LEVEL] if e.difficulty in self.out.selectable[rows.SOLO_ZONE]]
        self.assertEqual(len({(e.slot, e.difficulty) for e in solo}), 33 * 4)  # vacuum guard: 33 points, 4 difficulties
        self.assertEqual({e.npc for e in solo} - set(self.out.rows), set())

    def test_the_easy_monsters_carry_the_levels_the_official_server_sent(self):
        easy = {npc: self.out.rows[npc]["level"] for npc in range(91001, 91034, 4)}
        self.assertEqual(easy, {91001: 44, 91005: 48, 91009: 49, 91013: 50, 91017: 52, 91021: 54, 91025: 58,
                                91029: 60, 91033: 64})
        self.assertEqual({self.out.level_basis[npc] for npc in easy}, {"measured"})
        # HARD: five levels above (60-85 against 55-85)
        self.assertEqual(self.out.rows[91002]["level"], 49)
        self.assertEqual(self.out.rows[91036]["level"], 79)

    def test_every_harder_land_of_despair_monster_is_at_least_its_easy_twin(self):
        compared = 0
        for npc, twin in self.out.twins.items():
            for column in ("maximum_health", "damage", "defense"):
                if column in self.out.derived[npc]:
                    easy = self.out.easy[twin][column]
                    self.assertGreaterEqual(self.out.rows[npc][column], easy, (npc, twin, column))
                    compared += 1
        self.assertEqual(len(self.out.twins), 27)  # vacuum guard: 9 monsters x HARD, HELL, DEATH
        self.assertEqual(compared, 27 * 3 - 3)  # Ogre 91001's attack was only seen: its twins take the fit

    def test_no_row_of_a_monster_that_also_stands_in_a_field_or_boss_point(self):
        # owned() leaves them out (ExclusionTest sees it drop one); the snapshot's dungeons share no monster with them
        self.assertEqual(set(self.out.rows) & self.out.elsewhere, set())
        self.assertGreater(len(self.out.rows), 200)
        # vacuum guard: the boss points count (one SlotAIInfo struct each): Thunderbreath 21001 of the Death Valley
        # bossSpawner_C, the clan boss 21005 of L_ClanBoss_5v5, the L_ClanDungeon boss points 90027 and 90028
        self.assertLessEqual({21001, 21005, 90027, 90028}, self.out.elsewhere)

    def test_no_monster_that_already_has_a_hand_written_row(self):
        self.assertEqual(set(self.out.rows) & set(self.out.hand), set())


if __name__ == "__main__":
    unittest.main()

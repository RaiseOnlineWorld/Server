"""python -m unittest discover -s tools/gathering-stats (plain Python, no database)."""

import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import generate  # noqa: E402

BUILD = "2026-12-17"
LEVEL = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap"


def point(index, name, x, y, kind):
    return [{"index": index, "class": "ObjetRandomPoint_C", "name": name,
             "properties": {"RootComponent": {"ObjectPath": "/Game/Maps/Dorion/L_Dorion.%d" % (index + 1)}, "ObjeSpawnType": kind}},
            {"index": index + 1, "class": "SceneComponent", "name": "DefaultSceneRoot",
             "properties": {"RelativeLocation": {"X": x, "Y": y, "Z": 0.0}}}]


def node_class(index, cls, kind):
    return {"index": index, "class": cls, "name": cls + "1", "properties": {"GameObjectSpawnType": kind, "SpawnTime": 600.0}}


def life(cls, node, x, y, opened, closed, *tapes):
    return {"level": "L_Dorion", "class": cls, "node": node, "place": [x, y, 0], "opened": opened, "closed": closed,
            "tapes": [list(t) for t in tapes]}


def summary(*lives, day="2026-12-22"):
    return {"build": BUILD, "recordings": [{"day": day, "build": BUILD, "lives": list(lives)}], "unread_tapes": 0}


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        exports = point(1, "Point_A", 0.0, 0.0, "MMOObjeSpawnType::Mining") + point(3, "Point_B", 5000.0, 0.0, "MMOObjeSpawnType::Herbalism")
        exports += [node_class(10, "CopperMine1_C", "MMOObjeSpawnType::Mining"), node_class(11, "Herbalism_Lv1_Rosehip_C", "MMOObjeSpawnType::Herbalism")]
        path = self.root / "data/builds" / BUILD / "data/levels/level-actors.jsonl"
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps({"path": LEVEL, "exports": exports}) + "\n", encoding="utf8")
        (self.root / generate.MIGRATIONS).mkdir(parents=True)

    def rows(self, name):
        import csv
        with open(self.root / generate.FOLDER / name, encoding="utf8", newline="") as f:
            return list(csv.DictReader(f))

    def migration(self, number=9001):
        return (self.root / generate.MIGRATIONS / ("%d_gathering_observed.sql" % number)).read_text(encoding="utf8")


class Points(Folder):
    def test_an_appearance_counts_for_the_nearest_point_of_its_spawn_type_within_its_sphere(self):
        s = summary(life("CopperMine1_C", 0, 400, 300, 0, 10, [0, {"ObjeStatus": 0}]),
                    life("CopperMine1_C", 1, 4900, 0, 0, 10, [0, {"ObjeStatus": 0}]),  # beside the herbalism point: no point of its type
                    life("Herbalism_Lv1_Rosehip_C", 2, 5600, 500, 0, 10, [0, {"ObjeStatus": 0}]))
        generate.run(self.root, s)
        self.assertEqual([(r["level_path"], r["actor_name"], r["times_seen"], r["first_seen_on"]) for r in self.rows("points-seen.csv")],
                         [("/Game/Maps/Dorion/L_Dorion", "Point_A", "1", "2026-12-22"), ("/Game/Maps/Dorion/L_Dorion", "Point_B", "1", "2026-12-22")])
        report = (self.root / generate.FOLDER / "last-run.md").read_text(encoding="utf8")
        self.assertIn("CopperMine1_C at (4900, 0): in no sphere of a point of its spawn type", report)
        self.assertIn("INSERT INTO content.gathering_point_seen", self.migration())

    def test_the_same_summary_again_writes_nothing_and_check_says_so(self):
        s = summary(life("CopperMine1_C", 0, 0, 0, 0, 10, [0, {"ObjeStatus": 0}]))
        generate.run(self.root, s)
        self.assertEqual(generate.run(self.root), [])
        self.assertEqual(generate.run(self.root, check=True), [])

    def test_a_second_recording_adds_and_moves_the_last_day(self):
        generate.run(self.root, summary(life("CopperMine1_C", 0, 0, 0, 0, 10, [0, {"ObjeStatus": 0}])))
        two = summary(life("CopperMine1_C", 0, 0, 0, 0, 10, [0, {"ObjeStatus": 0}]))
        two["recordings"].append({"day": "2026-12-24", "build": BUILD, "lives": [life("CopperMine1_C", 0, 10, 0, 0, 10, [0, {"ObjeStatus": 0}])]})
        self.assertEqual(generate.run(self.root, two, check=True), ["(not written)"])
        generate.run(self.root, two)
        row = self.rows("points-seen.csv")[0]
        self.assertEqual((row["times_seen"], row["first_seen_on"], row["last_seen_on"]), ("2", "2026-12-22", "2026-12-24"))
        self.assertIn("ON CONFLICT (level_path, actor_name) DO UPDATE", self.migration(9002))

    def test_a_summary_with_private_or_unknown_keys_is_refused(self):
        bad = summary(life("CopperMine1_C", 0, 0, 0, 0, 10))
        bad["recordings"][0]["lives"][0]["address"] = "x"
        with self.assertRaises(generate.InputError):
            generate.run(self.root, bad)
        bad = summary()
        bad["file"] = "x"
        with self.assertRaises(generate.InputError):
            generate.run(self.root, bad)
        self.assertFalse((self.root / generate.FOLDER).exists())


class Respawn(Folder):
    def test_a_breaking_followed_by_the_next_appearance_is_a_sample(self):
        s = summary(life("CopperMine1_C", 0, 0, 0, 0, 100, [0, {"ObjeStatus": 0, "TurnItemCurrentCount": 5}],
                         [50, {"ObjeStatus": 2, "TurnItemCurrentCount": 0}], [55, {"ObjeStatus": 1}]),
                    life("CopperMine1_C", 0, 30, 0, 700, 800, [700, {"ObjeStatus": 0, "TurnItemCurrentCount": 5}]))
        generate.run(self.root, s)
        row = self.rows("respawn.csv")[0]
        self.assertEqual((row["node_class"], row["samples"], row["median_seconds"], row["lower_bound_seconds"], row["value_status"]),
                         ("CopperMine1_C", "1", "650.0", "", "observed"))

    def test_without_a_sample_the_longest_time_seen_away_is_a_lower_bound(self):
        s = summary(life("Skin_Zebra_C", 0, 0, 0, 0, 300, [0, {"ObjeStatus": 0}], [250, {"ObjeStatus": 2}], [255, {"ObjeStatus": 1}]),
                    life("Skin_Zebra_C", 1, 0, 0, 0, 500, [0, {"ObjeStatus": 0}], [400, {"ObjeStatus": 2}]))
        generate.run(self.root, s)
        row = self.rows("respawn.csv")[0]
        self.assertEqual((row["samples"], row["median_seconds"], row["lower_bound_seconds"], row["value_status"]),
                         ("0", "", "100.0", "guessed"))
        self.assertIn("(\'Skin_Zebra_C\', 0, NULL, NULL, NULL, 100.0, DATE \'2026-12-22\', \'guessed\'", self.migration())

    def test_a_node_never_broken_gives_no_row(self):
        generate.run(self.root, summary(life("CopperMine1_C", 0, 0, 0, 0, 100, [0, {"ObjeStatus": 0}])))
        self.assertEqual(self.rows("respawn.csv"), [])

    def test_the_tracked_files_of_the_repository_are_in_step(self):
        repository = HERE.parents[1]
        if (repository / generate.FOLDER / "recorded-nodes.json").is_file():
            self.assertIsNone(generate.plan(repository))
        else:
            self.fail("data/official-values/gathering/recorded-nodes.json is missing")


if __name__ == "__main__":
    unittest.main()

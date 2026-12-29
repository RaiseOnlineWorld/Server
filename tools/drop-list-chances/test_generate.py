"""Tests of the measured list chances (plain Python: python -m unittest discover -s tools/drop-list-chances).

The synthetic cases build a tiny snapshot and a tiny recording summary in a temporary checkout; the real case
checks the tracked migration of build 2026-12-17 against that build's lists.
"""

import csv
import hashlib
import io
import json
import re
import tempfile
import unittest
from pathlib import Path

import generate
import lists as lists_mod
import measure

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BUILD = "2026-12-17"
ITEM_A, ITEM_B, ITEM_C, ITEM_D = 610000000, 620000000, 630000000, 640000000
OLD_BUILD = "2026-12-04"
GROUP = 7


def box(monster, items=(), unseen=(), premium=4, drop=20, looted=True, gold=None, day="2026-12-22"):
    return {"monster": monster, "build": BUILD, "day": day, "premium": premium, "drop_percent": drop,
            "looted": looted, "items": [[i, 1] for i in items], "gold": gold, "unseen": list(unseen)}


def write_snapshot(root, monster_rows, pool_rows, build=BUILD):
    folder = Path(root) / "data/builds" / build
    folder.mkdir(parents=True, exist_ok=True)
    manifest = []
    for name, rows in ((lists_mod.MONSTER_LIST, monster_rows), (lists_mod.POOL_LIST, pool_rows)):
        data = "".join(json.dumps(r) + "\n" for r in rows).encode()
        (folder / name).write_bytes(data)
        manifest.append('[[file]]\npath = "%s"\nsha256 = "%s"\nrows = %d\n' % (
            name, hashlib.sha256(data).hexdigest(), len(rows)))
    (folder / "manifest.toml").write_text('client_build = "%s"\n\n%s' % (build, "\n".join(manifest)), encoding="utf8")
    return folder


def monster_row(entry_id, monster, value):
    return {"id": entry_id, "MonsterID": monster, "ItemID": value, "Amount": 1, "Duration": 1, "ExpirationTime": 0,
            "ServerID": "0"}


def pool_row(entry_id, pool, item):
    return {"id": entry_id, "PoolID": pool, "ItemID": item, "Amount": 1, "Duration": 0, "ExpirationTime": 0,
            "ServerID": "0"}


def csv_rows(text):
    return list(csv.DictReader(io.StringIO(text)))


def summary(boxes, behind=()):
    return {"build": BUILD, "boxes": boxes, "behind_gate": [list(x) for x in behind]}


class Checkout:
    """A temporary checkout with the lists of two monsters and an optional decided-chances.csv."""

    def __init__(self, decided=""):
        self.folder = tempfile.TemporaryDirectory()
        self.root = Path(self.folder.name)
        write_snapshot(self.root, [
            monster_row(1, 100, ITEM_A), monster_row(2, 100, GROUP), monster_row(3, 100, ITEM_C),
            monster_row(4, 200, ITEM_A), monster_row(5, 200, ITEM_B),
        ], [pool_row(0, GROUP, ITEM_B), pool_row(1, GROUP, ITEM_C)])
        # the older build: monster 100 named ITEM_D in slot 3; monster 200 had ITEM_C before ITEM_A and ITEM_B
        write_snapshot(self.root, [
            monster_row(1, 100, ITEM_A), monster_row(2, 100, GROUP), monster_row(3, 100, ITEM_D),
            monster_row(4, 200, ITEM_C), monster_row(5, 200, ITEM_A), monster_row(6, 200, ITEM_B),
        ], [pool_row(0, GROUP, ITEM_B), pool_row(1, GROUP, ITEM_C)], OLD_BUILD)
        values = self.root / "data/official-values"
        (values / ("build-%s" % BUILD)).mkdir(parents=True)
        (values / ("build-%s" % BUILD) / "renamed-targets.csv").write_text(
            "drop_table_id,old_item_id,old_drop_group_id,new_item_id,new_drop_group_id,source\n"
            "100,%d,,%d,,the new list names it in the same place\n" % (ITEM_D, ITEM_C), encoding="utf8")
        (values / "decided-chances.csv").write_text(
            "drop_table_id,slot_number,item_id,drop_group_id,chance_10000,status,recorded_on,source\n" + decided,
            encoding="utf8")
        (values / "drop-chances.csv").write_text(
            "drop_table_id,slot_number,item_id,drop_group_id,chance,verified_on,status\n"
            "100,1,%d,,700,2026-12-12,observed\n100,3,%d,,1000,,guessed\n200,1,%d,,0,,listed\n200,3,%d,,5000,,placeholder\n"
            % (ITEM_A, ITEM_D, ITEM_C, ITEM_B),
            encoding="utf8")

    def lists(self):
        return lists_mod.load(self.root / "data/builds" / BUILD)

    def close(self):
        self.folder.cleanup()


class ListsTest(unittest.TestCase):
    def test_a_monsters_rows_in_id_order_are_its_slots_and_small_values_name_pools(self):
        c = Checkout()
        self.addCleanup(c.close)
        entries = c.lists().entries[100]
        self.assertEqual([(e.slot, e.entry_id, e.item_id, e.group_id) for e in entries],
                         [(1, 1, ITEM_A, None), (2, 2, None, GROUP), (3, 3, ITEM_C, None)])

    def test_a_list_that_differs_from_its_manifest_is_refused(self):
        c = Checkout()
        self.addCleanup(c.close)
        path = c.root / "data/builds" / BUILD / lists_mod.POOL_LIST
        path.write_bytes(path.read_bytes() + b'{"id":9,"PoolID":7,"ItemID":1}\n')
        with self.assertRaisesRegex(lists_mod.ListError, "differs from the manifest"):
            c.lists()

    def test_empty_lists_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            write_snapshot(folder, [], [])
            with self.assertRaisesRegex(lists_mod.ListError, "empty"):
                lists_mod.load(Path(folder) / "data/builds" / BUILD)


class EntryTest(unittest.TestCase):
    def setUp(self):
        self.c = Checkout()
        self.addCleanup(self.c.close)
        self.lists = self.c.lists()

    def rows(self, boxes):
        return {(r["npc_id"], r["slot_number"]): r for r in measure.entry_rows(self.lists, boxes)[0]}

    def test_the_premium_is_taken_out_of_the_measured_rate(self):
        # 6 of 10 boxes under +20 %: 60 % / 1.2 = 50 %
        boxes = [box(200, [ITEM_A]) for _ in range(6)] + [box(200) for _ in range(4)]
        row = self.rows(boxes)[200, 1]
        self.assertEqual((row["found"], row["boxes_counted"], row["seen_chance"]), (6, 10, 5000))
        self.assertEqual(row["chance"], 5000)  # rough: written
        self.assertEqual(row["confidence"], measure.ROUGH)
        self.assertEqual(row["status"], "guessed")

    def test_a_box_that_could_not_show_an_item_does_not_count_for_its_entry(self):
        boxes = [box(200, [ITEM_A]), box(200, unseen=[ITEM_A]), box(200, unseen=[ITEM_B])]
        rows = self.rows(boxes)
        self.assertEqual((rows[200, 1]["found"], rows[200, 1]["boxes_counted"]), (1, 2))
        self.assertEqual(rows[200, 2]["boxes_counted"], 2)

    def test_boxes_not_looted_or_of_an_unknown_premium_are_kills_but_not_counted(self):
        boxes = [box(200, [ITEM_A]), box(200, looted=False), box(200, [ITEM_A], premium=None, drop=None)]
        row = self.rows(boxes)[200, 1]
        self.assertEqual((row["kills"], row["boxes"], row["boxes_counted"]), (3, 1, 1))

    def test_an_item_two_entries_of_a_monster_give_counts_for_neither(self):
        # monster 100: ITEM_C is slot 3 and a member of the group in slot 2
        boxes = [box(100, [ITEM_C]), box(100, [ITEM_B]), box(100)]
        rows = self.rows(boxes)
        self.assertEqual(rows[100, 3]["found"], 0)
        self.assertEqual(rows[100, 2]["found"], 1)
        self.assertIn("another entry", rows[100, 3]["warning"])
        self.assertIn("another entry", rows[100, 2]["warning"])

    def test_one_find_is_listed_never_written_and_no_find_keeps_no_chance(self):
        rows = self.rows([box(200, [ITEM_A])] + [box(200) for _ in range(9)])
        self.assertEqual((rows[200, 1]["confidence"], rows[200, 1]["chance"]), (measure.ONCE, None))
        self.assertEqual((rows[200, 2]["confidence"], rows[200, 2]["chance"]), (measure.NONE, None))

    def test_a_narrow_interval_with_enough_finds_is_good(self):
        boxes = [box(200, [ITEM_A]) for _ in range(120)] + [box(200) for _ in range(120)]
        row = self.rows(boxes)[200, 1]
        self.assertEqual((row["confidence"], row["status"], row["chance"]), (measure.GOOD, "observed", 4167))

    def test_the_same_item_on_two_monsters_is_pooled_when_the_counts_agree(self):
        boxes = [box(100, [ITEM_A]) for _ in range(3)] + [box(100) for _ in range(3)]
        boxes += [box(200, [ITEM_A]) for _ in range(3)] + [box(200) for _ in range(3)]
        rows = self.rows(boxes)
        self.assertEqual((rows[100, 1]["pooled_boxes"], rows[100, 1]["pooled_found"]), (12, 6))
        self.assertTrue(rows[200, 1]["pooled"].startswith("over 2 monsters"))
        self.assertEqual((rows[200, 1]["boxes_counted"], rows[200, 1]["found"]), (6, 3))

    def test_a_monster_whose_count_differs_keeps_its_own(self):
        boxes = [box(100, [ITEM_A]) for _ in range(30)] + [box(200) for _ in range(30)]
        rows = self.rows(boxes)
        self.assertEqual(rows[200, 1]["pooled_boxes"], 30)
        self.assertTrue(rows[200, 1]["pooled"].startswith("no:"))


class MemberTest(unittest.TestCase):
    def setUp(self):
        self.c = Checkout()
        self.addCleanup(self.c.close)
        self.lists = self.c.lists()

    def test_a_group_measured_as_a_whole_fills_its_10000_cells(self):
        # group 7 on monster 100 holds ITEM_B and ITEM_C; ITEM_C is ambiguous there, so only ITEM_B is a find
        _, fires = measure.entry_rows(self.lists, [box(100, [ITEM_B]) for _ in range(3)])
        rows = measure.member_rows(self.lists, fires)
        self.assertEqual([(r["item_id"], r["found"], r["weight"]) for r in rows], [(ITEM_B, 3, None), (ITEM_C, 0, None)])
        self.assertIn("not every member", rows[0]["whole_group"])

    def test_dependent_weights_of_a_group_take_its_weakest_status(self):
        rows = measure.member_rows(self.lists, {GROUP: [(100, [ITEM_B])] * 40 + [(100, [ITEM_C])] * 3})
        self.assertEqual([(r["confidence"], r["status"]) for r in rows], [(measure.GOOD, "guessed"), (measure.ROUGH, "guessed")])
        self.assertEqual([r["weight"] for r in rows], [9302, 698])

    def test_weights_of_a_whole_group_sum_to_10000(self):
        self.assertEqual(measure.filled([2, 1]), [6667, 3333])
        self.assertEqual(sum(measure.filled([3, 3, 3])), 10000)

    def test_the_placeholder_is_the_copys(self):
        self.assertEqual([measure.placeholder_weight(i, 3) for i in range(3)], [3334, 3333, 3333])
        self.assertEqual(measure.placeholder_weight(251, 300), 1)


class GenerateTest(unittest.TestCase):
    def plan(self, boxes, decided=""):
        c = Checkout(decided)
        self.addCleanup(c.close)
        return c, generate.plan(c.root, generate.read_summary(self.write(c, summary(boxes)), BUILD), BUILD)

    def write(self, c, data):
        path = c.root / "summary.json"
        path.write_text(json.dumps(data), encoding="utf8")
        return path

    def migration_rows(self, result):
        text = result["files"]["migrations/content/%s" % result["migration"]]
        block = text.split("INSERT INTO measured_list_chance VALUES\n", 1)
        return [] if len(block) < 2 else re.findall(r"^    \((.*)\)[,;]$", block[1].split(";\n", 1)[0] + ";",
                                                   re.MULTILINE)

    def test_the_migration_carries_day_kills_boxes_and_finds_and_the_copys_old_chance(self):
        boxes = [box(200, [ITEM_B]) for _ in range(6)] + [box(200) for _ in range(4)] + [box(200, looted=False)]
        _, result = self.plan(boxes)
        rows = self.migration_rows(result)
        # the copy gives slot 2 of 200 nothing (the file names ITEM_B in slot 3 of the older list); measured 6 of 10 / 1.2;
        # the measurement wins over the re-keyed placeholder of the same slot
        chance = [r for r in rows if r.startswith("200, 2,")]
        self.assertEqual(chance, ["200, 2, 620000000, NULL, 5, 0, 5000, '2026-12-22', 'guessed', 2606, 6932, 11, 10, 10, 6, "
                                  "10, 6, 'measured from the recordings'"])

    def test_a_decision_with_a_source_wins_and_a_placeholder_does_not(self):
        boxes = [box(200, [ITEM_A, ITEM_B]) for _ in range(6)] + [box(200) for _ in range(4)]
        decided = ("200,1,%d,,1500,guessed,,K243 (3): fifteen percent\n"
                   "200,2,%d,,5000,placeholder,,quest item\n") % (ITEM_A, ITEM_B)
        _, result = self.plan(boxes, decided)
        by_slot = {r["slot_number"]: r for r in result["entries"] if r["npc_id"] == 200}
        self.assertTrue(by_slot[1]["written"].startswith("no: decided 1500"))
        self.assertIsNone(by_slot[1]["chance"])
        self.assertTrue(by_slot[2]["written"].startswith("yes (replaces"))
        self.assertEqual([r.split(", ")[:2] for r in self.migration_rows(result) if r.startswith("200,")], [["200", "2"]])

    def test_a_hand_set_chance_whose_slot_moved_follows_its_item_and_none_drops_to_0(self):
        _, result = self.plan([box(100)])
        moved = {(r["npc_id"], r["slot_number"]): r for r in result["rekeyed"]}
        # 200: ITEM_B from slot 3 to slot 2; 100: ITEM_D renamed to ITEM_C in slot 3; the 0 of ITEM_C on 200 stays 0
        self.assertEqual(sorted(moved), [(100, 3), (200, 2)])
        self.assertEqual((moved[200, 2]["chance"], moved[200, 2]["from_slot"], moved[200, 2]["old_chance"]), (5000, 3, 0))
        self.assertEqual((moved[100, 3]["item_id"], moved[100, 3]["chance"]), (ITEM_C, 1000))
        self.assertEqual(result["lost"], [])
        new = {(int(r["drop_table_id"]), int(r["slot_number"])): r for r in csv_rows(result["files"][
            "data/official-values/build-%s/drop-chances.csv" % BUILD])}
        self.assertEqual({k: new[k]["chance"] for k in [(100, 1), (100, 3), (200, 2)]},
                         {(100, 1): "700", (100, 3): "1000", (200, 2): "5000"})
        self.assertNotIn((200, 3), new)
        rows = self.migration_rows(result)
        self.assertIn("200, 2, 620000000, NULL, 5, 0, 5000, NULL, 'placeholder', NULL, NULL, NULL, NULL, NULL, NULL, NULL, "
                      "NULL, 'moved from slot 3 of the 2026-12-04 list'", rows)

    def stale_rows(self, result):
        text = result["files"]["migrations/content/%s" % result["migration"]]
        block = text.split("INSERT INTO old_list_slot VALUES\n", 1)
        return [] if len(block) < 2 else re.findall(r"^    \((.*)\)[,;]$", block[1].split(";\n", 1)[0] + ";",
                                                   re.MULTILINE)

    def test_an_old_slot_the_new_list_no_longer_has_is_deleted_where_the_copy_left_it(self):
        _, result = self.plan([box(100)])
        # 200: ITEM_B moved from slot 3 to slot 2, and the new list has 2 entries: on a database that held the older
        # list the copy keeps slot 3 as an extra row, and ITEM_B would roll twice. 100's slot 3 is still in its list.
        self.assertEqual(self.stale_rows(result), ["200, 3, 620000000, NULL, 2"])
        text = result["files"]["migrations/content/%s" % result["migration"]]
        self.assertIn("DELETE FROM content.monster_drop_slot AS s\nUSING old_list_slot AS v", text)

    def test_every_slot_beyond_the_new_list_is_deleted_moved_or_not(self):
        """K308 (2): only the new lists stay; a slot of the older list beyond the new one goes whatever it held, and
        a monster the new lists do not have keeps none of its older slots (its list length is 0)."""
        c = Checkout()
        self.addCleanup(c.close)
        write_snapshot(c.root, [
            monster_row(1, 100, ITEM_A), monster_row(2, 100, GROUP), monster_row(3, 100, ITEM_D),
            monster_row(4, 200, ITEM_C), monster_row(5, 200, ITEM_A), monster_row(6, 200, ITEM_B),
            monster_row(7, 300, ITEM_A), monster_row(8, 300, GROUP),
        ], [pool_row(0, GROUP, ITEM_B), pool_row(1, GROUP, ITEM_C)], OLD_BUILD)
        result = generate.plan(c.root, generate.read_summary(self.write(c, summary([box(100)])), BUILD), BUILD)
        self.assertEqual(self.stale_rows(result), ["200, 3, 620000000, NULL, 2", "300, 1, 610000000, NULL, 0",
                                                   "300, 2, NULL, 7, 0"])

    def test_a_hand_set_chance_whose_item_left_the_list_is_named_as_lost(self):
        c = Checkout()
        self.addCleanup(c.close)
        path = c.root / ("data/official-values/build-%s/renamed-targets.csv" % BUILD)
        path.write_text(path.read_text(encoding="utf8").splitlines()[0] + "\n", encoding="utf8")
        result = generate.plan(c.root, generate.read_summary(self.write(c, summary([box(100)])), BUILD), BUILD)
        self.assertEqual([(r["npc_id"], r["slot_number"]) for r in result["lost"]], [(100, 3)])

    def test_items_no_entry_gives_are_reported_not_imported(self):
        boxes = [box(200, [ITEM_C]) for _ in range(5)]
        _, result = self.plan(boxes)
        self.assertEqual(result["outside"], [{"npc_id": 200, "item_id": ITEM_C, "boxes_with": 5, "build": BUILD}])
        self.assertNotIn(str(ITEM_C), "".join(r for r in self.migration_rows(result) if r.startswith("200,")))

    def test_a_summary_with_anything_but_the_known_keys_is_refused(self):
        c = Checkout()
        self.addCleanup(c.close)
        private = box(200)
        private["session"] = "a recording's name"
        with self.assertRaisesRegex(generate.InputError, "unknown or missing keys"):
            generate.read_summary(self.write(c, summary([private])), BUILD)

    def test_an_empty_summary_is_refused(self):
        c = Checkout()
        self.addCleanup(c.close)
        with self.assertRaisesRegex(generate.InputError, "no box"):
            generate.read_summary(self.write(c, summary([])), BUILD)

    def test_the_same_input_gives_the_same_bytes(self):
        boxes = [box(200, [ITEM_A]) for _ in range(4)] + [box(200) for _ in range(4)]
        _, first = self.plan(boxes)
        _, second = self.plan(boxes)
        self.assertEqual(first["files"], second["files"])

    def test_a_new_run_never_rewrites_the_migration_already_written(self):
        boxes = [box(200, [ITEM_B]) for _ in range(6)] + [box(200) for _ in range(4)]
        c = Checkout()
        self.addCleanup(c.close)
        first = generate.plan(c.root, generate.read_summary(self.write(c, summary(boxes)), BUILD), BUILD)
        self.assertEqual(first["migration"], generate.NAME)  # the first run's own number
        path = c.root / "migrations/content" / first["migration"]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(first["files"]["migrations/content/%s" % generate.NAME], encoding="utf8", newline="\n")
        again = generate.plan(c.root, generate.read_summary(self.write(c, summary(boxes)), BUILD), BUILD)
        self.assertEqual(again["migration"], generate.NAME)  # the same text: the same file, nothing new
        more = boxes + [box(200, [ITEM_B]) for _ in range(5)]
        later = generate.plan(c.root, generate.read_summary(self.write(c, summary(more)), BUILD), BUILD)
        self.assertEqual(later["migration"], "%04d%s" % (generate.NUMBER + 1, generate.SUFFIX))
        self.assertNotIn("migrations/content/%s" % generate.NAME, later["files"])


class TrackedTest(unittest.TestCase):
    """The tracked run of build 2026-12-17 against its lists (needs the snapshot in data/builds)."""

    def setUp(self):
        folder = ROOT / "data/builds" / BUILD
        if not (folder / lists_mod.MONSTER_LIST).is_file():
            self.fail("the snapshot of %s is not in data/builds: copy its lists there" % BUILD)  # never skipped
        self.lists = lists_mod.load(folder)
        own = sorted((ROOT / "migrations/content").glob("*" + generate.SUFFIX))
        self.text = own[-1].read_text(encoding="utf8")

    def block(self, table):
        part = self.text.split("INSERT INTO %s VALUES\n" % table, 1)
        return [] if len(part) < 2 else [line.strip().rstrip(",;").strip("()").split(", ")
                                         for line in part[1].split(";\n", 1)[0].splitlines()]

    def test_every_chance_of_the_migration_is_an_entry_of_the_lists(self):
        rows = self.block("measured_list_chance")
        self.assertGreater(len(rows), 0)  # the vacuum guard
        by_id = {e.entry_id: e for entries in self.lists.entries.values() for e in entries}
        for row in rows:
            monster, slot, item, group, entry_id, old, new, day = row[:8]
            e = by_id[int(entry_id)]
            self.assertEqual((e.monster, e.slot), (int(monster), int(slot)), row)
            self.assertEqual((e.item_id, e.group_id), (None if item == "NULL" else int(item),
                                                       None if group == "NULL" else int(group)), row)
            self.assertTrue(0 < int(new) <= measure.SCALE and (day == "NULL" or re.fullmatch(r"'\d{4}-\d{2}-\d{2}'", day)), row)

    def test_every_old_slot_the_migration_deletes_is_beyond_its_new_list(self):
        rows = self.block("old_list_slot")
        older = lists_mod.load(ROOT / "data/builds" / OLD_BUILD)
        # K308 (2): every slot of the 2026-12-04 lists beyond the 2026-12-17 ones (524), among them the 18 quest
        # slots of Narun Tower's monsters, Spider 50036's slot 4 (the Phase 4 audit) and Narun's group 11001
        self.assertEqual(len(rows), 524)
        tables = {int(r[0]) for r in rows}
        self.assertTrue({30001, 30003, 30013, 30022, 50036} <= tables, tables)
        self.assertIn(["30013", "8", "NULL", "11001", "6"], rows)
        for monster, slot, item, group, length in rows:
            entries = self.lists.entries.get(int(monster), [])
            self.assertEqual(int(length), len(entries), monster)
            self.assertGreater(int(slot), int(length), monster)
            was = older.entries[int(monster)][int(slot) - 1]
            self.assertEqual((was.item_id, was.group_id), (None if item == "NULL" else int(item),
                                                           None if group == "NULL" else int(group)), monster)

    def test_every_weight_of_the_migration_is_a_member_of_the_lists_and_fills_its_group(self):
        rows = self.block("measured_member_weight")
        members = {m.pool_entry_id: m for ms in self.lists.members.values() for m in ms}
        sums = {}
        for row in rows:
            group, number, item, pool_entry, _, weight = (int(x) for x in row[:6])
            m = members[pool_entry]
            self.assertEqual((m.group_id, m.member_number, m.item_id), (group, number, item), row)
            sums[group] = sums.get(group, 0) + weight
        for group, total in sums.items():
            self.assertEqual(total, measure.SCALE, group)
            self.assertEqual(len([r for r in rows if int(r[0]) == group]), len(self.lists.members[group]), group)

    def test_no_chance_of_the_older_list_drops_to_0_on_the_new_list(self):
        values = ROOT / "data/official-values"
        current = [r for r in csv.DictReader(open(values / "drop-chances.csv", encoding="utf8")) if int(r["chance"] or 0)]
        new = list(csv.DictReader(open(values / ("build-%s/drop-chances.csv" % BUILD), encoding="utf8")))
        renamed = {(r["drop_table_id"], r["old_item_id"], r["old_drop_group_id"]): (r["new_item_id"], r["new_drop_group_id"])
                   for r in csv.DictReader(open(values / ("build-%s/renamed-targets.csv" % BUILD), encoding="utf8"))}
        self.assertGreater(len(current), 200)  # the vacuum guard
        for r in current:
            target = (r["item_id"], r["drop_group_id"])
            target = renamed.get((r["drop_table_id"], *target), target)
            self.assertTrue(any(n["drop_table_id"] == r["drop_table_id"] and (n["item_id"], n["drop_group_id"]) == target
                                and n["chance"] == r["chance"] for n in new),
                            "%s slot %s drops to 0 on the new list" % (r["drop_table_id"], r["slot_number"]))
        for n in new:
            e = self.lists.entries[int(n["drop_table_id"])][int(n["slot_number"]) - 1]
            self.assertEqual(str(e.names()), n["item_id"] or n["drop_group_id"], n)
        moved = [r for r in self.block("measured_list_chance") if any(c.startswith("'moved") for c in r)]
        self.assertEqual(len(moved), 20)  # K266 (3): 18 Narun quest items, Spider 50036's 8001, the Snowman's slot 7

    def test_the_tracked_files_are_what_the_tracked_summary_gives(self):
        self.assertEqual(generate.main(["--check", "--root", str(ROOT), "--build", BUILD]), 0)


if __name__ == "__main__":
    unittest.main()

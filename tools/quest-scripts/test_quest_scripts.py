"""Tests of the quest script tools: python -m unittest discover tools/quest-scripts

They build a small snapshot in a temporary folder; the real one is not needed.
"""

from __future__ import annotations

import contextlib
import io
import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import check  # noqa: E402
import compare  # noqa: E402
import generate  # noqa: E402
import levels  # noqa: E402
import luau  # noqa: E402
import official  # noqa: E402
from quest_data import Snapshot, quest_properties  # noqa: E402

ITEM = 910352000


def quest_record(key: str, **changed) -> dict:
    name = key.rsplit("/", 1)[-1]
    path = f"/Game/MMO/Quests/{key}"
    task = {"ItemToBringItemID": ITEM, "AmountToBring": 2, "SlotName": [], "NpcName": ""}
    properties = {"Name": {"SourceString": f"Title {name}"}, "AssetPath": f"{path}.{name}", "BringTasks": [task]} | changed
    return {"path": path, "exports": [{"Type": "Quest", "Name": name, "Package": path, "Properties": properties}]}


class Tools(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.snapshot = pathlib.Path(folder.name) / "snapshot"
        self.scripts = pathlib.Path(folder.name) / "quests"
        self.write_rows("data/database/monster-info.jsonl", [{"id": 8100, "name": "Darcia"}])
        self.write_rows("live_ram_QUEST_MANAGER.jsonl", [])
        self.write_rows("dump_ram_ITEMEXT_0.jsonl", [{"Num": ITEM, "strName": "Scroll"}])
        self.set_quests("Haddar/Kesme/A", "Haddar/Kesme/B")

    def write_rows(self, name: str, rows: list[dict]):
        path = self.snapshot / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")

    def set_quests(self, *keys: str):
        self.write_rows("data/quests/pak_quest_assets.jsonl", [quest_record(key) for key in keys])

    def script(self, name: str, text: str):
        path = self.scripts / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8", newline="\n")

    def run_tool(self, tool) -> tuple[int, str]:
        arguments = ["tool", "--snapshot", str(self.snapshot), "--scripts", str(self.scripts)]
        output = io.StringIO()
        with mock.patch.object(sys, "argv", arguments), contextlib.redirect_stdout(output):
            code = tool.main()
        return code, output.getvalue()

    def kill_file(self) -> pathlib.Path:
        return self.scripts / "haddar/kill.luau"

    def test_every_quest_is_written_once_and_the_check_is_clean(self):
        self.assertEqual(self.run_tool(generate)[0], 0)
        self.assertEqual(self.kill_file().read_text(encoding="utf-8").count("quest.simple("), 2)
        code, output = self.run_tool(check)
        self.assertEqual(code, 0)
        self.assertIn("2 keys registered", output)

    def test_a_second_run_changes_nothing(self):
        self.run_tool(generate)
        self.assertIn("files: 0 written, 1 already right", self.run_tool(generate)[1])

    def test_a_changed_file_is_never_written_again(self):
        self.run_tool(generate)
        changed = self.kill_file().read_text(encoding="utf-8") + "-- mine\n"
        self.script("haddar/kill.luau", changed)
        self.set_quests("Haddar/Kesme/A", "Haddar/Kesme/B", "Haddar/Kesme/C")
        self.assertEqual(self.run_tool(generate)[0], 0)
        self.assertEqual(self.kill_file().read_text(encoding="utf-8"), changed)
        added = (self.scripts / "haddar/kill_added.luau").read_text(encoding="utf-8")
        self.assertEqual(added.count("quest.simple("), 1)
        self.assertIn('quest.simple("Haddar/Kesme/C")', added)
        self.assertEqual(self.run_tool(check)[0], 0)

    def test_a_special_script_takes_the_plain_line_away(self):
        self.run_tool(generate)
        self.script("special/a.luau", 'quest.define("Haddar/Kesme/A", { accepted = function(ctx) ctx:say("x") end })')
        self.assertEqual(self.run_tool(generate)[0], 0)
        self.assertNotIn("Kesme/A", self.kill_file().read_text(encoding="utf-8"))
        code, output = self.run_tool(check)
        self.assertEqual(code, 0)
        self.assertIn("plain 1, detailed 1", output)

    def test_missing_doubled_and_unknown_keys_are_reported(self):
        self.script("x.luau", 'quest.simple("Haddar/Kesme/A")\nquest.simple("Haddar/Kesme/A")\nquest.simple("No/Quest")\n')
        code, output = self.run_tool(check)
        self.assertEqual(code, 1)
        self.assertIn("quest Haddar/Kesme/B is registered nowhere", output)
        self.assertIn("quest Haddar/Kesme/A is registered 2 times: x.luau:1, x.luau:2", output)
        self.assertIn("unknown quest No/Quest in x.luau:3", output)

    def test_unknown_items_quests_functions_and_fields_are_reported(self):
        self.script(
            "x.luau",
            'quest.simple("Haddar/Kesme/A")\n'
            'quest.define("Haddar/Kesme/B", {\n'
            '    needs = { items = { 999999999 }, quests = { "No/Quest" } },\n'
            '    finished = function(ctx) ctx:teleport(1) end,\n'
            "})\n",
        )
        code, output = self.run_tool(check)
        self.assertEqual(code, 1)
        self.assertIn("x.luau: line 3: item 999999999 does not exist", output)
        self.assertIn("x.luau: line 3: quest No/Quest does not exist", output)
        self.assertIn("x.luau: line 4: ctx:teleport does not exist", output)
        self.assertIn("x.luau: line 4: quest.define knows no field finished", output)
        self.assertIn("4 problems", output)

    def test_the_api_is_the_one_of_the_host(self):
        api = check.Api(check.FUNCTIONS)
        self.assertEqual(len(api.functions), 12)
        self.assertLessEqual({"level", "waive_task", "take_item"}, api.functions)
        hooks = {"can_accept", "accepted", "killed", "can_turn_in", "turned_in"}
        self.assertEqual(api.fields, hooks | {"needs"})

    def test_a_script_of_version_2_is_clean(self):
        self.script(
            "x.luau",
            'quest.simple("Haddar/Kesme/A")\n'
            'quest.define("Haddar/Kesme/B", {\n'
            "    can_turn_in = function(ctx) ctx:waive_task(0) end,\n"
            f"    turned_in = function(ctx) ctx:take_item({ITEM}, 1) end,\n"
            "})\n",
        )
        code, output = self.run_tool(check)
        self.assertEqual(code, 0, output)
        self.assertIn("plain 1, detailed 1", output)

    def test_without_the_function_page_nothing_is_checked(self):
        self.run_tool(generate)
        page = self.snapshot / "missing.md"
        with mock.patch.object(check, "FUNCTIONS", page), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.run_tool(check)[0], 2)

    def test_an_export_beside_the_snapshot_keeps_the_known_npcs_and_marks_the_new_quests(self):
        start = {"NpcID": 8100, "Type": 1, "Status": 1, "AssetPath": "/Game/MMO/Quests/Haddar/Kesme/A.A"}
        self.write_rows("live_ram_QUEST_MANAGER.jsonl", [start])
        old = Snapshot(self.snapshot)
        self.assertEqual([q.state for q in old.quests.values()], ["offered", "unregistered"])
        self.assertFalse(old.borrowed)
        export = self.snapshot.parent / "new.jsonl"
        records = [quest_record(f"Haddar/Kesme/{name}") for name in "ABC"]
        export.write_text("".join(json.dumps(r) + "\n" for r in records + records[:1]), encoding="utf-8")
        new = Snapshot(self.snapshot, export)
        self.assertTrue(new.borrowed)
        self.assertEqual([q.state for q in new.quests.values()], ["offered", "unregistered", "unread"])
        self.assertIn("NOT READ YET", generate.comment(new.quests["Haddar/Kesme/C"], new))
        self.assertIn("this build's own table is not read yet", generate.body_of([new.quests["Haddar/Kesme/A"]], new))
        # A later snapshot that has the quests and lacks the memory tables is the same case.
        later = self.snapshot.parent / "later"
        (later / "data/quests").mkdir(parents=True)
        export.replace(later / "data/quests/pak_quest_assets.jsonl")
        self.assertEqual(Snapshot(later, base=self.snapshot).quests["Haddar/Kesme/C"].state, "unread")

    def test_one_package_with_two_contents_stops(self):
        export = self.snapshot / "twice.jsonl"
        rows = [quest_record("Haddar/Kesme/A"), quest_record("Haddar/Kesme/A", MinLevel=5)]
        self.write_rows("twice.jsonl", rows)
        with self.assertRaisesRegex(ValueError, "stands twice"):
            quest_properties(export)

    def compared(self, *records: dict) -> dict[str, dict]:
        self.write_rows("new.jsonl", list(records))
        rows = compare.rows_of(Snapshot(self.snapshot), Snapshot(self.snapshot, self.snapshot / "new.jsonl"))
        return {row["quest"].rsplit("/", 1)[-1]: row for row in rows}

    def test_the_comparison_names_every_kind_of_change(self):
        task = {"ItemToBringItemID": ITEM, "AmountToBring": 3, "SlotName": ["Wolf1"], "NpcName": ""}
        reward = {"ItemId": 5, "Amount": 1, "PlayerClassType": 0}
        rows = self.compared(
            quest_record("Haddar/Kesme/A", BringTasks=[task], MinLevel=60, exp=10, RewardsItemList=[reward], Odd=1),
            quest_record("Haddar/Kesme/C"),
        )
        self.assertEqual({name: row["status"] for name, row in rows.items()}, {"A": "changed", "B": "removed", "C": "new"})
        self.assertEqual(rows["A"]["changed"], "Odd, count, experience, level, place, reward")
        self.assertIn("1 reward items not in the item table", rows["A"]["notes"])
        words = compare.in_words(rows["A"])
        self.assertIn("level 0+ → 60+", words)
        self.assertIn("2x Scroll (910352000) → bring 3x Scroll", words)
        self.assertEqual(compare.page_of(list(rows.values())).count("\n**3 quests: 1 new, 1 changed, 1 removed, 0 unchanged.**"), 1)

    def test_an_equal_quest_is_unchanged_and_a_shared_key_is_told(self):
        rows = self.compared(
            quest_record("Haddar/Kesme/A"), quest_record("Haddar/Kesme/B"), quest_record("Haddar/Kesme/C", QuestHash=0)
        )
        self.assertEqual(rows["A"]["status"], "unchanged")
        self.assertIn("shares name and key with Haddar/Kesme/A, Haddar/Kesme/B", rows["C"]["notes"])

    def test_the_levels_say_where_everything_stands(self):
        def slot(level: str, name: str, monster: int) -> dict:
            spawned = [{"SSid_2_AB": monster, "Count_4_CD": 5}]
            props = {"SlotName": {"CultureInvariantString": name}, "SIDSlotAIList": spawned}
            return {"level": level, "class": "BP_SpawnerSlot_C", "name": name, "props": props}

        home = "L_HaddarLighlandsNew"
        self.write_rows("preview.jsonl", [
            slot(home, "Wolf1", 1001), slot("L_HaddarLighlands", "Wolf2", 1002),
            {"level": home, "class": "NPC_C", "name": "x", "props": {"SSid": 8100}},
        ])  # fmt: skip
        area = {"class": "QuestAreaRegion_C", "properties": {}}
        boss = {"class": "bossSpawner_C", "properties": slot("", "Boss", 1003)["props"]}
        self.write_rows("older.jsonl", [
            {"path": "a/L_Tower.umap", "exports": [area, boss]},
            {"path": f"a/{home}.umap", "exports": [slot("", "Wolf3", 1004) | {"properties": {}}]},
            {"path": "/Script", "classDefaults": []},
        ])  # fmt: skip
        places = levels.Levels([self.snapshot / "preview.jsonl"], self.snapshot / "older.jsonl")

        def kill(monster: int, *slots: str) -> dict:
            return {"CharacterToKillID": monster, "KillName": f"M{monster}", "NumberOfKills": 1, "SlotName": list(slots)}

        start = {"NpcID": 8100, "Type": 1, "Status": 1, "AssetPath": "/Game/MMO/Quests/Haddar/Kesme/A.A"}
        self.write_rows("live_ram_QUEST_MANAGER.jsonl", [start])
        data = Snapshot(self.snapshot)

        def row(**changed) -> dict[str, str]:
            quest = data.quests["Haddar/Kesme/A"]
            quest.properties = quest_record("Haddar/Kesme/A", **changed)["exports"][0]["Properties"]
            return levels.row_of(quest, data, places, {ITEM: {1001}})

        found = row(BringTasks=[], KillTasks=[kill(1001, "Wolf1", "Wolf2")], RegionalLimit=1)
        self.assertEqual(found["giver stands"], "yes")
        self.assertEqual(found["targets stand"], "yes")
        self.assertEqual(found["spawn slots"], "1 of 2; missing: Wolf2", "the replaced level does not count")
        self.assertEqual(found["quest area"], "L_Tower (as of the older build)")
        found = row(BringTasks=[], KillTasks=[kill(1003), kill(1004), kill(2)])
        self.assertEqual(found["targets stand"], "M1003: L_Tower (as of the older build); M1004: nowhere")
        self.assertEqual(row()["targets stand"], "yes", "the item's monster stands here")
        with self.assertRaisesRegex(ValueError, "no level"):
            self.write_rows("empty.jsonl", [])
            levels.Levels([self.snapshot / "empty.jsonl"])

    def test_the_official_values_are_compared(self):
        recorded = self.snapshot / "official.json"
        seen = {"quest": "Haddar/Kesme/A", "bring": [2], "experience_with_premium": 0, "gold": 0, "items": []}

        def run(*quests: dict) -> tuple[int, str]:
            recorded.write_text(json.dumps({"class": 2, "level": [15, 24], "quests": quests}), encoding="utf-8")
            output = io.StringIO()
            arguments = ["tool", "--snapshot", str(self.snapshot), "--recorded", str(recorded)]
            with mock.patch.object(sys, "argv", arguments), contextlib.redirect_stdout(output):
                with contextlib.redirect_stderr(output):
                    return official.main(), output.getvalue()

        self.assertEqual(run(seen)[0], 0)
        code, output = run(seen | {"gold": 7}, seen | {"quest": "Haddar/Kesme/Z"})
        self.assertEqual(code, 1)
        self.assertIn("gold: official 7, export 0", output)
        self.assertIn("not in the export", output)
        self.assertIn("0 of 2 recorded quests are equal", output)
        self.assertEqual(run()[0], 2)

    def test_a_registration_in_a_comment_or_a_text_does_not_count(self):
        source = '-- quest.simple("a")\n--[[ quest.simple("b") ]]\nlocal t = "quest.simple(1)"\nquest.simple("c")\n'
        found = luau.registrations(luau.tokens(source))
        self.assertEqual([(entry.key, entry.line) for entry in found], [("c", 4)])

    def test_an_open_bracket_names_its_line(self):
        with self.assertRaisesRegex(luau.ScriptProblem, "line 2"):
            luau.tokens('\nquest.simple("a"')

    def test_an_empty_folder_is_not_clean(self):
        self.scripts.mkdir()
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.run_tool(check)[0], 2)


if __name__ == "__main__":
    unittest.main()

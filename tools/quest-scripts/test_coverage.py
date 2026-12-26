"""Tests of the coverage table: python -m unittest discover tools/quest-scripts (from that folder: discover .)

They build a small snapshot in a temporary folder; the real one is not needed.
"""

from __future__ import annotations

import contextlib
import csv
import io
import json
import pathlib
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))

import coverage  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[2]
GIVER, EVENT_GIVER, SPONSOR_GIVER = 7101, 8325, 7114
MONSTER, DUNGEON_MONSTER, WEAK_MONSTER = 5001, 6001, 5002
DROPPED, GROWN, SOLD, NOWHERE, IN_A_GROUP = 610900000, 616300000, 201005001, 650005200, 610800000
GROUP = 9002
DORION = "RiseOnline/Content/Maps/Dorion/L_Dorion.umap"
NARUN = "RiseOnline/Content/Maps/NarunTower/L_NarunTower.umap"
TOWER_GIVER = 7120
SWAMP = "RiseOnline/Content/Maps/SwampDungeon/L_SwampDungeon.umap"
DECISIONS = """
const START: i16 = 1;
const SPONSOR_NPC: i32 = 7114;
const EVENT_NPC: i32 = 8100;
const DORION: i32 = 7000;
const SPONSOR_QUESTS: [(&str, &[i32]); 1] = [
    ("Sonteklif/SonTeklifRed", &[SPONSOR_NPC]),
];
const NEW_YEAR_NPC: i32 = 62019;
const NEW_YEAR_QUESTS: [&str; 1] = [
    "Dino",
];
const NARUN_TOWER: i32 = 19000;
const SWITCHED_ON_ZONES: [i32; 1] = [NARUN_TOWER];
"""


def kill(*targets: int) -> dict:
    names = ("CharacterToKillID", "SecondaryAlternativeCharacterToKillID")
    task = {name: 0 for name in names} | {"NumberOfKills": 10, "SlotName": [], "HourLimitlyTask": False}
    task.update(zip(names, targets))
    return task


def bring(item: int) -> dict:
    return {"ItemToBringItemID": item, "AmountToBring": 2, "SlotName": []}


class Coverage(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name)
        self.snapshot = self.root / "snapshot"
        self.scripts = self.root / "scripts"
        self.quests: list[dict] = []
        self.registrations: list[dict] = []
        self.ready = {MONSTER, DUNGEON_MONSTER}
        self.write("data/database/monster-info.jsonl", [{"id": n, "name": f"M{n}"} for n in (MONSTER, DUNGEON_MONSTER)])
        self.write("dump_ram_ITEMEXT_0.jsonl", [{"Num": DROPPED, "strName": "Larva"}, {"Num": IN_A_GROUP, "strName": "Dust"}])
        self.write("data/levels/level-actors.jsonl", [
            {"path": DORION, "exports": [
                {"class": "NPC_C", "properties": {"SSid": GIVER}},
                {"class": "NPC_C", "properties": {"SSid": SPONSOR_GIVER}},
                {"class": "BP_SpawnerSlot_C", "properties": {"SlotName": "A", "SIDSlotAIList": [{"SSid_1": MONSTER},
                                                                                                {"SSid_2": WEAK_MONSTER}]}},
                {"class": "Toplama_C", "properties": {"PlayerEquipItems": [{"DropItem": [{"ItemId": GROWN}]}]}},
            ]},
            {"path": NARUN, "exports": [
                {"class": "NPC_C", "properties": {"SSid": TOWER_GIVER}},
                {"class": "BP_SpawnerSlot_C", "properties": {"SlotName": "C", "SIDSlotAIList": [{"SSid_1": MONSTER}]}},
            ]},
            {"path": SWAMP, "exports": [
                {"class": "BP_SpawnerSlot_C", "properties": {"SlotName": "B", "SIDSlotAIList": [{"SSid_1": DUNGEON_MONSTER}]}},
            ]},
        ])
        self.write("dump_ram_RATE_INFO_MONSTER.jsonl", [
            {"id": 1, "MonsterID": MONSTER, "ItemID": 3001, "ServerID": "0"},
            {"id": 2, "MonsterID": MONSTER, "ItemID": DROPPED, "ServerID": "0"},
            {"id": 3, "MonsterID": MONSTER, "ItemID": GROUP, "ServerID": "0"},
            {"id": 4, "MonsterID": DUNGEON_MONSTER, "ItemID": NOWHERE, "ServerID": "0"},
            # sold too: a monster is not its only source
            {"id": 5, "MonsterID": MONSTER, "ItemID": SOLD, "ServerID": "0"},
        ])
        self.write("dump_ram_RATE_INFO_MONSTER_POOL.jsonl", [{"id": 0, "PoolID": GROUP, "ItemID": IN_A_GROUP}])
        self.write("dump_ram_SELLINGITEM.jsonl", [{"SellingGroup": 201, "ItemNum": SOLD}])
        self.write("dump_ram_RATE_INFO_EXCHANGE.jsonl", [])
        self.write("dump_ram_RATE_INFO_EXCHANGE_POOL.jsonl", [])
        self.write("data/assets/pak_data_assets.jsonl", [])

    def write(self, name: str, rows: list[dict]):
        path = self.snapshot / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")

    def quest(self, key: str, npc: int | None = GIVER, status: int = 1, zone: int = 7000, **properties):
        name = key.rsplit("/", 1)[-1]
        path = f"/Game/MMO/Quests/{key}"
        values = {"Name": {"SourceString": name}, "AssetPath": f"{path}.{name}",
                  "QuestHash": len(self.quests) + 1} | properties
        self.quests.append({"path": path, "exports": [{"Type": "Quest", "Properties": values}]})
        if npc is not None:
            self.registrations.append({"ID": len(self.registrations) + 1, "ServerID": "0", "ZoneBaseNum": zone,
                                       "NpcID": npc, "Nation": 0, "Type": 1, "AssetPath": f"{path}.{name}",
                                       "Status": status})

    def verdicts(self) -> dict[str, coverage.Verdict]:
        self.write("data/quests/pak_quest_assets.jsonl", self.quests)
        self.write("dump_ram_QUEST_MANAGER.jsonl", self.registrations)
        world = coverage.build_world(self.snapshot, DECISIONS, self.ready)
        return {verdict.quest.key: verdict for verdict in coverage.verdicts(world)}

    def state(self, key: str) -> tuple[str, str]:
        verdict = self.verdicts()[key]
        return verdict.state, verdict.reason

    def test_a_quest_whose_giver_and_target_are_in_a_served_zone_is_playable(self):
        self.quest("Dorion/Kill", KillTasks=[kill(MONSTER)])
        self.assertEqual(self.state("Dorion/Kill"), ("playable", ""))

    def test_a_quest_nobody_offers_says_why(self):
        self.quest("Dorion/Off", status=0, KillTasks=[kill(MONSTER)])
        self.quest("Dorion/Nobody", npc=None, KillTasks=[kill(MONSTER)])
        self.quest("DorionQuest/Chat/Sonteklif/SonTeklifRed", npc=SPONSOR_GIVER, BringTasks=[bring(NOWHERE)])
        found = self.verdicts()
        self.assertEqual(found["Dorion/Off"].state, "not offered")
        self.assertIn("disabled in the official data", found["Dorion/Off"].reason)
        self.assertIn("no registration", found["Dorion/Nobody"].reason)
        self.assertEqual(found["DorionQuest/Chat/Sonteklif/SonTeklifRed"].state, "not offered")
        self.assertIn("K230 (2)", found["DorionQuest/Chat/Sonteklif/SonTeklifRed"].reason)

    def test_a_zone_we_switch_on_offers_its_disabled_quests(self):
        self.quest("NarungardDungeon/Kesme/Tower", npc=TOWER_GIVER, status=0, zone=19000, KillTasks=[kill(MONSTER)])
        self.quest("Dorion/Off", status=0, KillTasks=[kill(MONSTER)])
        found = self.verdicts()
        tower = found["NarungardDungeon/Kesme/Tower"]
        self.assertEqual(tower.state, "playable")
        self.assertIn("K271", tower.reason)
        self.assertEqual(found["Dorion/Off"].state, "not offered")

    def test_the_real_decisions_follow_the_build_in_every_zone(self):
        # K342 (1): Narun Tower follows the build's registrations; no zone is switched on by us.
        text = (ROOT / "tools/ro-import/src/quest_decisions.rs").read_text(encoding="utf-8")
        self.assertEqual(coverage.switched_on_zones(text), set())

    def test_the_quest_of_an_event_npc_waits_for_it(self):
        self.quest("Dorion/Ramadan", npc=EVENT_GIVER, BringTasks=[bring(GROWN)])
        self.assertEqual(self.state("Dorion/Ramadan"), ("waits for its event NPC", "NPC 8325: K219 (4)"))

    def test_a_target_of_a_dungeon_waits_for_that_zone(self):
        self.quest("Dorion/Elite", KillTasks=[kill(MONSTER), kill(DUNGEON_MONSTER)])
        state, reason = self.state("Dorion/Elite")
        self.assertEqual(state, "waits for a zone")
        self.assertIn("Darkness Cavern 17000", reason)

    def test_a_zone_that_is_not_served_is_waited_for(self):
        self.quest("Sevenfold/AyazAta", zone=7500, NeedZones=[7500], KillTasks=[kill(MONSTER)])
        self.assertEqual(self.state("Sevenfold/AyazAta"), ("waits for a zone", "Sevenfold 7500: Phase 7 Task 6"))

    def test_items_from_a_monster_a_group_a_node_or_a_shop_have_a_source(self):
        for name, item in (("Drop", DROPPED), ("Group", IN_A_GROUP), ("Node", GROWN), ("Shop", SOLD)):
            self.quest(f"Dorion/{name}", BringTasks=[bring(item)])
        self.quest("Dorion/Nowhere", BringTasks=[bring(NOWHERE)])
        found = self.verdicts()
        for name in ("Drop", "Group", "Node", "Shop"):
            self.assertEqual(found[f"Dorion/{name}"].state, "playable", name)
        # its only dropper lives in the dungeon
        self.assertEqual(found["Dorion/Nowhere"].state, "waits for a zone")

    def test_an_item_without_any_source_is_not_possible(self):
        self.quest("Dorion/Never", BringTasks=[bring(123456789)])
        self.assertEqual(self.state("Dorion/Never"), ("not possible", "no source for item 123456789"))

    def test_a_monster_without_values_is_no_target(self):
        self.quest("Dorion/Weak", KillTasks=[kill(WEAK_MONSTER)])
        self.assertEqual(self.state("Dorion/Weak"), ("not possible", "task 1: no target in a served zone"))

    def test_a_reward_of_a_possible_quest_is_a_source(self):
        self.quest("Dorion/First", KillTasks=[kill(MONSTER)], RewardsItemList=[{"ItemId": 999000000, "Amount": 1}])
        self.quest("Dorion/Second", BringTasks=[bring(999000000)])
        self.assertEqual(self.verdicts()["Dorion/Second"].state, "playable")

    def test_a_quest_behind_one_that_waits_waits_too(self):
        self.quest("Dorion/Elite", KillTasks=[kill(DUNGEON_MONSTER)])
        lock = {"ObjectName": "Quest'Elite'", "ObjectPath": "/Game/MMO/Quests/Dorion/Elite.0"}
        self.quest("Dorion/After", KillTasks=[kill(MONSTER)], LockQuest=lock)
        state, reason = self.state("Dorion/After")
        self.assertEqual(state, "waits for a zone")
        self.assertIn("Darkness Cavern", reason)

    def test_a_kill_of_the_other_nation_needs_no_monster(self):
        self.quest("DeathValley/Pvp", QuestNation=1, KillTasks=[kill(2)])
        self.quest("DeathValley/Own", QuestNation=1, KillTasks=[kill(1)])
        found = self.verdicts()
        self.assertEqual(found["DeathValley/Pvp"].state, "playable")
        self.assertEqual(found["DeathValley/Own"].state, "not possible")

    def test_the_table_names_each_script_and_reports_a_missing_or_doubled_one(self):
        self.quest("Dorion/Kill", KillTasks=[kill(MONSTER)])
        self.quest("Dorion/Twice", KillTasks=[kill(MONSTER)])
        self.quest("Dorion/None", KillTasks=[kill(MONSTER)])
        (self.scripts / "dorion").mkdir(parents=True)
        (self.scripts / "dorion/kill.luau").write_text(
            'quest.simple("Dorion/Kill")\nquest.simple("Dorion/Twice")\nquest.define("Dorion/Twice", {})\n'
            'quest.simple("No/Quest")\n', encoding="utf-8")
        text, problems = coverage.table(list(self.verdicts().values()), coverage.scripts_of(self.scripts))
        rows = {row["quest"]: row for row in csv.DictReader(io.StringIO(text))}
        self.assertEqual(tuple(rows["Dorion/Kill"].values()),
                         ("Dorion/Kill", "7000", "playable", "", "dorion/kill.luau", "quest.simple"))
        self.assertEqual(problems, ["quest Dorion/None is registered 0 times in the scripts",
                                    "quest Dorion/Twice is registered 2 times in the scripts",
                                    "the scripts register No/Quest, which the build does not have"])

    def item_rows(self, decided: str = "") -> list[dict]:
        found = list(self.verdicts().values())
        world = coverage.build_world(self.snapshot, DECISIONS, self.ready)
        head = ",".join(coverage.DECIDED_COLUMNS) + "\n"
        rows = coverage.decided_rows(io.StringIO(head + decided))
        return list(csv.DictReader(io.StringIO(coverage.item_rows(world, found, rows))))

    def test_only_items_that_only_monsters_give_get_a_placeholder_row(self):
        for name, item in (("Drop", DROPPED), ("Group", IN_A_GROUP), ("Node", GROWN), ("Shop", SOLD)):
            self.quest(f"Dorion/{name}", BringTasks=[bring(item)])
        rows = self.item_rows()
        slots = [(row["drop_table_id"], row["slot_number"], row["item_id"], row["drop_group_id"]) for row in rows]
        self.assertEqual(slots, [(str(MONSTER), "2", str(DROPPED), ""), (str(MONSTER), "3", "", str(GROUP))])
        self.assertTrue(all(row["chance_10000"] == "5000" and row["status"] == "placeholder" for row in rows))
        self.assertIn("needed by Drop", rows[0]["source"])
        self.assertEqual({row["change"] for row in rows}, {"new"})

    def test_a_quest_that_cannot_be_played_asks_for_no_row(self):
        self.quest("Dorion/Off", status=0, BringTasks=[bring(DROPPED)])
        self.quest("Dorion/Ramadan", npc=EVENT_GIVER, BringTasks=[bring(IN_A_GROUP)])
        self.assertEqual(self.item_rows(), [])

    def test_an_item_whose_chance_a_source_decided_gets_no_placeholder(self):
        self.quest("Dorion/Drop", BringTasks=[bring(DROPPED)])
        decided = f"{MONSTER + 7},4,{DROPPED},,1500,observed,,a recording\n"
        self.assertEqual(self.item_rows(decided), [])

    def test_a_placeholder_of_the_older_list_is_kept_or_named_as_moved(self):
        self.quest("Dorion/Drop", BringTasks=[bring(DROPPED), bring(IN_A_GROUP)])
        decided = (f"{MONSTER},2,{DROPPED},,5000,placeholder,,quest item Larva\n"
                   f"{MONSTER},5,,{GROUP},5000,placeholder,,quest item Dust\n")
        changes = [row["change"] for row in self.item_rows(decided)]
        self.assertEqual(changes, ["same slot as 2026-12-04", "moved from slot 5"])

    def test_the_real_decisions_give_every_switched_off_row(self):
        text = (ROOT / "tools/ro-import/src/quest_decisions.rs").read_text(encoding="utf-8")
        rows = coverage.decisions(text)
        # as the unit test of quest_decisions.rs counts them: 33 sponsor quests, 9 of them at two NPCs; the New Year
        # quests follow the build (K342 (1))
        self.assertEqual(len(rows), 33 + 9)
        self.assertNotIn(("DorionQuest/Chat/Xmass/Dino", 1, 62019, 7000), rows)

    def test_the_monster_rows_of_the_build_count_with_those_of_every_build(self):
        ready = coverage.ready_monsters(coverage.MIGRATIONS)
        self.assertIn(70037, ready)  # Hexcaller, content 0175 (phase-5/switch-17; its build-folder 0173 is gone)
        self.assertIn(70032, ready)  # Paralyzed Dragonkin, migrations/content/0111
        self.assertNotIn(65012, ready)  # Frozen Portal: no row, no quest asks for it

    def test_check_refuses_a_table_that_is_not_current(self):
        # no migration gives a monster its values here: the node's item is the source
        self.quest("Dorion/Drop", BringTasks=[bring(GROWN)])
        self.write("data/quests/pak_quest_assets.jsonl", self.quests)
        self.write("dump_ram_QUEST_MANAGER.jsonl", self.registrations)
        (self.scripts / "dorion").mkdir(parents=True)
        (self.scripts / "dorion/collect.luau").write_text('quest.simple("Dorion/Drop")\n', encoding="utf-8")
        decided = self.root / "quest_decisions.rs"
        decided.write_text(DECISIONS, encoding="utf-8")
        (self.root / "migrations").mkdir()
        table, items = self.root / "table.csv", self.root / "items.csv"
        arguments = ["coverage", "--snapshot", str(self.snapshot), "--scripts", str(self.scripts), "--decisions",
                     str(decided), "--migrations", str(self.root / "migrations"), "--csv", str(table), "--items",
                     str(items)]

        def run(*more: str) -> int:
            with mock.patch.object(sys, "argv", arguments + list(more)), contextlib.redirect_stdout(io.StringIO()):
                return coverage.main()

        self.assertEqual(run("--check"), 1)
        self.assertEqual(run(), 0)
        self.assertEqual(run("--check"), 0)
        self.assertIn("Dorion/Drop,7000,playable", table.read_text(encoding="utf-8"))
        table.write_text("changed\n", encoding="utf-8")
        self.assertEqual(run("--check"), 1)


if __name__ == "__main__":
    unittest.main()

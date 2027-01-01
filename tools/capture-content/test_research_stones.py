"""The 2023 rare-stone boss chances (K411 (6), forum F 17981 / F 17980 of 2023-06-01): the hand-kept register
`data/official-values/research-stone-slots.csv` and `research-stone-weights.csv` against the client's lists, and
the hand-written migration content 1002 against the register. Plain Python, no database; the database side is
`crates/ro-content/tests/official_values.rs`. Design: docs/phase-11/rare-stone-boss-chances.md.

    python -m unittest discover -s tools/capture-content
"""

import csv
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import base  # noqa: E402

REPOSITORY = HERE.parents[1]
SLOTS = REPOSITORY / "data/official-values/research-stone-slots.csv"
WEIGHTS = REPOSITORY / "data/official-values/research-stone-weights.csv"
MIGRATION = REPOSITORY / "migrations/content/1002_rare_stone_boss_chances.sql"
# every client build whose lists a database may hold (the copy refuses any other)
BUILDS = ("2026-12-04", "2026-12-17", "2026-12-23")
SLOT_MAXIMUM = 12  # monster_drop_slot.md section 3: positions 1..12
CELLS = 10_000  # a monster group's lottery (monster_drop_group_item.md 2c)

# The client's pool of each tier group (RATE_INFO_MONSTER_POOL, the same in all three builds) and its stones
# (ITEMEXT_22 names).
BLOODSTONE, MANASTONE, SOULSTONE = 650007320, 650007330, 650007340
AGILITY, MIGHT, MAGIC, LIFE, GLORY = 650007160, 650007170, 650007180, 650007200, 650007400
AEGIS, PIERCING, FOCUS, FAITH = 650007300, 650007310, 650007210, 650007190
LUNAS_TEAR, VALOR, FORTITUDE = 650007350, 650007360, 650007370
PROTECTION, XP, FORTUNE = 650007280, 650007380, 650007390
GRACE, PURIFYING, GOLIATH = 650007270, 650007260, 650007290
TIER_POOL = {"S+A": 15001, "A": 15002, "B": 15003, "C": 15004, "D": 15005}
TIER_STONES = {
    "S+A": {BLOODSTONE, MANASTONE, SOULSTONE, AGILITY, MIGHT, MAGIC, LIFE, GLORY},
    "A": {AGILITY, MIGHT, MAGIC, LIFE, GLORY},
    "B": {AEGIS, PIERCING, FOCUS, FAITH, LUNAS_TEAR, VALOR, FORTITUDE},
    "C": {PROTECTION, XP, FORTUNE},
    "D": {GRACE, PURIFYING, GOLIATH},
}

# F 17981 (the boss table), in basis points: every boss of it that has a list in the client
BOSS_CHANCES = {
    20104: ("S+A", 800),  # Overlord
    20106: ("S+A", 800),  # Phoenix
    20101: ("A", 720),  # Centaur Chieftain
    20102: ("A", 640),  # Lizard Dragon
    20103: ("A", 560),  # Cobra King
    20105: ("A", 480),  # Bloodspiller
    20007: ("B", 400),  # Wyvern
    20109: ("B", 400),  # Spider Queen
    21001: ("A", 500),  # Thunderbreath
    20012: ("A", 500),  # Frosthorn
    20013: ("A", 500),  # Gor'Khan
    20208: ("C", 400),  # Naiad
    20209: ("C", 400),  # Chupabat
    20008: ("D", 400),  # Razorclaw
    21011: ("C", 300),  # Revenant (kingdoms column)
}
# F 17980 (the tier image): each stone's share inside its tier group, by (group, stone). The S+A group 15001:
# K412 (4) splits a draw evenly between S and A (guessed), each tier's stones equal inside it (F 17980): A 1,000
# each, S 5,000 over three stones, the first ones one cell more as the copy fills its placeholder.
SHARES = {
    (15001, BLOODSTONE): 1667, (15001, MANASTONE): 1667, (15001, SOULSTONE): 1666,
    (15001, GLORY): 1000, (15001, AGILITY): 1000, (15001, MIGHT): 1000, (15001, MAGIC): 1000, (15001, LIFE): 1000,
    (15002, AGILITY): 2000, (15002, MIGHT): 2000, (15002, MAGIC): 2000, (15002, LIFE): 2000, (15002, GLORY): 2000,
    (15003, AEGIS): 1000, (15003, PIERCING): 1000, (15003, FOCUS): 1000, (15003, FAITH): 1000,
    (15003, LUNAS_TEAR): 2000, (15003, VALOR): 2000, (15003, FORTITUDE): 2000,
    (15004, PROTECTION): 5000, (15004, XP): 2500, (15004, FORTUNE): 2500,
    (15005, GRACE): 4000, (15005, PURIFYING): 4000, (15005, GOLIATH): 2000,
}
S_TIER = {BLOODSTONE, MANASTONE, SOULSTONE}


def register(path):
    with open(path, encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def snapshot(build, table):
    return base.lines(base.find_up(REPOSITORY, "data/builds/%s/dump_ram_%s.jsonl" % (build, table)))


def migration_rows(table):
    """The rows of the migration's `INSERT INTO <table> VALUES` list."""
    words = base.tokens(MIGRATION.read_text(encoding="utf8"))
    for at in range(len(words) - 3):
        if words[at:at + 4] == ["INSERT", "INTO", table, "VALUES"]:
            return base.tuples(words, at + 4)[0]
    return []


def placeholder(index, count):
    """The copy's start weight (tools/ro-import/src/drops/seed.rs, placeholder_member_weight; K172)."""
    return CELLS // count + (1 if index < CELLS % count else 0)


class RegisterAgainstTheClient(unittest.TestCase):
    def test_every_slot_is_a_free_position_of_a_boss_list_and_names_its_tier_group(self):
        rows = register(SLOTS)
        self.assertEqual(len(rows), len(BOSS_CHANCES), "the vacuum guard: one slot per boss of the table with a list")
        for build in BUILDS:
            lists = {}
            for entry in snapshot(build, "RATE_INFO_MONSTER"):
                lists.setdefault(entry["MonsterID"], []).append(entry["ItemID"])
            pools = {}
            for member in snapshot(build, "RATE_INFO_MONSTER_POOL"):
                pools.setdefault(member["PoolID"], set()).add(member["ItemID"])
            for row in rows:
                npc, slot, group = int(row["drop_table_id"]), int(row["slot_number"]), int(row["drop_group_id"])
                with self.subTest(build=build, npc=npc):
                    self.assertIn(npc, lists, "the boss has a display list, so the copy gives it a drop table")
                    self.assertLess(len(lists[npc]), slot, "the copy never numbers a list row there")
                    self.assertLessEqual(slot, SLOT_MAXIMUM)
                    self.assertEqual(group, TIER_POOL[row["tier"]])
                    self.assertEqual(pools[group], TIER_STONES[row["tier"]])
                    self.assertFalse(set(lists[npc]) & set(TIER_POOL.values()), "no list names a stone group itself")

    def test_the_chances_are_those_of_the_forum_table_with_their_source(self):
        rows = register(SLOTS)
        got = {int(r["drop_table_id"]): (r["tier"], int(r["chance_10000"])) for r in rows}
        self.assertEqual(got, BOSS_CHANCES)
        for row in rows:
            self.assertEqual(row["status"], "guessed", "a 2023 table, older than the client's lists: no recording")
            self.assertEqual(row["recorded_on"], "", "research is no recording (K239): verified_on stays NULL")
            for words in ("F 17981", "2023-06-01", "K411 (6)"):
                self.assertIn(words, row["source"])

    def test_the_weights_are_the_tier_shares_in_the_copys_member_order(self):
        rows = register(WEIGHTS)
        self.assertEqual(len(rows), len(SHARES), "the vacuum guard: every member of the five tier groups")
        members = {}
        for member in sorted(snapshot("2026-12-23", "RATE_INFO_MONSTER_POOL"), key=lambda m: m["id"]):
            members.setdefault(member["PoolID"], []).append(member["ItemID"])
        for group in {int(r["drop_group_id"]) for r in rows}:
            mine = sorted((r for r in rows if int(r["drop_group_id"]) == group), key=lambda r: int(r["member_number"]))
            with self.subTest(group=group):
                self.assertEqual([int(r["item_id"]) for r in mine], members[group])
                self.assertEqual([int(r["member_number"]) for r in mine], list(range(1, len(mine) + 1)))
                self.assertEqual([int(r["copy_weight"]) for r in mine],
                                 [placeholder(i, len(mine)) for i in range(len(mine))])
                self.assertEqual(sum(int(r["weight"]) for r in mine), CELLS)
        self.assertEqual({int(r["drop_group_id"]) for r in rows}, set(TIER_POOL.values()))
        s_and_a = [r for r in rows if int(r["drop_group_id"]) == TIER_POOL["S+A"]]
        s_weight = sum(int(r["weight"]) for r in s_and_a if int(r["item_id"]) in S_TIER)
        self.assertEqual(s_weight, CELLS // 2, "K412 (4): an S+A draw is S half the time")
        for row in rows:
            self.assertEqual(int(row["weight"]), SHARES[int(row["drop_group_id"]), int(row["item_id"])])
            self.assertEqual((row["status"], row["recorded_on"]), ("guessed", ""))
            self.assertIn("F 17980", row["source"])
            if int(row["drop_group_id"]) == TIER_POOL["S+A"]:
                self.assertIn("K412 (4)", row["source"])


class MigrationAgainstTheRegister(unittest.TestCase):
    def test_the_migration_writes_exactly_the_registers_rows(self):
        slots = [[int(r["drop_table_id"]), int(r["slot_number"]), int(r["drop_group_id"]), r["tier"],
                  int(r["chance_10000"]), r["status"], r["source"]] for r in register(SLOTS)]
        weights = [[int(r["drop_group_id"]), int(r["member_number"]), int(r["item_id"]), int(r["copy_weight"]),
                    int(r["weight"]), r["status"], r["source"]] for r in register(WEIGHTS)]
        self.assertEqual(migration_rows("research_stone_slot"), slots)
        self.assertEqual(migration_rows("research_stone_weight"), weights)
        self.assertTrue(slots and weights, "the vacuum guard")

    def test_the_migration_is_no_monster_value_source_of_the_generator(self):
        # base.monster_stats reads every hand-written migration that names the monster value table
        self.assertNotIn("npc_" + "stat", MIGRATION.read_text(encoding="utf8"))


if __name__ == "__main__":
    unittest.main()

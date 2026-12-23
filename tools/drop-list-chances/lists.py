"""The drop lists of one client build: which monster names which item or group, and what each group holds.

The lists are the client's RATE_INFO_MONSTER and RATE_INFO_MONSTER_POOL of the build snapshot
(data/builds/<build>/, checked against its manifest). The order is the copy's (`ro-import copy-drops`,
docs/data/tables/monster_drop_slot.md 2d): a monster's rows in `id` order are its slots 1, 2, ...; a value up to
100,000,000 names a pool (the display lists' rule, `POOL_ID_MAXIMUM` of tools/ro-import/src/drops/seed.rs),
a larger one an item.
"""

import hashlib
import json
import tomllib
from collections import defaultdict
from pathlib import Path

MONSTER_LIST = "dump_ram_RATE_INFO_MONSTER.jsonl"
POOL_LIST = "dump_ram_RATE_INFO_MONSTER_POOL.jsonl"
POOL_ID_MAXIMUM = 100_000_000


class ListError(Exception):
    """A list file that is missing, changed or broken."""


class Entry:
    """One row of a monster's list: its slot and what it names."""

    __slots__ = ("entry_id", "monster", "slot", "item_id", "group_id", "amount")

    def __init__(self, entry_id, monster, slot, value, amount):
        self.entry_id, self.monster, self.slot, self.amount = entry_id, monster, slot, amount
        self.item_id = value if value > POOL_ID_MAXIMUM else None
        self.group_id = None if value > POOL_ID_MAXIMUM else value

    def names(self):
        return self.item_id if self.item_id is not None else self.group_id

    def gives(self):
        return "item %d" % self.item_id if self.item_id is not None else "group %d" % self.group_id


class Member:
    """One row of a pool: an item a group can give."""

    __slots__ = ("pool_entry_id", "group_id", "member_number", "item_id", "amount")

    def __init__(self, pool_entry_id, group_id, member_number, item_id, amount):
        self.pool_entry_id, self.group_id, self.member_number = pool_entry_id, group_id, member_number
        self.item_id, self.amount = item_id, amount


class Lists:
    """The lists by monster and by group."""

    def __init__(self, monster_rows, pool_rows):
        self.entries = defaultdict(list)  # monster -> [Entry] in slot order
        for row in sorted(monster_rows, key=lambda r: r["id"]):
            monster = row["MonsterID"]
            slot = len(self.entries[monster]) + 1
            self.entries[monster].append(Entry(row["id"], monster, slot, row["ItemID"], row["Amount"]))
        self.members = defaultdict(list)  # group -> [Member] in member order
        for row in sorted(pool_rows, key=lambda r: r["id"]):
            group = row["PoolID"]
            number = len(self.members[group]) + 1
            self.members[group].append(Member(row["id"], group, number, row["ItemID"], row["Amount"]))
        self.entries, self.members = dict(self.entries), dict(self.members)

    def items_of(self, entry):
        """The items an entry can give (a group's members; an empty group gives none)."""
        if entry.item_id is not None:
            return {entry.item_id}
        return {m.item_id for m in self.members.get(entry.group_id, [])}

    def candidates(self, monster):
        """Every item any entry of the monster can give."""
        return set().union(*(self.items_of(e) for e in self.entries.get(monster, [])))

    def row_count(self):
        return sum(map(len, self.entries.values())), sum(map(len, self.members.values()))


def manifest_hashes(folder):
    path = Path(folder) / "manifest.toml"
    if not path.is_file():
        raise ListError("%s has no manifest.toml" % folder)
    with open(path, "rb") as f:
        return {Path(row["path"]).name: (row["sha256"], row.get("rows")) for row in tomllib.load(f).get("file", [])}


def read_rows(folder, name, hashes):
    path = Path(folder) / name
    if not path.is_file():
        raise ListError("%s is missing in %s" % (name, folder))
    data = path.read_bytes()
    want = hashes.get(name)
    if want is None:
        raise ListError("the manifest of %s does not name %s" % (folder, name))
    if hashlib.sha256(data).hexdigest() != want[0]:
        raise ListError("%s differs from the manifest of its snapshot" % name)
    rows = [json.loads(line) for line in data.decode("utf8").splitlines() if line.strip()]
    if want[1] is not None and len(rows) != want[1]:
        raise ListError("%s holds %d rows, the manifest %d" % (name, len(rows), want[1]))
    return rows


def load(folder):
    """The lists of the snapshot in `folder` (data/builds/<build>)."""
    hashes = manifest_hashes(folder)
    lists = Lists(read_rows(folder, MONSTER_LIST, hashes), read_rows(folder, POOL_LIST, hashes))
    if not lists.entries or not lists.members:
        raise ListError("the lists of %s are empty" % folder)  # the vacuum guard
    return lists

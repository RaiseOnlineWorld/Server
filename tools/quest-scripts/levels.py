"""What the levels of a build hold for the quests: spawn slots, monsters, NPCs, quest areas.

Reads `data/levels/level-actors.jsonl` of a snapshot (one line per level) and the preview form with
one line per actor (`{"level", "class", "name", "props"}`).
"""

from __future__ import annotations

import collections
import pathlib

import generate
from quest_data import END, START, Quest, Snapshot, lines, plain

# Zone folder of a quest -> the level that is played there in client 17.0.0. The levels with the same
# name without "New" are still in the packages; nobody plays them.
HOME = {
    "protean": "L_ProteanKingdomNew",
    "lunaskar": "L_LunaskarKingdomNew",
    "haddar": "L_HaddarLighlandsNew",
    "hagard": "L_HagardCastleNew",
    "dorion": "L_Dorion",
    "death_valley": "L_IsleOfConquest_Revize",
    "narun_tower": "L_NarunTower",
    "event": "L_SevenFold",
    "castle_defence_war": "L_Narungard",
}
REPLACED = {"L_ProteanKingdom", "L_LunaskarKingdom", "L_HaddarLighlands", "L_HagardCastle"}
PLAYERS = (1, 2)
# The same pair as `ro_content::quest::same_monster::PLACED_AS`.
PLACED_AS = {20112: 30009, 20113: 30014}
DROPS = "dump_ram_RATE_INFO_MONSTER.jsonl"
COLUMNS = ("giver stands", "targets stand", "spawn slots", "quest area")


class Levels:
    def __init__(self, files: list[pathlib.Path], fallback: pathlib.Path | None = None):
        """`fallback` gives the levels `files` do not have, from an older build."""
        self.slots: dict[str, set[str]] = collections.defaultdict(set)
        self.monsters: dict[str, set[int]] = collections.defaultdict(set)
        self.npcs: dict[str, set[int]] = collections.defaultdict(set)
        self.areas: collections.Counter = collections.Counter()
        self.read: set[str] = set()
        self.older: set[str] = set()
        for file in files:
            self._add(file, set())
        if not self.read:
            raise ValueError("no level was read")
        if fallback:
            before = set(self.read)
            self._add(fallback, before)
            self.older = self.read - before

    def _add(self, file: pathlib.Path, known: set[str]):
        for record in lines(file):
            if "classDefaults" in record:
                continue
            level = record.get("level") or pathlib.PurePosixPath(record["path"]).stem
            if level in REPLACED or level in known:
                continue
            self.read.add(level)
            for actor in record.get("exports", [record]):
                self._actor(level, actor["class"], actor.get("props", actor.get("properties")) or {})

    def _actor(self, level: str, name: str, values: dict):
        if name == "NPC_C" and values.get("SSid"):
            self.npcs[level].add(values["SSid"])
        elif name == "QuestAreaRegion_C":
            self.areas[level] += 1
        spawned = values.get("SIDSlotAIList")
        if spawned is None:
            return
        self.slots[level].add(plain(values.get("SlotName")))
        for entry in spawned if isinstance(spawned, list) else [spawned]:
            for field, value in entry.items():
                if field.startswith("SSid_") and value:
                    self.monsters[level].add(value)

    def label(self, level: str) -> str:
        return f"{level} (as of the older build)" if level in self.older else level

    def yes(self, home: str | None) -> str:
        return "yes (level of the older build)" if home in self.older else "yes"

    def where(self, ids: set[int], home: str | None, table: dict[str, set[int]]) -> str:
        """`here`, the names of other levels, or `nowhere`."""
        levels = sorted(level for level, there in table.items() if ids & there)
        if home in levels:
            return "here"
        return ", ".join(map(self.label, levels)) or "nowhere"


def droppers(folder: pathlib.Path) -> dict[int, set[int]]:
    found: dict[int, set[int]] = collections.defaultdict(set)
    for row in lines(folder / DROPS):
        found[row["ItemID"]].add(row["MonsterID"])
    return found


def summary(places: list[tuple[str, str]], yes: str) -> str:
    """`yes` when everything is in the quest's own level, else what is elsewhere."""
    if not places:
        return ""
    other = [f"{name}: {place}" for name, place in places if place != "here"]
    return "; ".join(dict.fromkeys(other)) or yes


def giver(quest: Quest, data: Snapshot, levels: Levels, home: str | None) -> str:
    ids = {r["NpcID"] for r in quest.registrations if r["Type"] == START and r["NpcID"]}
    if quest.unread:
        name = plain(quest.properties.get("OwnerNpcName"))
        ids = {number for number, npc in data.npcs.items() if npc == name}
    ends = {r["NpcID"] for r in quest.registrations if r["Type"] == END}
    places = [(f"NPC {'/'.join(map(str, sorted(some)))}", levels.where(some, home, levels.npcs)) for some in (ids, ends) if some]
    return summary(places, levels.yes(home))


def targets(quest: Quest, data: Snapshot, levels: Levels, home: str | None, drops: dict[int, set[int]]) -> str:
    places = []
    for task in quest.rows("KillTasks"):
        ids = {value for field, value in task.items() if field.endswith("CharacterToKillID") and value}
        if ids & set(PLAYERS):
            continue
        ids |= {PLACED_AS[number] for number in ids & PLACED_AS.keys()}
        places.append((plain(task["KillName"]), levels.where(ids, home, levels.monsters)))
    if not quest.flag("OtherNpc"):  # the accept gives the item of a delivery
        for task in quest.rows("BringTasks"):
            item = task["ItemToBringItemID"]
            name = data.items.get(item, item)
            if item in drops:
                places.append((f"a monster that drops {name}", levels.where(drops[item], home, levels.monsters)))
            else:
                places.append((str(name), "no monster drops it"))
    return summary(places, levels.yes(home))


def slots(quest: Quest, levels: Levels, home: str | None) -> str:
    named = {plain(slot) for kind in ("KillTasks", "BringTasks") for task in quest.rows(kind) for slot in task["SlotName"]}
    if not named:
        return ""
    there = levels.slots[home] if home else set().union(*levels.slots.values())
    missing = sorted(named - there)
    return f"{len(named) - len(missing)} of {len(named)}" + (f"; missing: {', '.join(missing)}" if missing else "")


def area(quest: Quest, levels: Levels, home: str | None) -> str:
    if not quest.properties.get("RegionalLimit"):
        return ""
    if home and levels.areas[home]:
        return levels.yes(home)
    return ", ".join(levels.label(level) for level in sorted(levels.areas) if levels.areas[level]) or "nowhere"


def row_of(quest: Quest, data: Snapshot, levels: Levels, drops: dict[int, set[int]]) -> dict[str, str]:
    home = HOME.get(generate.group_of(quest.folder)[0])
    values = (giver(quest, data, levels, home), targets(quest, data, levels, home, drops), slots(quest, levels, home), area(quest, levels, home))
    return dict(zip(COLUMNS, values, strict=True))

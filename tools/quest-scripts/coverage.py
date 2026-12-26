#!/usr/bin/env python3
"""Whether each quest of a build can be played on our server: the coverage table (Phase 5 Task 19, step 3).

Usage: python tools/quest-scripts/coverage.py [--snapshot DIR] [--scripts DIR] [--csv FILE] [--items FILE] [--check]

Reads the snapshot (quests, `QUEST_MANAGER`, monsters, items, levels, drop lists, shops, chests, crafting, fish),
the script folder of the build, our switched-off quests (`tools/ro-import/src/quest_decisions.rs`) and the monster
values of the hand-written migrations (`npc_stat`). It writes two files:

  * `--csv` (default `docs/phase-5/quest-coverage-17.csv`): one row per quest with its zone, its state and the
    script that registers it. The heavy test `ro-server::all_quests_17` reads it and refuses a row whose zone or
    state its own content says otherwise, so the two readings check each other;
  * `--items` (default `docs/phase-5/quest-item-chances-17.csv`): every slot of the build's monster drop lists that
    gives an item a quest asks for and nothing else gives: the rows `decided-chances.csv` needs for that build
    (K239 (2): 50 % until a recording measures them), with the slot numbers `ro-import copy-drops` gives them.

The states (plan, Task 19 step 3):
  playable                 offered, and everything it asks for is in a zone players can enter
  not offered              no NPC and no wheel offers it: the data or one of our decisions (reason)
  waits for a zone         offered, but a zone it needs is not served yet (reason: the zone and the task)
  waits for its event NPC  offered by an event NPC that is not switched on (K219 (4))
  not possible             offered, and nothing named here explains why it cannot be finished: a gap to fix

The rules are those of `crates/ro-server/tests/all_quests/verdict.rs` and `sources.rs`, read from the files and not
from a database. Two are coarser: a shop counts when any selling list of the build has the item (the server asks
the list of an NPC that stands), and a recipe when the build has it (the server asks its menu too).
Exit code 0 = written (or, with --check, current), 1 = --check found a difference or a script is missing,
2 = could not run.
"""

from __future__ import annotations

import argparse
import collections
import csv
import io
import pathlib
import re
import sys
from dataclasses import dataclass, field

import levels as level_data
import quest_data
from quest_data import END, START, WHEEL_PARTY, WHEEL_SOLO, Quest, Snapshot, lines

ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/capture-content"))
import base as content_base  # noqa: E402  (the npc_stat reader of the official-values generator)

BUILD = "2026-12-17"
# The zones players can enter once Phase 5 is accepted (`sources.rs` OPEN_ZONES) and the level each one plays in
# this build (content 0171 for 1000 to 4000, `migrations/build-2026-12-17`).
SERVED = {
    1000: "L_ProteanKingdomNew",
    2000: "L_LunaskarKingdomNew",
    3000: "L_HaddarLighlandsNew",
    3500: "L_ArdenValley",
    4000: "L_HagardCastleNew",
    5000: "L_Narungard",
    6000: "L_IsleOfConquest_Revize",
    7000: "L_Dorion",
    19000: "L_NarunTower",
}
# Levels that are not served yet, with the zone and the task that opens them (docs/phase-5/maps.md section 3).
WAITING_LEVELS = {
    "L_SevenFold": "Sevenfold 7500: Phase 7 Task 6",
    "L_SwampDungeon": "Darkness Cavern 17000: Phase 7 Task 11",
    "L_ClanDungeon": "the clan dungeon: Phase 7 Task 11",
    "L_KalebDungeon": "Kaleb's dungeon 9000: Phase 7 Task 11",
    "L_Svaland": "Svaland 8500: Phase 7 Task 11",
    "L_ClanBoss": "the clan boss 8000: Phase 7 Task 11",
    "L_AbondenersCaveDungeon": "Abandoners' Cave 17500: Phase 7 Task 11",
    "L_LavaDungeon": "the lava dungeon 16500: Phase 7 Task 11",
    "L_SoloDungeon": "the solo dungeon 16000: Phase 7 Task 11",
}
# The content migrations of every build, then those that come with this build (content 0171, 0173).
MIGRATIONS = [ROOT / "migrations/content", ROOT / f"migrations/build-{BUILD}/content"]
WAITING_ZONES = {7500: "Sevenfold 7500: Phase 7 Task 6"}
# Monsters that stand only while their event runs (the seed's SEASONS, content 0542): no source of an item until then.
SEASONAL_MONSTERS = {62002, 62006}
NEW_YEAR = "the Snowmen stand only while the New Year event runs: Phase 7 Task 6"
# The event NPCs that are not switched on (K219 (4)).
EVENT_NPCS = {8100: "K219 (4)", 8325: "K219 (4)"}
# The two kinds of player a kill task can ask for (`KillTarget::LunaskarPlayer`, `ProteanPlayer`).
LUNASKAR_PLAYER, PROTEAN_PLAYER = 1, 2
NATION_LUNASKAR, NATION_PROTEAN = 1, 2
# Up to this a drop list value names a group (`tools/ro-import/src/drops/seed.rs`, POOL_ID_MAXIMUM).
POOL_MAXIMUM = 100_000_000
PLACEHOLDER = 5000
COMBAT = ("level", "maximum_health", "damage", "defense")
STATES = ("playable", "not offered", "waits for a zone", "waits for its event NPC", "not possible")
COLUMNS = ("quest", "zone", "state", "reason", "script", "kind")
DECIDED_COLUMNS = ITEM_COLUMNS = ("drop_table_id", "slot_number", "item_id", "drop_group_id", "chance_10000", "status", "recorded_on",
                "source")
SCRIPT_CALL = re.compile(r'^quest\.(simple|define)\("([^"]+)"', re.MULTILINE)


# --- our decisions ------------------------------------------------------------------------------------------

def decisions(text: str) -> set[tuple[str, int, int, int]]:
    """The switch rows `quest_decisions.rs` writes as off: (key, quest_type, npc, zone_base)."""
    constants = {name: int(value.replace("_", "")) for name, value in re.findall(r"const (\w+): i\d+ = ([\d_]+);", text)}

    def block(name: str) -> str:
        found = re.search(rf"const {name}: [^=]+= \[(.*?)\n\];", text, re.DOTALL)
        if not found:
            raise ValueError(f"quest_decisions.rs: no list {name}")
        return found.group(1)

    zone, start = constants["DORION"], constants["START"]
    rows = set()
    for name, npcs in re.findall(r'\("([^"]+)", &\[([^\]]*)\]\)', block("SPONSOR_QUESTS")):
        for npc in npcs.split(","):
            rows.add((f"DorionQuest/Chat/{name}", start, constants[npc.strip()], zone))
    # The New Year quests follow the build since K342 (1); an older file still names them.
    if "const NEW_YEAR_QUESTS" in text:
        for name in re.findall(r'"([^"]+)"', block("NEW_YEAR_QUESTS")):
            rows.add((f"DorionQuest/Chat/Xmass/{name}", start, constants["NEW_YEAR_NPC"], zone))
    return rows


def switched_on_zones(text: str) -> set[int]:
    """The zones whose disabled start registrations `quest_decisions.rs` switches on (K271: Narun Tower)."""
    constants = {name: int(value.replace("_", "")) for name, value in re.findall(r"const (\w+): i\d+ = ([\d_]+);", text)}
    found = re.search(r"const SWITCHED_ON_ZONES: [^=]+= \[([^\]]*)\];", text)
    if not found:
        # Since K342 (1) every zone follows the build's registrations.
        return set()
    return {constants[name.strip()] for name in found.group(1).split(",") if name.strip()}


SWITCHED_ON = "switched on by us, off in the official data of 2026-12-17: a known difference (K271)"


def decision_reason(key: str) -> str:
    if key.startswith("DorionQuest/Chat/Xmass/"):
        return "switched off until the New Year event (quest_decisions.rs); its Snowman has no source"
    return "a sponsor's quest (K230 (2), K236 (2))"


# --- the world of the served zones ---------------------------------------------------------------------------

def is_active(row: dict) -> bool:
    return row["Status"] == 1 and row["ServerID"] == "0"


@dataclass
class World:
    data: Snapshot
    levels: level_data.Levels
    ready: set[int]
    switched_off: set[tuple[str, int, int, int]] = field(default_factory=set)
    switched_on: set[int] = field(default_factory=set)  # zones
    # item -> how it can be had, the first way found; `ways` holds every way
    sources: dict[int, str] = field(default_factory=dict)
    ways: dict[int, set[str]] = field(default_factory=dict)
    drops: dict[int, list[tuple[int, int, int]]] = field(default_factory=dict)  # item -> (monster, slot, target)
    pools: dict[int, set[int]] = field(default_factory=dict)
    sold: set[int] = field(default_factory=set)
    gathered: dict[str, set[int]] = field(default_factory=dict)  # level -> items
    fished: dict[str, set[int]] = field(default_factory=dict)
    chests: dict[int, set[int]] = field(default_factory=dict)
    recipes: list[tuple[set[int], set[int]]] = field(default_factory=list)

    def spawns(self, npc: int) -> set[int]:
        """The served zones the monster spawns in and can fight."""
        if npc not in self.ready or npc in SEASONAL_MONSTERS:
            return set()
        npcs = {npc} | ({level_data.PLACED_AS[npc]} if npc in level_data.PLACED_AS else set())
        return {zone for zone, level in SERVED.items() if npcs & self.levels.monsters.get(level, set())}

    def waiting_levels(self, npcs: set[int]) -> list[str]:
        return sorted({WAITING_LEVELS[level] for level, there in self.levels.monsters.items()
                       if level in WAITING_LEVELS and npcs & there})

    def stands(self, npc: int, zone: int) -> bool:
        """Whether the NPC stands in the served zone `zone` (0: in any served zone)."""
        zones = SERVED if zone == 0 else [zone] if zone in SERVED else []
        return any(npc in self.levels.npcs.get(SERVED[z], set()) for z in zones)


def is_switched_on(world: World, row: dict) -> bool:
    """A disabled start registration of a zone we switch on (`quest_decisions.rs`, SWITCHED_ON_ZONES)."""
    return (row["Type"] == START and row["Status"] == 0 and row["ServerID"] == "0"
            and row["ZoneBaseNum"] in world.switched_on)


def start_rows(world: World, quest: Quest) -> list[dict]:
    """The active start registrations that our decisions leave on, and those they switch on."""
    return [row for row in quest.registrations
            if row["Type"] == START and (is_active(row) or is_switched_on(world, row)) and row["NpcID"]
            and (quest.key, START, row["NpcID"], row["ZoneBaseNum"]) not in world.switched_off]


def is_wheel(quest: Quest) -> bool:
    return any(row["Type"] in (WHEEL_SOLO, WHEEL_PARTY) and is_active(row) for row in quest.registrations)


def is_offered(world: World, quest: Quest) -> bool:
    return bool(start_rows(world, quest)) or is_wheel(quest)


def zone_of(quest: Quest) -> str:
    """Of the first registration that starts the quest, active or not (`QuestCatalog::zone_of`)."""
    for row in sorted(quest.registrations, key=lambda r: r["ID"]):
        if row["Type"] == START:
            return str(row["ZoneBaseNum"])
        if row["Type"] in (WHEEL_SOLO, WHEEL_PARTY):
            return "wheel"
    return "-"


def read_sources(world: World, folder: pathlib.Path):
    """Drop lists, shops, nodes, fish, chests and recipes of the build."""
    for row in lines(folder / "dump_ram_RATE_INFO_MONSTER_POOL.jsonl"):
        world.pools.setdefault(row["PoolID"], set()).add(row["ItemID"])
    owners = collections.defaultdict(list)
    for row in lines(folder / "dump_ram_RATE_INFO_MONSTER.jsonl"):
        owners[row["MonsterID"]].append(row)
    for monster, rows in owners.items():
        # numbered as the copy numbers them; a row for certain servers only is never written
        for number, row in enumerate(sorted(rows, key=lambda r: r["id"]), 1):
            if row["ServerID"] != "0":
                continue
            target = row["ItemID"]
            items = {target} if target > POOL_MAXIMUM else world.pools.get(target, set())
            for item in items:
                world.drops.setdefault(item, []).append((monster, number, target))
    world.sold = {row["ItemNum"] for row in lines(folder / "dump_ram_SELLINGITEM.jsonl")}
    exchange_pools = collections.defaultdict(set)
    for row in lines(folder / "dump_ram_RATE_INFO_EXCHANGE_POOL.jsonl"):
        exchange_pools[row["PoolID"]].add(row["ItemID"])
    for row in lines(folder / "dump_ram_RATE_INFO_EXCHANGE.jsonl"):
        given = {row["ItemID"]} if row["ItemID"] > POOL_MAXIMUM else exchange_pools.get(row["ItemID"], set())
        world.chests.setdefault(row["ExchangeID"], set()).update(given)
    fish = {}
    for record in lines(folder / "data/assets/pak_data_assets.jsonl"):
        for export in record["exports"]:
            properties = export.get("Properties") or {}
            if export.get("Type") == "MMOFishInfo" and properties.get("DropItem"):
                fish[pathlib.PurePosixPath(record["path"]).stem] = properties["DropItem"]
            elif export.get("Type") == "CraftingExchangeAsset":
                needs = {i["ItemNum"] for i in properties.get("NeedItemArray") or [] if i.get("ItemNum")}
                gives = {i["ItemNum"] for i in properties.get("RewardItemArray") or [] if i.get("ItemNum")}
                world.recipes.append((needs, gives))
    for record in lines(folder / "data/levels/level-actors.jsonl"):
        level = pathlib.PurePosixPath(record["path"]).stem
        if level not in SERVED.values():
            continue
        for actor in record.get("exports", []):
            values = actor.get("properties") or actor.get("props") or {}
            for tool in values.get("PlayerEquipItems") or []:
                for drop in tool.get("DropItem") or []:
                    if drop.get("ItemId"):
                        world.gathered.setdefault(level, set()).add(drop["ItemId"])
        text = str(record)
        world.fished[level] = {item for name, item in fish.items() if f"Baliklar/{name}." in text}


def close_sources(world: World, quests: dict[str, Quest]):
    """Every item with a source in the served zones (`Sources::of`)."""
    def add(item, way):
        world.sources.setdefault(item, way)
        world.ways.setdefault(item, set()).add(way)

    for item, slots in world.drops.items():
        if any(world.spawns(monster) for monster, _, _ in slots):
            add(item, "monster")
    for item in world.sold:
        add(item, "shop")
    for level in SERVED.values():
        for item in world.gathered.get(level, ()):
            add(item, "gathering")
        for item in world.fished.get(level, ()):
            add(item, "fishing")
    while True:
        before = len(world.sources)
        for quest in quests.values():
            asked = [task["ItemToBringItemID"] for task in quest.rows("BringTasks")]
            possible = quest.flag("OtherNpc") or not asked or all(item in world.sources for item in asked)
            if is_offered(world, quest) and possible:
                for reward in quest.rows("RewardsItemList"):
                    add(reward["ItemId"], "quest reward")
        for chest in [item for item in world.sources if item in world.chests]:
            for item in world.chests[chest]:
                add(item, "chest")
        for needs, gives in world.recipes:
            if needs and all(item in world.sources for item in needs):
                for item in gives:
                    add(item, "crafting")
        if len(world.sources) == before:
            return


# --- one quest -----------------------------------------------------------------------------------------------

@dataclass
class Verdict:
    quest: Quest
    zone: str
    state: str
    reason: str
    obstacles: list[str] = field(default_factory=list)
    waits: list[str] = field(default_factory=list)
    npcs: list[str] = field(default_factory=list)


def off_reason(world: World, quest: Quest) -> str:
    if any((quest.key, START, row["NpcID"], row["ZoneBaseNum"]) in world.switched_off
           for row in quest.registrations if row["Type"] == START and is_active(row)):
        return decision_reason(quest.key)
    if not quest.registrations:
        return "no registration in the official data (K219 (3))"
    return "disabled in the official data (K219 (3))"


def obstacles(world: World, quest: Quest) -> tuple[list[str], list[str], list[str]]:
    """(what stops a player, the zones it waits for, the event NPCs it waits for)."""
    found, zones, npcs = [], [], []
    need = set(quest.properties.get("NeedZones") or [])
    here = {zone for zone in SERVED if not need or zone in need}
    if not is_wheel(quest):
        starts = start_rows(world, quest)
        if not any(world.stands(row["NpcID"], row["ZoneBaseNum"]) for row in starts):
            found.append("no NPC that offers it stands in a served zone")
            npcs += sorted({f"NPC {row['NpcID']}: {EVENT_NPCS[row['NpcID']]}" for row in starts
                            if row["NpcID"] in EVENT_NPCS})
            zones += sorted({WAITING_LEVELS[level] for row in starts for level, there in world.levels.npcs.items()
                             if level in WAITING_LEVELS and row["NpcID"] in there})
        ends = [row for row in quest.registrations if row["Type"] == END and is_active(row)]
        if quest.flag("OtherNpc"):
            if not any(world.stands(row["NpcID"], row["ZoneBaseNum"]) for row in ends):
                found.append("no NPC that ends it stands in a served zone")
    if need and not need & set(SERVED):
        found.append(f"needs zone {' or '.join(map(str, sorted(need)))}, not served")
        zones += [WAITING_ZONES.get(zone, f"zone {zone}") for zone in sorted(need)]
    if quest.properties.get("RegionalLimit") and not any(world.levels.areas[SERVED[zone]] for zone in here):
        found.append("its quest area is in no served zone")
    for number, task in enumerate(quest.rows("KillTasks"), 1):
        ids = {value for name, value in task.items() if name.endswith("CharacterToKillID") and value}
        nation = quest.number("QuestNation")
        can = (LUNASKAR_PLAYER in ids and nation != NATION_LUNASKAR) or (PROTEAN_PLAYER in ids and nation != NATION_PROTEAN)
        monsters = ids - {LUNASKAR_PLAYER, PROTEAN_PLAYER}
        if not can and not any(world.spawns(npc) & here for npc in monsters):
            found.append(f"task {number}: no target in a served zone")
            zones += world.waiting_levels(monsters)
        if task.get("HourLimitlyTask") and task.get("MinHourLimit", 0) > task.get("MaxHourLimit", 23):
            found.append(f"task {number}: counts in no hour")
    if not quest.flag("OtherNpc"):  # the accept gives the item of a delivery
        missing = [task["ItemToBringItemID"] for task in quest.rows("BringTasks")
                   if task["ItemToBringItemID"] not in world.sources]
        if missing:
            found.append(f"no source for item {', '.join(map(str, missing))}")
            for item in missing:
                droppers = {monster for monster, _, _ in world.drops.get(item, [])}
                zones += world.waiting_levels(droppers)
                # Dropped by a seasonal monster, or crafted from what one drops (the New Year's Snowman 650005200).
                made_from = {need for needs, gives in world.recipes if item in gives for need in needs}
                seasonal = {monster for need in made_from for monster, _, _ in world.drops.get(need, [])}
                if (droppers | seasonal) & SEASONAL_MONSTERS:
                    zones.append(NEW_YEAR)
                zones += sorted({WAITING_LEVELS[level] for level, there in world.gathered.items()
                                 if level in WAITING_LEVELS and item in there})
    return found, zones, npcs


def gathered_anywhere(world: World, folder: pathlib.Path):
    """Nodes of the levels that are not served, so that a missing item can name the level it grows in."""
    for record in lines(folder / "data/levels/level-actors.jsonl"):
        level = pathlib.PurePosixPath(record["path"]).stem
        if level not in WAITING_LEVELS:
            continue
        for actor in record.get("exports", []):
            values = actor.get("properties") or actor.get("props") or {}
            for tool in values.get("PlayerEquipItems") or []:
                for drop in tool.get("DropItem") or []:
                    if drop.get("ItemId"):
                        world.gathered.setdefault(level, set()).add(drop["ItemId"])


def verdicts(world: World) -> list[Verdict]:
    quests = world.data.quests
    found = {}
    for key, quest in quests.items():
        if not is_offered(world, quest):
            found[key] = Verdict(quest, zone_of(quest), "not offered", off_reason(world, quest))
            continue
        stops, zones, npcs = obstacles(world, quest)
        found[key] = Verdict(quest, zone_of(quest), "", "", stops, zones, npcs)
    by_hash = collections.defaultdict(list)
    for key, quest in quests.items():
        by_hash[quest.properties.get("QuestHash")].append(key)
    # A quest behind one that cannot be finished cannot be finished either (`behind_another`).
    while True:
        possible = {key for key, v in found.items() if not v.state and not v.obstacles}
        changed = False
        for key, verdict in found.items():
            lock = verdict.quest.properties.get("LockQuest")
            if verdict.state or verdict.obstacles or not lock:
                continue
            before = lock_key(lock)
            hashes = quests[before].properties.get("QuestHash") if before in quests else None
            if not any(other in possible for other in by_hash.get(hashes, [])):
                verdict.obstacles.append(f"quest {before} before it cannot be finished")
                if before in found:
                    verdict.waits += found[before].waits
                    verdict.npcs += found[before].npcs
                changed = True
        if not changed:
            break
    for verdict in found.values():
        if verdict.state:
            continue
        if not verdict.obstacles:
            on = any(is_switched_on(world, row) for row in verdict.quest.registrations)
            verdict.state, verdict.reason = "playable", SWITCHED_ON if on else ""
        elif verdict.npcs:
            verdict.state = "waits for its event NPC"
            verdict.reason = "; ".join(dict.fromkeys(verdict.npcs))
        elif verdict.waits:
            verdict.state = "waits for a zone"
            verdict.reason = "; ".join(dict.fromkeys(verdict.waits))
        else:
            verdict.state, verdict.reason = "not possible", "; ".join(verdict.obstacles)
    return [found[key] for key in quests]


def lock_key(lock: dict) -> str:
    """The key of the quest a `LockQuest` reference names: `/Game/MMO/Quests/A/B.0` is `A/B`."""
    package = lock["ObjectPath"].rsplit(".", 1)[0]
    if not package.startswith(quest_data.QUEST_ROOT):
        raise ValueError(f"not a quest reference: {lock['ObjectPath']}")
    return package[len(quest_data.QUEST_ROOT):]


# --- scripts ---------------------------------------------------------------------------------------------------

def scripts_of(folder: pathlib.Path) -> dict[str, list[tuple[str, str]]]:
    """Key -> [(file, kind)] of every registration in the folder."""
    found = collections.defaultdict(list)
    for path in sorted(folder.rglob("*.luau")):
        for kind, key in SCRIPT_CALL.findall(path.read_text(encoding="utf-8")):
            found[key].append((path.relative_to(folder).as_posix(), f"quest.{kind}"))
    return found


# --- the files ---------------------------------------------------------------------------------------------------

def table(found: list[Verdict], scripts: dict[str, list[tuple[str, str]]]) -> tuple[str, list[str]]:
    out, problems = io.StringIO(), []
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(COLUMNS)
    for verdict in found:
        key = verdict.quest.key
        places = scripts.get(key, [])
        if len(places) != 1:
            problems.append(f"quest {key} is registered {len(places)} times in the scripts")
        file, kind = places[0] if places else ("", "")
        writer.writerow((key, verdict.zone, verdict.state, verdict.reason, file, kind))
    for key in sorted(set(scripts) - {v.quest.key for v in found}):
        problems.append(f"the scripts register {key}, which the build does not have")
    return out.getvalue(), problems


def decided_rows(file) -> list[dict]:
    """The rows of `data/official-values/decided-chances.csv` (keyed to the drop lists of 2026-12-04)."""
    return list(csv.DictReader(file))


def item_rows(world: World, found: list[Verdict], decided: list[dict]) -> str:
    """The drop slots of the items that playable quests ask for and only monsters give (K239 (2)).

    An item whose chance a source decided somewhere (K236, K243 (3): not a placeholder) gets no row. The column
    `change` says what the slot was in `decided-chances.csv`: the same slot, a moved one, or new."""
    sourced = {(row["item_id"], row["drop_group_id"]) for row in decided if row["status"] != "placeholder"}
    older = {(row["drop_table_id"], row["item_id"], row["drop_group_id"]): row["slot_number"]
             for row in decided if row["status"] == "placeholder"}
    asked = collections.defaultdict(set)
    for verdict in found:
        quest = verdict.quest
        if verdict.state != "playable" or quest.flag("OtherNpc"):
            continue
        for task in quest.rows("BringTasks"):
            asked[task["ItemToBringItemID"]].add(quest.key.rsplit("/", 1)[-1])
    slots = collections.defaultdict(lambda: (set(), set()))
    for item, quests in asked.items():
        if world.ways.get(item) != {"monster"}:
            continue
        for monster, number, target in world.drops.get(item, []):
            names, needed = slots[monster, number, target]
            names.add(world.data.items.get(item, str(item)))
            needed.update(quests)
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow((*ITEM_COLUMNS, "change"))
    for (monster, number, target), (names, needed) in sorted(slots.items()):
        item, group = (str(target), "") if target > POOL_MAXIMUM else ("", str(target))
        if (item, group) in sourced:
            continue
        word = "quest item" if len(names) == 1 else "quest items"
        source = (f"{word} {', '.join(sorted(names))}: needed by {', '.join(sorted(needed))}; "
                  f"K172 value until a recording measures it (drop list of {BUILD})")
        before = older.get((str(monster), item, group))
        change = "new" if before is None else "same slot as 2026-12-04" if before == str(number) else f"moved from slot {before}"
        writer.writerow((monster, number, item, group, PLACEHOLDER, "placeholder", "", source, change))
    return out.getvalue()


def ready_monsters(folders: list[pathlib.Path]) -> set[int]:
    """The monsters whose npc_stat row lets them fight (`NpcStat::is_combat_ready`), over the migration folders."""
    stats = {}
    for folder in folders:
        stats.update(content_base.monster_stats(folder))
    return {npc for npc, row in stats.items()
            if all(column in row and row[column][0] not in (None, "NULL") for column in COMBAT)}


def build_world(snapshot: pathlib.Path, decided: str, ready: set[int]) -> World:
    world = World(Snapshot(snapshot), level_data.Levels([snapshot / "data/levels/level-actors.jsonl"]), ready,
                  decisions(decided), switched_on_zones(decided))
    read_sources(world, snapshot)
    close_sources(world, world.data.quests)
    gathered_anywhere(world, snapshot)
    return world


def summary(found: list[Verdict]) -> str:
    counts = collections.Counter(v.state for v in found)
    return f"{len(found)} quests: " + ", ".join(f"{counts[state]} {state}" for state in STATES)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--snapshot", type=pathlib.Path, default=None)
    parser.add_argument("--scripts", type=pathlib.Path, default=ROOT / f"scripts/lua/quests-{BUILD}")
    parser.add_argument("--decisions", type=pathlib.Path, default=ROOT / "tools/ro-import/src/quest_decisions.rs")
    parser.add_argument("--migrations", type=pathlib.Path, action="append",
                        help=f"a folder of content migrations; several allowed (default: {', '.join(map(str, MIGRATIONS))})")
    parser.add_argument("--csv", type=pathlib.Path, default=ROOT / "docs/phase-5/quest-coverage-17.csv")
    parser.add_argument("--items", type=pathlib.Path, default=ROOT / "docs/phase-5/quest-item-chances-17.csv")
    parser.add_argument("--decided", type=pathlib.Path, default=ROOT / "data/official-values/decided-chances.csv")
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 when a file would change")
    options = parser.parse_args()
    snapshot = options.snapshot or find_snapshot()
    if snapshot is None or not snapshot.is_dir():
        print(f"no snapshot of {BUILD}; name one with --snapshot", file=sys.stderr)
        return 2
    try:
        world = build_world(snapshot, options.decisions.read_text(encoding="utf-8"), ready_monsters(options.migrations or MIGRATIONS))
    except (OSError, ValueError, KeyError, content_base.InputError) as error:
        print(f"could not read: {error}", file=sys.stderr)
        return 2
    found = verdicts(world)
    text, problems = table(found, scripts_of(options.scripts))
    for problem in problems:
        print(problem)
    print(summary(found))
    for verdict in found:
        if verdict.state == "not possible":
            print(f"not possible: {verdict.quest.key}: {verdict.reason}")
    code = 1 if problems else 0
    with options.decided.open(encoding="utf-8") as file:
        decided = decided_rows(file)
    for path, wanted in ((options.csv, text), (options.items, item_rows(world, found, decided))):
        current = path.read_text(encoding="utf-8") if path.is_file() else None
        if current == wanted:
            continue
        if options.check:
            print(f"{path} is not current")
            code = 1
        else:
            path.write_text(wanted, encoding="utf-8", newline="\n")
            print(f"written: {path}")
    return code


def find_snapshot() -> pathlib.Path | None:
    """A worktree has no snapshot: it is looked for upwards, as `tools/capture-content/base.py` does."""
    for parent in [ROOT, *ROOT.parents]:
        folder = parent / "data/builds" / BUILD
        if (folder / quest_data.QUESTS).is_file():
            return folder
    return None


if __name__ == "__main__":
    sys.exit(main())

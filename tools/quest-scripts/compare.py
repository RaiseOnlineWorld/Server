#!/usr/bin/env python3
"""Compares the quests of two builds: one CSV row per quest and tables in plain words.

Usage: python tools/quest-scripts/compare.py --old DIR --snapshot DIR [--quests FILE] [--base DIR]
           --csv docs/phase-5/quests-17-diff.csv --page docs/phase-5/quests-17-diff.md

`--snapshot`, `--quests` and `--base` name the new build as in generate.py. In the page only the
text below the line MARK is written; what stands above it is written by a person.
`--levels` (files, several allowed) adds what the new levels hold for each quest: giver, targets,
spawn slots, quest area. `--older-levels` fills in the levels those files do not have.
Exit code 0 = written, 2 = could not run.
"""

from __future__ import annotations

import argparse
import collections
import csv
import pathlib
import sys

import generate
import levels
from quest_data import Quest, Snapshot, add_source_arguments, missing_source, plain

ROOT = pathlib.Path(__file__).resolve().parents[2]
MARK = "<!-- below this line: written by tools/quest-scripts/compare.py -->"
MAPS = {
    "death_valley": "Death Valley",
    "dorion": "Dorion",
    "wheel": "Quest wheel",
    "haddar": "Haddar",
    "hagard": "Hagard",
    "lunaskar": "Lunaskar",
    "castle_defence_war": "Narungard",
    "narun_tower": "Narun Tower",
    "protean": "Protean",
    "event": "Event",
}
BANDS = ((1, 24), (25, 39), (40, 49), (50, 59), (60, 69), (70, 75), (76, 86))
CLASS_COUNTS = (
    "NumberOfKills",
    "NumberOfKillsMageClassShield",
    "NumberOfKillsMageClassStaff",
    "NumberOfKillsRogueClassArcher",
    "NumberOfKillsRogueClassAssassin",
)
TEXTS = ("Name", "TextOffered", "TextObjectives", "TextDialog", "TextRemind", "TextCompleted")
# Property -> its word in the column "changed". A property without a word is named as it is.
WORDS = {
    "MinLevel": "level",
    "MaxLevel": "level",
    "exp": "experience",
    "ExpWithPremium": "experience",
    "Gold": "gold",
    "RP": "battle points",
    "Hour": "repeat time",
    "IsRepeatableQuest": "repeat time",
    "RewardsItemList": "reward",
    "AllItemGive": "reward",
    "QuestHash": "key",
    "LockQuest": "quest before",
    "RegionalLimit": "place",
    "NeedZones": "place",
    "OwnerNpcName": "giver",
    "OtherNpcName": "receiver",
    "OtherNpc": "receiver",
} | {name: "name" if name == "Name" else "text" for name in TEXTS}
COLUMNS = (
    "quest", "title", "map", "nation", "giver", "in build 2026-12-04", "status", "changed",
    "level old", "level new", "task old", "task new", "experience old", "experience new",
    "experience with premium old", "experience with premium new", "reward old", "reward new",
    "repeat old", "repeat new", "title old", *levels.COLUMNS, "notes",
)  # fmt: skip


def level(quest: Quest) -> str:
    low, high = quest.number("MinLevel"), quest.number("MaxLevel")
    return f"{low}-{high}" if high else f"{low}+"


def repeat(quest: Quest) -> str:
    if quest.number("Hour"):
        return f"after {quest.number('Hour')} h"
    return "at once" if quest.flag("IsRepeatableQuest") else "never"


def rewards(quest: Quest, data: Snapshot) -> str:
    """Every reward item with its number, so that no change can hide."""
    rows = [
        f"{generate.CLASSES.get(r['PlayerClassType'], r['PlayerClassType'])}: {r['Amount']}x "
        f"{data.items.get(r['ItemId'], 'name not read')} ({r['ItemId']})"
        for r in quest.rows("RewardsItemList")
    ]
    return ("choose one of " if len(rows) > 1 and not quest.flag("AllItemGive", True) else "") + "; ".join(rows)


def task_changes(old: Quest, new: Quest) -> set[str]:
    """What is different in the kill and bring tasks."""
    found: set[str] = set()
    for name in ("KillTasks", "BringTasks"):
        was, now = old.rows(name), new.rows(name)
        if was == now:
            continue
        target = "monster" if name == "KillTasks" else "item"
        ids = [f for row in was + now for f in row if f.endswith("CharacterToKillID") or f == "ItemToBringItemID"]
        ids = list(dict.fromkeys(ids))
        counts = CLASS_COUNTS if name == "KillTasks" else ("AmountToBring",)
        before = found.copy()
        if [[r[f] for f in ids] for r in was] != [[r[f] for f in ids] for r in now]:
            found.add(target)
        if [[r[f] for f in counts] for r in was] != [[r[f] for f in counts] for r in now]:
            found.add("count")
        if [r["SlotName"] for r in was] != [r["SlotName"] for r in now]:
            found.add("place")
        if found == before:
            found.add("task details")
    return found


def changes(old: Quest, new: Quest) -> list[str]:
    found: set[str] = set()
    for name in old.properties.keys() | new.properties.keys():
        was, now = old.properties.get(name), new.properties.get(name)
        if name in TEXTS:
            if plain(was) != plain(now):
                found.add(WORDS[name])
        elif name in ("KillTasks", "BringTasks"):
            found |= task_changes(old, new)
        elif was != now:
            found.add(WORDS.get(name, name))
    return sorted(found)


def notes(quest: Quest, old: Quest | None, new: Snapshot, users: dict[int, list[Quest]]) -> list[str]:
    parts = []
    unknown = {r["ItemId"] for r in quest.rows("RewardsItemList")} - new.items.keys()
    if unknown:
        parts.append(f"{len(unknown)} reward items not in the item table that was read")
    if old and old.number("QuestHash") != quest.number("QuestHash"):
        parts.append("new name, so a new key (QuestHash) for the progress of players")
    if old is None or old.number("QuestHash") != quest.number("QuestHash"):
        nation = quest.number("QuestNation")
        same = [q.key for q in users[quest.number("QuestHash")] if q.key != quest.key and q.number("QuestNation") in (0, nation)]
        if same:
            parts.append(f"shares name and key with {', '.join(same)}: finishing one marks both")
    return parts


def rows_of(
    old: Snapshot,
    new: Snapshot,
    places: levels.Levels | None = None,
    drops: dict[int, set[int]] | None = None,
) -> list[dict[str, str]]:
    users: dict[int, list[Quest]] = collections.defaultdict(list)
    for quest in new.quests.values():
        users[quest.number("QuestHash")].append(quest)
    rows = []
    for key in sorted(old.quests.keys() | new.quests.keys(), key=str.encode):
        was, now = old.quests.get(key), new.quests.get(key)
        quest = now or was
        changed = changes(was, now) if was and now else []
        status = "new" if was is None else "removed" if now is None else "changed" if changed else "unchanged"
        zone = generate.group_of(quest.folder)[0]
        row = {
            "quest": key,
            "title": quest.title,
            "map": MAPS.get(zone, zone),
            "nation": generate.NATIONS.get(quest.number("QuestNation"), "both"),
            "giver": generate.giver(quest, new if now else old),
            "in build 2026-12-04": was.state if was else "not there",
            "status": status,
            "changed": ", ".join(changed),
            "notes": "; ".join(notes(now, was, new, users)) if now else "",
        }
        if was and was.title != quest.title:
            row["title old"] = was.title
        for side, one, data in (("old", was, old), ("new", now, new)):
            if one is None:
                continue
            row[f"level {side}"] = level(one)
            row[f"task {side}"] = generate.asks(one, data)
            row[f"experience {side}"] = str(one.number("exp"))
            row[f"experience with premium {side}"] = str(one.number("ExpWithPremium"))
            row[f"reward {side}"] = rewards(one, data)
            row[f"repeat {side}"] = repeat(one)
        if now and places:
            row |= levels.row_of(now, new, places, drops or {})
        rows.append(row)
    return rows


def band(row: dict[str, str]) -> str:
    text = row.get("level new") or row["level old"]
    low = max(int(text.rstrip("+").split("-")[0]), 1)
    return next((f"{a}-{b}" for a, b in BANDS if a <= low <= b), "above 86")


def number(text: str) -> str:
    return f"{int(text):,}" if text and int(text) else "none"


def in_words(row: dict[str, str]) -> str:
    """The change of one quest for a player."""
    parts = []
    if "name" in row["changed"].split(", "):
        parts.append(f"was \"{row['title old']}\"")
    if row["level old"] != row["level new"]:
        parts.append(f"level {row['level old']} → {row['level new']}")
    if row["task old"] != row["task new"]:
        parts.append(f"{row['task old']} → {row['task new']}")
    if row["experience old"] != row["experience new"]:
        parts.append(f"experience {number(row['experience old'])} → {number(row['experience new'])}")
    if row["reward old"] != row["reward new"]:
        parts.append("other reward items" if row["reward old"] else "now with a reward item by class")
    if row["repeat old"] != row["repeat new"]:
        parts.append(f"again {row['repeat old']} → {row['repeat new']}")
    return "; ".join(parts) or "text only"


def table(head: tuple[str, ...], rows: list[tuple]) -> str:
    lines = [head, ("---",) * len(head), *rows]
    return "\n".join("| " + " | ".join(str(cell).replace("|", "/") for cell in line) + " |" for line in lines) + "\n"


def page_of(rows: list[dict[str, str]]) -> str:
    statuses = ("new", "changed", "removed", "unchanged")
    count = collections.Counter(row["status"] for row in rows)
    text = [f"\n**{len(rows)} quests: " + ", ".join(f"{count[s]} {s}" for s in statuses) + ".**\n"]

    text.append("### By map and level\n\nThe level is the lowest one the quest can be taken with.\n")
    order = [f"{a}-{b}" for a, b in BANDS]
    groups = collections.defaultdict(collections.Counter)
    for row in rows:
        groups[(row["map"], band(row))][row["status"]] += 1
    text.append(table(("Map", "Level", *statuses), [
        (place, levels, *(counts[s] or "" for s in statuses))
        for (place, levels), counts in sorted(groups.items(), key=lambda g: (g[0][0], order.index(g[0][1])))
    ]))  # fmt: skip

    text.append("### What changed\n\nA quest can stand in several rows.\n")
    kinds = collections.Counter(kind for row in rows if row["changed"] for kind in row["changed"].split(", "))
    text.append(table(("What", "Quests"), kinds.most_common()))

    for status, title in (("new", "New quests"), ("changed", "Changed quests")):
        text.append(f"### {title}\n")
        chosen = [row for row in rows if row["status"] == status]
        for place in sorted({row["map"] for row in chosen}):
            here = sorted((r for r in chosen if r["map"] == place), key=lambda r: (int(r["level new"].rstrip("+").split("-")[0]), r["quest"]))
            text.append(f"**{place}** ({len(here)})\n")
            if status == "new":
                text.append(table(("Level", "Quest", "From", "What to do", "Experience (with premium)", "Items"), [
                    (r["level new"], r["title"], r["giver"], r["task new"],
                     f"{number(r['experience new'])} ({number(r['experience with premium new'])})", items(r["reward new"]))
                    for r in here
                ]))  # fmt: skip
            else:
                text.append(table(("Level", "Quest", "Change", "Offered on 2026-12-04"), [
                    (r["level new"], r["title"], in_words(r), "yes" if r["in build 2026-12-04"] == "offered" else "no")
                    for r in here
                ]))  # fmt: skip
    return "\n".join(text)


def items(reward: str) -> str:
    """The rewards of all classes in one short cell: names without the class rows' repetition."""
    names = [part.split(": ", 1)[1].rsplit(" (", 1)[0] for part in reward.split("; ")] if reward else []
    if names and all(name.endswith("name not read") for name in names):
        return "by class, names not read"
    names = list(dict.fromkeys(names))
    return ", ".join(names) or "none"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--old", type=pathlib.Path, default=ROOT / "data/builds/2026-12-04")
    add_source_arguments(parser, ROOT)
    parser.add_argument("--levels", type=pathlib.Path, nargs="*", default=[])
    parser.add_argument("--older-levels", type=pathlib.Path)
    parser.add_argument("--csv", type=pathlib.Path, required=True)
    parser.add_argument("--page", type=pathlib.Path, required=True)
    options = parser.parse_args()
    problem = missing_source(options)
    if problem is None and not options.old.is_dir():
        problem = f"no snapshot at {options.old}; name one with --old"
    head = options.page.read_text(encoding="utf-8").partition(MARK) if options.page.is_file() else ("", "", "")
    if problem is None and not head[1]:
        problem = f"{options.page} is missing or has no line {MARK}"
    if problem:
        print(problem, file=sys.stderr)
        return 2
    places = levels.Levels(options.levels, options.older_levels) if options.levels else None
    drops = levels.droppers(options.old) if places else None
    rows = rows_of(Snapshot(options.old), Snapshot(options.snapshot, options.quests, options.base), places, drops)
    with options.csv.open("w", encoding="utf-8", newline="") as file:
        writer = csv.DictWriter(file, COLUMNS, restval="", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    options.page.write_text(f"{head[0]}{MARK}\n{page_of(rows)}", encoding="utf-8", newline="\n")
    print(dict(collections.Counter(row["status"] for row in rows)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

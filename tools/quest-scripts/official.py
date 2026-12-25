#!/usr/bin/env python3
"""Checks an export of the quests against what the official server did (official.json).

Usage: python tools/quest-scripts/official.py [--snapshot DIR] [--quests FILE] [--base DIR]

Per recorded quest: the key exists, kill targets and counts, items to bring, experience with a
premium, gold, the reward items of the recorded class in their order, and that the character's
levels of the recording can take it. Exit code 0 = all equal, 1 = differences, 2 = could not run.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

from quest_data import QUESTS, Quest, add_source_arguments, missing_source, quest_properties

ROOT = pathlib.Path(__file__).resolve().parents[2]
RECORDED = pathlib.Path(__file__).resolve().parent / "official.json"


def differences(seen: dict, quest: Quest, player_class: int, levels: list[int]) -> list[str]:
    pairs = {
        "kill": (
            seen.get("kill", []),
            [[task["CharacterToKillID"], task["NumberOfKills"]] for task in quest.rows("KillTasks")],
        ),
        "bring": (seen.get("bring", []), [task["AmountToBring"] for task in quest.rows("BringTasks")]),
        "experience with premium": (seen["experience_with_premium"], quest.number("ExpWithPremium")),
        "gold": (seen["gold"], quest.number("Gold")),
        "items": (
            seen["items"],
            [[r["ItemId"], r["Amount"]] for r in quest.rows("RewardsItemList") if r["PlayerClassType"] in (0, player_class)],
        ),
    }
    found = [f"{name}: official {was}, export {now}" for name, (was, now) in pairs.items() if was != now]
    low, high = quest.number("MinLevel"), quest.number("MaxLevel") or levels[1]
    if low > levels[1] or high < levels[0]:
        found.append(f"level: official within {levels}, export {low} to {high}")
    return found


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_source_arguments(parser, ROOT)
    parser.add_argument("--recorded", type=pathlib.Path, default=RECORDED)
    options = parser.parse_args()
    if problem := missing_source(options):
        print(problem, file=sys.stderr)
        return 2
    recorded = json.loads(options.recorded.read_text(encoding="utf-8"))
    if not recorded["quests"]:
        print("nothing to check: no recorded quest", file=sys.stderr)
        return 2
    quests = quest_properties(options.quests or options.snapshot / QUESTS)
    wrong = 0
    for seen in recorded["quests"]:
        key = seen["quest"]
        if key in quests:
            found = differences(seen, Quest(key, quests[key]), recorded["class"], recorded["level"])
        else:
            found = ["not in the export"]
        wrong += bool(found)
        print(f"{'DIFFERENT' if found else 'equal':9} {key}" + "".join(f"\n    {line}" for line in found))
    print(f"{len(recorded['quests']) - wrong} of {len(recorded['quests'])} recorded quests are equal")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())

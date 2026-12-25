#!/usr/bin/env python3
"""Checks the quest scripts against a build snapshot. Changes nothing.

Usage: python tools/quest-scripts/check.py [--snapshot DIR] [--quests FILE] [--base DIR] [--scripts DIR]

Checks:
  1. every quest of the snapshot is registered exactly once, and no other key is registered;
  2. every quest key a script names (`quest_state`, `needs.quests`) exists;
  3. every item id in a script (any number from 1,000,000 on) exists;
  4. every `ctx:` function and every hook is one of docs/tools/script-functions.md;
  5. brackets and texts are closed (the full syntax check is the host's compiler).
Exit code 0 = clean, 1 = problems, 2 = could not run.
"""

from __future__ import annotations

import argparse
import collections
import pathlib
import re
import sys

import luau
from quest_data import Snapshot, add_source_arguments, missing_source

ROOT = pathlib.Path(__file__).resolve().parents[2]
FIRST_ITEM_ID = 1_000_000
# `ro-script` makes this page from its one table of functions (API version 2), so nothing is listed twice.
FUNCTIONS = ROOT / "docs/tools/script-functions.md"
FUNCTION_ROW = re.compile(r"^\| `ctx:(\w+)\([^`]*\)` \|[^|]*\| ([^|]+) \|", re.MULTILINE)


class Api:
    """The `ctx` functions and the fields of `quest.define` that exist."""

    def __init__(self, page: pathlib.Path):
        rows = FUNCTION_ROW.findall(page.read_text(encoding="utf-8")) if page.is_file() else []
        self.functions = {name for name, _ in rows}
        hooks = {hook.strip() for _, names in rows for hook in names.split(",")} - {"all"}
        self.fields = hooks | {"needs"}


def definition_fields(found: list[luau.Token], start: int):
    """The field names of the table given to `quest.define`, first level only."""
    depth = 0
    for i in range(start, len(found)):
        text = found[i].text if found[i].kind == "mark" else ""
        if text in luau.OPEN:
            depth += 1
        elif text in luau.OPEN.values():
            depth -= 1
            if depth == 0:
                return
        elif depth == 2 and found[i].kind == "name" and found[i + 1].text == "=":
            if found[i - 1].text in ("{", ",", ";"):
                yield found[i]


def named_quests(found: list[luau.Token]):
    """Texts given to `ctx:quest_state(...)` or listed in `quests = { ... }`."""
    for i, token in enumerate(found[:-2]):
        if token.text == "quest_state" and found[i + 1].text == "(" and found[i + 2].kind == "string":
            yield found[i + 2]
        if token.text == "quests" and found[i + 1].text == "=" and found[i + 2].text == "{":
            for entry in found[i + 3 :]:
                if entry.text == "}":
                    break
                if entry.kind == "string":
                    yield entry


def check_file(text: str, data: Snapshot, api: Api) -> tuple[list[luau.Registration], list[str], int]:
    found = luau.tokens(text)
    entries = luau.registrations(found)
    problems, ids = [], 0
    for i, token in enumerate(found):
        if token.kind == "number" and token.text.replace("_", "").isdigit():
            number = int(token.text.replace("_", ""))
            if number >= FIRST_ITEM_ID:
                ids += 1
                if number not in data.items:
                    problems.append(f"line {token.line}: item {number} does not exist")
        if token.text == "ctx" and i + 2 < len(found) and found[i + 1].text in (":", "."):
            if found[i + 1].text == "." or found[i + 2].text not in api.functions:
                problems.append(f"line {token.line}: ctx{found[i + 1].text}{found[i + 2].text} does not exist")
        if token.text == "quest" and i + 2 < len(found) and found[i + 2].text == "define":
            for name in definition_fields(found, i + 3):
                if name.text not in api.fields:
                    problems.append(f"line {name.line}: quest.define knows no field {name.text}")
    for token in named_quests(found):
        ids += 1
        if token.value() not in data.quests:
            problems.append(f"line {token.line}: quest {token.value()} does not exist")
    return entries, problems, ids


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    add_source_arguments(parser, ROOT)
    parser.add_argument("--scripts", type=pathlib.Path, default=ROOT / "scripts/lua/quests")
    options = parser.parse_args()
    if problem := missing_source(options):
        print(problem, file=sys.stderr)
        return 2
    api = Api(FUNCTIONS)
    if not api.functions:
        print(f"no function found in {FUNCTIONS}", file=sys.stderr)
        return 2
    data = Snapshot(options.snapshot, options.quests, options.base)
    files = sorted(options.scripts.rglob("*.luau"))
    if not files or not data.quests or not data.items:
        print("nothing to check: no script, no quest or no item was found", file=sys.stderr)
        return 2

    problems: list[str] = []
    places: dict[str, list[str]] = collections.defaultdict(list)
    kinds: collections.Counter = collections.Counter()
    by_zone: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    ids = 0
    for path in files:
        name = path.relative_to(options.scripts).as_posix()
        try:
            entries, found, count = check_file(path.read_text(encoding="utf-8"), data, api)
        except luau.ScriptProblem as problem:
            problems.append(f"{name}: {problem}")
            continue
        ids += count
        problems += [f"{name}: {problem}" for problem in found]
        for entry in entries:
            places[entry.key].append(f"{name}:{entry.line}")
            kinds[entry.kind] += 1
            by_zone[name.split("/")[0]][entry.kind] += 1
    for key in data.quests.keys() - places.keys():
        problems.append(f"quest {key} is registered nowhere")
    for key, found in sorted(places.items()):
        if key not in data.quests:
            problems.append(f"unknown quest {key} in {', '.join(found)}")
        if len(found) > 1:
            problems.append(f"quest {key} is registered {len(found)} times: {', '.join(found)}")

    print(f"{len(files)} files, {len(data.quests)} quests in the snapshot, {len(places)} keys registered")
    print(f"plain {kinds['simple']}, detailed {kinds['define']}, item ids and quest keys checked {ids}")
    for zone, count in sorted(by_zone.items()):
        print(f"  {zone:20} plain {count['simple']:4}  detailed {count['define']:3}")
    for problem in sorted(problems):
        print(f"PROBLEM: {problem}")
    print("clean" if not problems else f"{len(problems)} problems")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())

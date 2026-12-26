"""Our own numbers for the comparison: drop slots, groups, exp, money, items, premiums.

    python drop_content.py            exports them once from the content database (read-only)

The database address comes from RO_DB_URL (environment or the repository's .env); it is handed to psql
through its environment and never printed. The export lies in out/content (git-ignored), and every
other script reads only that: a run of drop_stats.py needs no database.
"""

import csv
import json
import os
import subprocess
import sys
from collections import defaultdict
from pathlib import Path
from urllib.parse import unquote, urlsplit

HERE = Path(__file__).resolve().parent
FOLDER = HERE / "out" / "content"
PSQL = "C:/Program Files/PostgreSQL/19/bin/psql.exe"
GOLD = 900000000
NAMES = "data/builds/2026-12-04/data/database/monster-info.jsonl"
QUERIES = {
    "monsters": "select npc_id, name, level, experience, money, maximum_gold_drop_level,"
                " maximum_experience_drop_level from content.npc_stat order by 1",
    "slots": "select drop_table_id, slot_number, item_id, drop_group_id, drop_rate from content.monster_drop_slot"
             " order by 1, 2",
    "groups": "select drop_group_id, member_number, item_id, amount, weight from content.monster_drop_group_item"
              " where is_active order by 1, 2",
    "items": "select item_id, name, kind, class, extension_number, countable, item_class, buy_price"
             " from content.item order by 1",
    "premium": "select premium_type, noah_percent, drop_percent from content.premium_type order by 1",
    "premium_exp": "select premium_type, minimum_level, maximum_level, percent from content.premium_exp order by 1, 2",
}


def database_url():
    if os.environ.get("RO_DB_URL"):
        return os.environ["RO_DB_URL"]
    for folder in HERE.parents:
        path = folder / ".env"
        if path.is_file():
            for line in path.read_text(encoding="utf8").splitlines():
                if line.startswith("RO_DB_URL="):
                    return line.split("=", 1)[1].strip().strip("\"'")
    raise SystemExit("RO_DB_URL is not set and no .env above the tool has it")


def monster_names():
    """The client's names (monster-info.jsonl of the build snapshot): the table's own are mostly empty."""
    for folder in HERE.parents:
        path = folder / NAMES
        if path.is_file():
            with open(path, encoding="utf8") as f:
                return [(r["id"], r["name"]) for r in map(json.loads, f) if r["name"]]
    raise SystemExit("no build snapshot above the tool has %s" % NAMES)


def export():
    url = urlsplit(database_url())
    env = dict(os.environ, PGPASSWORD=unquote(url.password or ""), PGCLIENTENCODING="UTF8",
               PGOPTIONS="-c default_transaction_read_only=on")
    FOLDER.mkdir(parents=True, exist_ok=True)
    for name, query in QUERIES.items():
        run = subprocess.run(
            [os.environ.get("PSQL", PSQL), "-X", "-w", "-h", url.hostname, "-p", str(url.port or 5432), "-U",
             unquote(url.username or ""), "-d", url.path[1:], "--csv", "-c", query],
            env=env, capture_output=True)
        if run.returncode:
            raise SystemExit("psql could not read %s (exit %d)" % (name, run.returncode))
        (FOLDER / (name + ".csv")).write_bytes(run.stdout.replace(b"\r\n", b"\n"))
        print("%s: %d rows" % (name, run.stdout.count(b"\n") - 1))
    names = monster_names()
    with open(FOLDER / "names.csv", "w", encoding="utf8", newline="") as f:
        csv.writer(f, lineterminator="\n").writerows([("npc_id", "name"), *names])
    print("names: %d rows" % len(names))


def number(text):
    if text == "":
        return None
    value = float(text)
    return int(value) if value == int(value) else value


class Content:
    """The exported tables by key."""

    def __init__(self, folder=FOLDER):
        def rows(name):
            path = Path(folder) / (name + ".csv")
            if not path.is_file():
                raise SystemExit("%s is missing: run `python drop_content.py` once" % path.name)
            with open(path, encoding="utf8", newline="") as f:
                for r in csv.DictReader(f):
                    yield {k: v if k == "name" else number(v) for k, v in r.items()}

        self.monsters = {r["npc_id"]: r for r in rows("monsters")}
        self.names = {r["npc_id"]: r["name"] for r in rows("names")}
        self.items = {r["item_id"]: r for r in rows("items")}
        self.premium = {r["premium_type"]: r for r in rows("premium")}
        self.premium_exp = list(rows("premium_exp"))
        self.groups = defaultdict(list)
        for r in rows("groups"):
            self.groups[r["drop_group_id"]].append(r)
        self.slots = defaultdict(list)
        for r in rows("slots"):
            self.slots[r["drop_table_id"]].append(r)

    def item_name(self, item):
        row = self.items.get(item)
        return row["name"] if row else "item %d (not in our content)" % item

    def monster_name(self, monster):
        return self.names.get(monster) or "monster %s" % monster

    def members(self, slot):
        """The items a slot can give, with the item's part of the slot's chance."""
        if slot["item_id"] is not None:
            return {slot["item_id"]: 1.0}
        out = defaultdict(float)
        for m in self.groups.get(slot["drop_group_id"], []):
            out[m["item_id"]] += (m["weight"] or 0) / 10000
        return dict(out)

    def chances(self, monster):
        """item -> our chance per kill without premium (independent slots, one group member each)."""
        out = {}
        for slot in self.slots.get(monster, []):
            for item, part in self.members(slot).items():
                chance = (slot["drop_rate"] or 0) / 10000 * part
                out[item] = 1 - (1 - out.get(item, 0.0)) * (1 - chance)
        return out

    def exp_percent(self, premium, level):
        if level is None:
            return None
        return next((r["percent"] for r in self.premium_exp if r["premium_type"] == premium
                     and r["minimum_level"] <= level <= r["maximum_level"]), 0)


if __name__ == "__main__":
    sys.exit(export())

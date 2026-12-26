"""Our own monster rows, items, skills and spawn places, for the comparison.

    python content.py      exports them once from the content database (read-only) to out/content

The address comes from RO_DB_URL (environment or the repository's .env); it goes to psql through the
environment and is never printed. monster_stats.py reads only the export.
"""

import csv
import json
import os
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit

HERE = Path(__file__).resolve().parent
FOLDER = HERE / "out" / "content"
CLIENT = "data/builds/2026-12-04/data/database/monster-info.jsonl"  # not in a worktree: looked for upwards
PSQL = "C:/Program Files/PostgreSQL/19/bin/psql.exe"
QUERIES = {
    "monsters": "select npc_id, name, level, maximum_health, maximum_mana, damage, defense, hit_rate, evade_rate,"
                " fire_resistance, cold_resistance, lightning_resistance, poison_resistance, attack_delay,"
                " experience, maximum_experience_drop_level, family_type, npc_rank from content.npc_stat order by 1",
    "weapons": "select item_id, name, kind, damage, delay, fire_damage, ice_damage, lightning_damage, poison_damage"
               " from content.item where damage > 0 order by 1",
    "strikes": "select magic_id, attack_type, hit_rate, hit, additional_damage from content.magic_type_1 order by 1",
    "arrows": "select magic_id, hit_type, hit_rate, required_arrow_count, additional_damage_against_kurians"
              " from content.magic_type_2 order by 1",
    "buffs": "select magic_id, buff_type, attack, defense, defense_percent from content.magic_type_4 order by 1",
    "status": "select npc_id || '|' || column_name as value, value_status from content.npc_stat_value_status order by 1",
    "spawns": "select p.level_path || '|' || e.npc_id as place, p.level_path, e.npc_id, sum(e.count) as bodies,"
              " min(e.respawn_time_seconds) as respawn, max(e.maximum_respawn_time_seconds) as respawn_most,"
              " bool_or(p.is_final_boss) as boss, bool_or(p.is_enabled) as enabled, min(p.spawner_class) as spawner"
              " from content.spawn_point p join content.spawn_point_entry e using (level_path, slot_object_name)"
              " group by 1, 2, 3 order by 1",
    "maps": "select level_path, zone_id, map_name from content.zone_map order by 1",
    "templates": "select npc_id, name from content.npc_template order by 1",
    "classes": "select class, hit_rate, evasion_rate from content.class_coefficient order by 1",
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


def ask(query):
    url = urlsplit(database_url())
    env = dict(os.environ, PGPASSWORD=unquote(url.password or ""), PGCLIENTENCODING="UTF8",
               PGOPTIONS="-c default_transaction_read_only=on")
    run = subprocess.run(
        [os.environ.get("PSQL", PSQL), "-X", "-w", "-h", url.hostname, "-p", str(url.port or 5432), "-U",
         unquote(url.username or ""), "-d", url.path[1:], "--csv", "-c", query], env=env, capture_output=True)
    if run.returncode:
        raise SystemExit("psql failed (exit %d)" % run.returncode)
    return run.stdout.replace(b"\r\n", b"\n")


def export():
    FOLDER.mkdir(parents=True, exist_ok=True)
    for name, query in QUERIES.items():
        data = ask(query)
        (FOLDER / (name + ".csv")).write_bytes(data)
        print("%s: %d rows" % (name, data.count(b"\n") - 1))


def client():
    """What the client's own monster table says: {id: name, body scale, speeds, distances}."""
    out = {}
    path = next((d / CLIENT for d in HERE.parents if (d / CLIENT).is_file()), None)
    if path is None:
        raise SystemExit("%s is in no folder above the tool" % CLIENT)
    with open(path, encoding="utf8") as f:
        for line in f:
            r = json.loads(line)
            ai = r.get("aiSummary") or {}
            if not r.get("duplicateRow"):
                out[r["id"]] = {
                    "name": r["name"], "scale": round((r.get("scale3D") or {}).get("X", 1.0), 3),
                    "rank": r.get("npcRank"), "nation": r.get("nation"), "idle_speed": ai.get("idleSpeed"),
                    "chase_speed": ai.get("meleeSpeed"), "melee_distance": ai.get("attackMeleeDistance"),
                    "aggro_distance": ai.get("aggroDistance"), "leash_distance": ai.get("maxSlotDistance")}
    return out


def number(text):
    try:
        value = float(text)
    except ValueError:
        return text or None
    return int(value) if value == int(value) else value


def table(name, key):
    path = FOLDER / (name + ".csv")
    if not path.is_file():
        raise SystemExit("%s is missing: run `python content.py` once" % path.name)
    with open(path, encoding="utf8", newline="") as f:
        rows = [{k: v if k == "name" else number(v) for k, v in r.items()} for r in csv.DictReader(f)]
    return {r[key]: r for r in rows}


if __name__ == "__main__":
    sys.exit(export())

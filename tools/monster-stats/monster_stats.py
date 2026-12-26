"""Monsters' level, HP, attack and defence from the official recordings, beside our own values.

    python content.py                       once: exports our rows (read-only)
    python monster_stats.py [recording ...] every recording, or the named ones
        --next   reads one recording that is not in the cache and stops (exit 3: more are left)
        --fresh  reads anew

Writes the tracked data files of export.py (measured/) and, for reading, out/monsters.csv, maps.csv, sessions.csv and report.md. One recording
is read at a time, in a process of its own at low priority; what was read is cached by content. The
parts of a recording that was stopped and started again are read as one: the nonce of a zone link
stands only where the link was opened. Copies of the same traffic are left out.
"""

import argparse
import collections
import concurrent.futures
import csv
import hashlib
import json
import shutil
import statistics
import sys
import tempfile
import time
from pathlib import Path

import content
import export
import fights
import formulas

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "drop-tables"))

import recordings  # noqa: E402
from masking import Hidden  # noqa: E402

HERE = Path(__file__).resolve().parent
OUT = HERE / "out"
FEW = 5
MORE_LEFT = 3
FIELD = ("BP_SpawnerSlot_C", "bossSpawner_C")  # the spawners of ordinary maps


def names_of_one():
    """{masked name: id} of the monsters whose name no other row of the client's table has."""
    by = collections.defaultdict(list)
    for i, r in content.client().items():
        by[r["name"]].append(i)
    return {Hidden(n): ids[0] for n, ids in by.items() if n and len(ids) == 1}


def quiet_read(paths, copy, cache):
    """One recording (all its parts) into its cache entry."""
    recordings.quiet()
    import recording

    with tempfile.TemporaryDirectory() as folder:
        parts = [Path(shutil.copy(p, Path(folder) / p.name)) if copy else p for p in paths]
        result = recording.read_file(parts, names_of_one())
    result["peak_mb"] = recordings.peak_mb()
    part = Path(str(cache) + ".part")
    part.write_text(json.dumps(result), encoding="utf8")
    part.replace(cache)


def load(series, fresh=False, only_next=False):
    """[(file name, sessions)]; reads what the cache does not have. A recording that still grows comes last."""
    folder, out = OUT / "cache", []
    folder.mkdir(parents=True, exist_ok=True)
    code = hashlib.sha256((HERE / "recording.py").read_bytes()).hexdigest()[:8] + recordings.reader_version()[:8]
    seen, read = set(), 0
    for parts in sorted(series, key=lambda parts: growing(parts[-1])):
        if any("-MERGED" in p.name for p in parts):  # a joined copy of files that are here too
            continue
        stamp = hashlib.sha256("".join(map(recordings.content_hash, parts)).encode()).hexdigest()[:32]
        if stamp in seen:
            continue
        seen.add(stamp)
        cache = folder / ("%s-%s.json" % (stamp, code))
        if fresh or not cache.is_file():
            if only_next and read:
                raise SystemExit(MORE_LEFT)
            with concurrent.futures.ProcessPoolExecutor(max_workers=1) as pool:
                pool.submit(quiet_read, parts, growing(parts[-1]), cache).result()
            read += 1
            print("read %s" % parts[0].name, file=sys.stderr)
        out.append((parts[0].name, json.loads(cache.read_text(encoding="utf8"))["sessions"]))
    return out


def growing(path):
    return time.time() - path.stat().st_mtime < recordings.STILL_WRITTEN


def once(files):
    """The sessions without those another file holds too (same zone and second): the longer one stays."""
    kept, dropped = {}, 0
    for name, sessions in files:
        for s in sessions:
            key = (s["zone"], s["start"])
            old = kept.get(key)
            dropped += old is not None
            if old is None or len(s["events"]) > len(old["events"]):
                kept[key] = {**s, "file": name}
    return sorted(kept.values(), key=lambda s: s["start"]), dropped


def levels(sessions):
    """{(monster, build): {"level", "hp", "mp", "seen", "maps"}} from the spawn entries."""
    out = {}
    for s in sessions:
        for monster, level, hp, mp, nation, box, bodies in s["entries"]:
            if monster is None:
                continue
            r = out.setdefault((monster, build_of(s)), {
                "level": set(), "hp": set(), "mp": set(), "nation": set(), "seen": 0, "maps": set(), "box": set(),
                "days": set()})
            for key, value in (("level", level), ("hp", hp), ("mp", mp), ("nation", nation), ("box", box)):
                if value is not None:
                    r[key].add(value)
            r["seen"] += bodies
            r["days"].add(s["start"][:10])
            r["maps"].add(s["map"] or str(s["zone"]))
    return out


def one(values):
    return "/".join(str(v) for v in sorted(values))


def scale_of(category, level):
    """The class passives of a player who is hit (formulas-skill-damage.md section 7.4, step 8c)."""
    if category in (6, 8, 10, 12) and level is not None:
        return 85 if level >= 70 else 90 if level >= 65 else 100
    return 100


def defence_of(f):
    """The fit over the element with the most hits."""
    by = collections.Counter()
    for key, n in f["dealt"].items():
        by[key[6]] += n
    if not by or fights.fixed_damage(f):
        return None
    element = by.most_common(1)[0][0]
    groups, weapons = {}, {}
    for name in ("dealt", "last"):
        for (kind, percent, flat, ac, attack, level, e, amount, damage), n in f[name].items():
            if e == element:
                weapons[level, amount] = (level, amount)
                part = groups.setdefault((kind, percent, attack, (level, amount), flat, ac), ({}, {}))[name == "last"]
                part[damage] = part.get(damage, 0) + n
    fit = formulas.solve_defence([(*k[:4], *g, *k[4:]) for k, g in groups.items()], weapons)
    return {**fit, "element": element, "n": by[element], "kinds": sorted({k[:3] for k in groups}),
            "weapons": sorted(weapons)}


def taken_groups(f):
    """[(own defence, {damage: n})] of the largest group of equal class passive, and that passive."""
    by = collections.defaultdict(lambda: collections.defaultdict(dict))
    for (defence, category, level, damage), n in f["taken"].items():
        part = by[scale_of(category, level)][defence]
        part[damage] = part.get(damage, 0) + n
    if not by:
        return None, 100
    scale = max(by, key=lambda s: sum(sum(h.values()) for h in by[s].values()))
    return sorted(by[scale].items()), scale


def count(groups):
    return sum(sum(h.values()) for _, h in groups)


def attack_of(f):
    groups, scale = taken_groups(f)
    if not groups:
        return None
    return {**formulas.solve_attack(groups, scale), "n": count(groups), "scale": scale,
            "defences": [ac for ac, _ in groups]}


def speeds(sessions):
    out = collections.defaultdict(collections.Counter)
    for s in sessions:
        for monster, row in s["speeds"].items():
            if monster != "None":
                for speed, n in row:
                    out[int(monster), build_of(s)][speed] += n
    return out


def typical(counter):
    """The speeds that hold at least 4 % of the steps, neighbours joined."""
    total, out = sum(counter.values()), []
    for speed, n in counter.most_common():
        if n >= max(3, 0.04 * total) and all(abs(speed - o) > 20 for o in out):
            out.append(speed)
    return sorted(out)


def write(name, rows):
    with open(OUT / name, "w", encoding="utf8", newline="") as f:
        if rows:
            w = csv.DictWriter(f, list(rows[0]))
            w.writeheader()
            w.writerows(rows)


def few(n):
    return "%d few" % n if 0 < n < FEW else str(n)


def span(fit, key):
    return "" if fit is None else "%d (%d to %d)" % (fit[key], fit["low"], fit["high"])


def coverage_rows(spawns, values, name, entries):
    """Every monster of a map's field slots and bosses, and every one seen, the least known first."""
    places = collections.defaultdict(lambda: {"maps": set(), "boss": False, "bodies": 0})
    for s in spawns.values():
        if s["spawner"] in FIELD:
            p = places[s["npc_id"]]
            p["maps"].add(s["level_path"].rsplit("/", 1)[-1])
            p["boss"] |= s["spawner"] == "bossSpawner_C"
            p["bodies"] = max(p["bodies"], s["bodies"])
    for m, _ in entries:
        places[m]
    by = collections.defaultdict(dict)
    for v in values:
        by[v["npc_id"]][v["column"]] = v
    out = [export.coverage_row(m, name.get(m, ""), p, by[m]) for m, p in places.items()]
    return sorted(out, key=lambda r: (r["sight_needed"] == "no", -r["more_hits_taken"] - r["more_hits_dealt"], r["npc_id"]))


def coverage(seen, ours, spawns, maps, name):
    """Per map its monsters, and whether an official spawn entry was seen (on any map)."""
    rows = []
    for s in spawns.values():
        npc, level_path = s["npc_id"], s["level_path"]
        rows.append({
            "map": level_path.rsplit("/", 1)[-1], "zone": maps.get(level_path, {}).get("zone_id", ""),
            "monster_id": npc, "monster": name.get(npc, ""),
            "bodies": s["bodies"], "spawner": s["spawner"], "boss": s["boss"],
            "official_seen": "yes" if npc in seen else "no", "our_row": "yes" if npc in ours else "no"})
    return sorted(rows, key=lambda r: (str(r["map"]), r["monster_id"]))


def monster_row(m, build, f, mine, status, entry, speed, client, at, ac):
    gaps, rises = sorted(f["gaps"]), [(g, most) for g, most in f["rises"] if most]
    element = ac["element"] if ac else ""
    return {
        "monster_id": m, "name": client.get("name", ""), "build": build, "level": one(entry.get("level", ())),
        "hp": one(entry.get("hp", ())),
        "attack": span(at, "attack"), "attack_n": at["n"] if at else 0,
        "attack_misfits": at["misfits"] if at else "", "great_share": at["great"] if at else "",
        "our_attack": mine.get("damage", ""), "attack_status": status.get("%d|damage" % m, ""),
        "defence": span(ac, "defence"), "defence_n": ac["n"] if ac else 0,
        "defence_misfits": ac["misfits"] if ac else "", "element_only": ac["element_only"] if ac else "",
        "our_defence": mine.get("defense", ""), "defence_status": status.get("%d|defense" % m, ""),
        "resistance": "%s %d to %d" % (element, ac["r_low"], ac["r_high"]) if element else "",
        "our_resistance": mine.get(element.replace("ice", "cold") + "_resistance", "") if element else "",
        "swings": f["swings"], "missed": f["missed"],
        "interval_low": gaps[len(gaps) // 10] if gaps else "",
        "interval_median": round(statistics.median(gaps), 2) if gaps else "", "interval_n": len(gaps), "attacked_unhurt": f["unhurt"], "attacked_hurt": f["hurt"],
        "our_interval": mine.get("attack_delay", ""),
        "reach_median": round(statistics.median(f["away"])) if f["away"] else "",
        "reach_nine_tenths": sorted(f["away"])[len(f["away"]) * 9 // 10] if f["away"] else "",
        "client_melee_distance": client.get("melee_distance"), "speeds": " ".join(map(str, typical(speed))),
        "client_speeds": "%s idle, %s chase" % (client.get("idle_speed"), client.get("chase_speed")),
        "client_scale": client.get("scale"), "client_aggro": client.get("aggro_distance"),
        "client_leash": client.get("leash_distance"), "client_rank": client.get("rank"),
        "regeneration": "%d of %d are 5 %%" % (sum(g == most * 5 // 100 for g, most in rises), len(rises)) if rises else "",
        "skill_hits": sum(f["skill_hits"].values()), "other_hits": sum(f["other_hits"].values()),
        "aside": "; ".join("%s: %d" % x for x in sorted(f["aside"].items()))}


def hp_at(sessions, began, actor, t):
    """The last HP of an actor before a moment of a session."""
    row = next(s for s in sessions if s.get("began") == began)["hp"].get(str(actor), [])
    known = [v for at, v, _ in row if at <= t + 0.001 and v is not None]
    return known[-1] if known else None


def seen_row(m, build, r, mine, status, client, speed, f):
    rises = [(g, most) for g, most in f["rises"] if most]
    fives = sum(g == most * 5 // 100 for g, most in rises)
    return {
        "monster_id": m, "name": client.get("name", ""), "level": one(r["level"]), "hp": one(r["hp"]), "mp": one(r["mp"]),
        "seen": r["seen"], "map": one(r["maps"]), "build": build or "", "capture_dates": " ".join(sorted(r["days"])),
        "nation": one(r["nation"]), "speeds": " ".join(map(str, typical(speed))),
        "client_speeds": "%s idle, %s chase" % (client.get("idle_speed"), client.get("chase_speed")),
        "client_scale": client.get("scale"), "regeneration_percent": 5 if rises and 2 * fives > len(rises) else "",
        "regeneration_seen": "%d of %d" % (fives, len(rises)) if rises else "",
        "regeneration_seconds": round(statistics.median(f["rise_gaps"]), 2) if f["rise_gaps"] else "",
        "our_level": mine.get("level", ""), "our_hp": mine.get("maximum_health", ""),
        "our_mp": mine.get("maximum_mana", ""), "our_status": status.get("%d|maximum_health" % m, "")}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("recordings", nargs="*", type=Path)
    p.add_argument("--fresh", action="store_true")
    p.add_argument("--next", action="store_true")
    p.add_argument("--measured", type=Path, help="folder for the data files instead of measured/")
    a = p.parse_args()
    if a.measured:
        export.FOLDER = a.measured
    recordings.quiet()
    files = load(recordings.joined(a.recordings) if a.recordings else recordings.recordings(), a.fresh, a.next)
    if a.next:
        return
    evaluate(files)


def build_of(s):
    """The client build of a session; without its UDP half the day decides."""
    return s["build"] or ("2026-12-17" if s["start"][:10] >= "2026-12-17" else "2026-12-04")


def gather(sessions):
    """The fights of all sessions: {(monster id, build): fights.new_facts()}. Builds are never mixed:
    patch 17.0.0 (build 2026-12-17) changed hit intervals, and HP and defence of some monsters."""
    tables = fights.Tables(content.table("weapons", "item_id"), content.table("strikes", "magic_id"),
                           content.table("arrows", "magic_id"), content.table("buffs", "magic_id"))
    by, buffs = collections.defaultdict(lambda: collections.defaultdict(fights.new_facts)), {}
    for s in sessions:
        fights.read_session(s, tables, by[build_of(s)], buffs)
    return {(m, build): f for build, facts in by.items() for m, f in facts.items()}


def evaluate(files):
    sessions, dropped = once(files)
    if not any(s["entries"] for s in sessions):
        raise SystemExit("no monster in any recording: %d files, %d official zone sessions" % (len(files), len(sessions)))
    ours, client = content.table("monsters", "npc_id"), content.client()
    status = {k: v["value_status"] for k, v in content.table("status", "value").items()}
    facts = gather(sessions)
    spawns = content.table("spawns", "place")
    known = {r["npc_id"] for r in spawns.values()}
    # without the TCP half nothing says that an actor is a monster: only what our spawn points name stays
    entries, speed = {k: r for k, r in levels(sessions).items() if r["level"] or k[0] in known}, speeds(sessions)
    facts = {k: f for k, f in facts.items() if k in entries}
    name = {i: r["name"] for i, r in client.items()}
    OUT.mkdir(exist_ok=True)
    rows, values, skills, seen, behaviour = [], [], [], [], []
    for m in sorted({m for m, _ in entries} | {m for m, _ in facts}):
        of, mine, fits = {}, ours.get(m, {}), {}
        for build in sorted({b for i, b in [*entries, *facts] if i == m}):
            r, f = entries.get((m, build), {}), facts.get((m, build)) or fights.new_facts()
            step = speed.get((m, build), collections.Counter())
            fits[build] = (attack_of(f), defence_of(f), f)
            rows.append(monster_row(m, build, f, mine, status, r, step, client.get(m, {}), *fits[build][:2]))
            if r:
                of[build] = r
                seen.append(seen_row(m, build, r, mine, status, client.get(m, {}), step, f))
                behaviour += export.behaviour_rows(m, f, r, step, client.get(m, {}), build)
                skills += export.skill_rows(m, f, lambda *a: hp_at(sessions, *a), r["days"], [build],
                                            max(r["hp"], default=0))
        values += export.value_rows(m, client.get(m, {}).get("name", ""), of, fits)
    export.write("monster-values.csv", values, export.VALUES)
    export.write("monster-behaviour.csv", behaviour, export.BEHAVIOUR)
    export.write("coverage.csv", coverage_rows(spawns, values, name, entries), export.COVERAGE)
    export.write("monster-skills.csv", skills, export.SKILLS)
    export.write("monsters-seen.csv", seen, export.SEEN)
    write("monsters.csv", rows)
    cover = coverage({m for m, _ in entries}, ours, spawns,
                     content.table("maps", "level_path"), name)
    write("maps.csv", cover)
    write("sessions.csv", [{"file": s["file"], "start": s["start"], "minutes": round(s["seconds"] / 60, 1),
                            "zone": s["zone"], "map": s["map"], "build": s["build"],
                            "monster_kinds": len({e[0] for e in s["entries"]}), "events": len(s["events"])}
                           for s in sessions])
    text = report(files, sessions, dropped, rows, cover)
    (OUT / "report.md").write_text(text, encoding="utf8")
    print(text)


def report(files, sessions, dropped, rows, cover):
    lines = ["# Monster values measured from the official recordings", "",
             "%d recordings, %d official zone sessions (%d more were the same session in another file)." % (
                 len(files), len(sessions), dropped), "",
             "| Id | Monster | Build | Level | HP | Attack | n | Our attack | Defence | n | Our defence | Resistance |",
             "|---|---|---|---|---|---|---|---|---|---|---|---|"]
    for r in rows:
        lines.append("| %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s | %s |" % (
            r["monster_id"], r["name"], r["build"], r["level"], r["hp"], r["attack"], few(r["attack_n"]), r["our_attack"],
            r["defence"], few(r["defence_n"]), r["our_defence"], r["resistance"]))
    lines += ["", "## Maps", "", "| Map | Zone | Kinds that spawn | Seen officially | Missing |", "|---|---|---|---|---|"]
    by = collections.defaultdict(list)
    for r in cover:
        by[r["map"], r["zone"]].append(r)
    for (level, zone), found in sorted(by.items(), key=str):
        missing = ["%s %s" % (r["monster_id"], r["monster"]) for r in found if r["official_seen"] == "no"]
        lines.append("| %s | %s | %d | %d | %s |" % (level, zone, len(found), len(found) - len(missing), ", ".join(missing)))
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    main()

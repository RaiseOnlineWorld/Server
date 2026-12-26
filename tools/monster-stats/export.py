"""The measured values as data files for the content migration (tracked, no private data).

measured/monster-values.csv   one row per monster and value; `column` is a column of content.npc_stat
measured/monster-skills.csv   one row per monster, skill and kind of call
measured/monster-behaviour.csv  speeds, regeneration, reach, who strikes first: values that are no column there
measured/coverage.csv         per monster what is measured, rough or missing, and how many hits would fill the gap
measured/monsters-seen.csv    one row per monster and build: level, HP, MP, bodies, maps, speeds, regeneration

Confidence
  good           read straight from a spawn entry; or a calculated value whose whole 95 % interval gives
                 hits within 2 points of the best value's at the defences (attacks) it was measured at,
                 from at least 5 hits, none of which the formula cannot give
  rough          calculated from at least 5 hits, but the interval is wider, or a hit does not fit
  only seen      fewer than 5 observations
  contradiction  a recording shows two values for one build
  outdated       exact or calculated, but patch 17.0.0 changed this value of this monster afterwards
"""

import collections
import csv
import statistics
from pathlib import Path

import fights
import formulas

FOLDER = Path(__file__).resolve().parent / "measured"
COLUMNS = {"level": "level", "hp": "maximum_health", "mp": "maximum_mana"}
RESISTANCE = {"fire": "fire_resistance", "ice": "cold_resistance", "lightning": "lightning_resistance",
              "poison": "poison_resistance"}
FEW, POINTS = 5, 2
PATCH = "2026-12-17"  # patch 17.0.0, docs/research/web/2026-12-17-patch-17.0.0.md
PATCHED = {"Mountain Harpie", "Cunning Harpie", "Crimson Harpie", "Black Mummy", "Lizardman", "Venom Golem",
           "Vampiric Bat", "Stinger"}


def write(name, rows, columns):
    FOLDER.mkdir(exist_ok=True)
    with open(FOLDER / name, "w", encoding="utf8", newline="") as f:
        w = csv.DictWriter(f, columns, lineterminator="\n")
        w.writeheader()
        w.writerows(rows)


def attack_error(fit, defences):
    """The largest difference in a hit that the interval of a monster's attack leaves."""
    return max(abs(formulas.hit_base(fit[end], ac) - formulas.hit_base(fit["attack"], ac)) * fit["scale"] / 100
               for end in ("low", "high") for ac in defences)


def defence_error(fit, groups):
    """The same for a monster's defence, over the kinds of own hits and attacks it was measured with."""
    share = {"plain": 0.85, "arrow": 0.6, "strike": 1.0}
    return max(abs(formulas.hit_base(attack, fit[end]) - formulas.hit_base(attack, fit["defence"]))
               * percent / 100 * share[kind] for end in ("low", "high") for kind, percent, attack in groups)


def grade(n, error, misfits):
    return "only seen" if n < FEW else "good" if error <= POINTS and not misfits else "rough"


def grade_interval(gaps):
    n = len(gaps)
    return "only seen" if n < FEW else "good" if gaps[n * 9 // 10] - gaps[n // 10] <= 0.3 else "rough"


def changed(monster, name):
    """Whether patch 17.0.0 (row 43) names the monster: HP and defence measured before it are out of date."""
    return monster // 1000 == 70 and name.replace("Harpy", "Harpie") in PATCHED


def value_rows(monster, name, entries, fits):
    """The rows of one monster, each from the newest build that has the value.

    entries: {build: levels() row}; fits: {build: (attack, defence, facts)}.
    """
    out = []

    def row(column, value, low, high, n, confidence, basis, build):
        old = build < PATCH
        if old and column in ("maximum_health", "defense") and changed(monster, name):
            confidence, basis = "outdated", basis + "; patch 17.0.0 changed this monster's HP and defence afterwards"
        elif old:
            basis += "; measured before patch 17.0.0"
        out.append({"npc_id": monster, "column": column, "value": value, "low": low, "high": high, "observations": n,
                    "confidence": confidence, "basis": basis,
                    "capture_dates": ";".join(sorted(entries[build]["days"])) if build in entries else "",
                    "builds": build})

    def newest(has):
        found = [b for b in fits if has(b)]
        return max(found) if found else None

    for key, column in COLUMNS.items():
        build = newest(lambda b, key=key: entries.get(b, {}).get(key))
        if build is None:
            continue
        r = entries[build]
        older = sorted({v for b in entries if b < build for v in entries[b][key]} - r[key])
        basis = "read from the server's spawn entry" + (
            "; build before showed %s" % "/".join(map(str, older)) if older else "")
        values = sorted(r[key])
        for v in values:
            row(column, v, values[0], values[-1], r["seen"], "good" if len(values) == 1 else "contradiction", basis, build)
    build = newest(lambda b: fits[b][0])
    if build:
        a = fits[build][0]
        row("damage", a["attack"], a["low"], a["high"], a["n"],
            grade(a["n"], attack_error(a, a["defences"]), a["misfits"]),
            "solved backwards from its hits on the recording character (attack x 200 / (defence + 240), 0.85 to 1.15,"
            " great success x 1.5); %d hits do not fit" % a["misfits"], build)
    build = newest(lambda b: fits[b][1])
    if build:
        d = fits[build][1]
        row("defense", d["defence"], d["low"], d["high"], d["n"], grade(d["n"], defence_error(d, d["kinds"]), d["misfits"]),
            "solved backwards from the character's hits on it with the client's damage formula; %d hits do not fit"
            % d["misfits"], build)
        if d["element"]:
            wide = max(abs(formulas.element(lv, amount, d["r_low"]) - formulas.element(lv, amount, d["r_high"]))
                       for lv, amount in d["weapons"])
            row(RESISTANCE[d["element"]], d["resistance"], d["r_low"], d["r_high"], d["n"], grade(d["n"], wide, d["misfits"]),
                "solved together with the defence from the weapon's elemental damage", build)
    build = newest(lambda b: fits[b][2]["gaps"])
    if build:
        gaps = sorted(fits[build][2]["gaps"])
        n, times = len(gaps), 1500 if build < PATCH else 1000
        row("attack_delay", *(round(v * times) for v in (statistics.fmean(gaps), gaps[n // 10], gaps[n * 9 // 10])), n,
            "rough" if build < PATCH and n >= FEW else grade_interval(gaps),
            "mean milliseconds between two swings of one fight; low and high are the 10 % and 90 % points; the official"
            " interval depends on the swing's animation" + (
                "; the measured time x 1.5, as the patch notes say" if build < PATCH else ""), build)
    return out


def skill_row(monster, skill, kind, call, trigger, casts, hp_at, most, days, builds, **more):
    """One skill of a monster. casts: [(session, time, actor, ...)]; a fight ends after 20 s without a cast."""
    gaps, percents, last, fights = [], [], {}, 0
    for session, t, actor in sorted((c[0], c[1], c[2]) for c in casts):
        if (session, actor) in last and t - last[session, actor] < 20:
            gaps.append(round(1000 * (t - last[session, actor])))
        else:
            fights += 1
        last[session, actor] = t
        hp = hp_at(session, actor, t)
        if hp and most:
            percents.append(round(100 * hp / most))
    return {"npc_id": monster, "skill_id": skill or "", "kind": kind, "call": call, "trigger": trigger,
            "hp_percent_low": min(percents) if percents else "", "hp_percent_high": max(percents) if percents else "",
            "timing_ms": round(statistics.median(gaps)) if gaps else "", "timing_low_ms": min(gaps) if gaps else "",
            "timing_high_ms": max(gaps) if gaps else "", "times_seen": len(casts), "per_fight": round(len(casts) / fights, 1),
            "capture_dates": ";".join(sorted(days)), "builds": ";".join(sorted(builds)), **more}


def skill_rows(monster, facts, hp_at, days, builds, most):
    """Casts (UDP calls) and the curses that take the place of a hit."""
    out, by = [], collections.defaultdict(list)
    for cast in facts["casts"]:
        by[cast[3], cast[4]].append(cast)
    for (call, skill), casts in sorted(by.items(), key=str):
        hurt = facts["first_damage"].get(skill, [])
        out.append(skill_row(
            monster, skill, "agree_mode", call, "below full HP, instead of a swing", casts, hp_at, most, days, builds,
            chance_percent="", first_damage="%d to %d" % (min(hurt), max(hurt)) if hurt else "", tick_damage="",
            confidence="good" if len(casts) >= FEW else "only seen",
            basis="the monster's UDP call names the skill; casts on every target in view" + (
                "; damage seen %d times" % len(hurt) if hurt else "") if skill else
            "the monster's UDP call of the animation before a throw; it names no skill"))
    swings, ticks = facts["swings"], facts["ticks"]
    curses = collections.defaultdict(list)
    for cast in facts["cursing"]:
        curses[cast[4]].append(cast)
    for skill, casts in sorted(curses.items()):
        n = len(casts)
        out.append(skill_row(
            monster, skill, "cast", "", "a swing brings the curse instead of its hit", casts, hp_at, most, days, builds,
            chance_percent=round(100 * n / swings, 1), first_damage=0,
            tick_damage="%d to %d" % (min(ticks), max(ticks)) if ticks else "",
            confidence="only seen" if n < FEW else "good" if swings >= 100 else "rough",
            basis="the curse record comes when the swing's hit would land, and no hit does; %d of %d swings" % (n, swings)))
    return out


def behaviour_rows(monster, facts, entry, speed, client, build):
    """Speeds, regeneration, reach and first blow of one monster in one build."""
    out = []

    def row(measure, value, low, high, n, confidence, basis):
        out.append({"npc_id": monster, "measure": measure, "value": value, "low": low, "high": high, "observations": n,
                    "confidence": confidence, "basis": basis, "capture_dates": ";".join(sorted(entry["days"])), "builds": build})

    for measure, key in (("idle_speed_cm_s", "idle_speed"), ("chase_speed_cm_s", "chase_speed")):
        table = client.get(key)
        steps = {v: n for v, n in speed.items() if table and abs(v - table) <= 10}
        n = sum(steps.values())
        if n:
            row(measure, round(table), min(steps), max(steps), n, "good" if n >= 20 else "rough" if n >= FEW else "only seen",
                "steps between two position records at the speed of the client's monster table")
    rises = [(g, most) for g, most in facts["rises"] if most]
    if rises:
        fives = sum(g == most * 5 // 100 for g, most in rises)
        row("regeneration_percent", 5, 5, 5, len(rises), "only seen" if len(rises) < FEW else "good" if fives >= 0.9 * len(rises)
            else "rough", "%d of %d rises of the HP are exactly 5 %% of the maximum" % (fives, len(rises)))
    gaps = sorted(facts["rise_gaps"])
    if gaps:
        row("regeneration_interval_ms", *(round(1000 * v) for v in (statistics.median(gaps), gaps[0], gaps[-1])), len(gaps),
            "good" if len(gaps) >= FEW else "only seen", "time between two rises of one monster's HP")
    away = sorted(facts["away"])
    if away:
        row("hit_distance_cm", round(statistics.median(away)), away[0], away[len(away) * 9 // 10], len(away),
            "rough" if len(away) >= FEW else "only seen",
            "distance of the character at the swing, from the last known positions; high is the 90 % point")
    fixed = fights.fixed_damage(facts)
    if fixed:
        n = sum(facts["dealt"].values())
        row("fixed_damage_per_hit", fixed, fixed, fixed, n, "good",
            "every hit of the character that did not kill does this damage, as the client's family types 197 to 202 do")
    n = facts["hurt"] + facts["unhurt"]
    if n:
        row("strikes_first_percent", round(100 * facts["unhurt"] / n), "", "", n, "good" if n >= 10 else
            "rough" if n >= FEW else "only seen", "monsters whose first swing near the character came before they lost HP")
    return out


WANTED_HITS = 10


def coverage_row(monster, name, places, values):
    """What is known of a monster for the current build and how many hits are still wanted."""
    def state(column):
        r = values.get(column)
        if r is None:
            return "missing", 0
        return r["confidence"] if r["builds"] >= PATCH or r["confidence"] == "outdated" else r["confidence"] + ", before patch", \
            r["observations"]

    seen, attack, defence = state("maximum_health"), state("damage"), state("defense")
    wanted = [0 if s[0] == "good" else WANTED_HITS if "patch" in s[0] or s[0] in ("missing", "outdated")
              else max(WANTED_HITS - s[1], FEW) for s in (attack, defence)]
    return {"npc_id": monster, "name": name, "maps": " ".join(sorted(places["maps"])), "boss": places["boss"],
            "bodies": places["bodies"], "level_hp_mp": seen[0], "attack": attack[0], "attack_hits": attack[1],
            "defence": defence[0], "defence_hits": defence[1], "swing_interval": state("attack_delay")[0],
            "sight_needed": "no" if seen[0] == "good" else "yes", "more_hits_taken": wanted[0], "more_hits_dealt": wanted[1]}


VALUES = ["npc_id", "column", "value", "low", "high", "observations", "confidence", "basis", "capture_dates", "builds"]
SKILLS = ["npc_id", "skill_id", "kind", "call", "trigger", "hp_percent_low", "hp_percent_high", "timing_ms", "timing_low_ms", "timing_high_ms", "times_seen",
          "per_fight", "chance_percent", "first_damage", "tick_damage", "confidence", "basis", "capture_dates", "builds"]
BEHAVIOUR = ["npc_id", "measure", *VALUES[2:]]
COVERAGE = ["npc_id", "name", "maps", "boss", "bodies", "level_hp_mp", "attack", "attack_hits", "defence", "defence_hits",
            "swing_interval", "sight_needed", "more_hits_taken", "more_hits_dealt"]
SEEN = ["monster_id", "name", "level", "hp", "mp", "seen", "map", "build", "capture_dates", "nation", "speeds",
        "client_speeds", "client_scale", "regeneration_percent", "regeneration_seen", "regeneration_seconds",
        "our_level", "our_hp", "our_mp", "our_status"]

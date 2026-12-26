"""Events of a session -> own hits, hits taken, misses, intervals, regeneration, per monster.

An own hit counts with the attack, level and weapon of its moment. A hit taken belongs to the
latest unused swing of a monster of that kind 0.2 to 1.3 s (at most 1.6 s) before it; a hit without one, or with a
monster's skill call in between, is kept apart, and so are the ticks of a curse (they do not wear the
armour). A curse comes INSTEAD of a hit, at the moment the swing's hit would land (46 of 46 on
2026-12-12): it takes its swing, which is then no miss. Nothing is guessed about a hit that fits nowhere:
it is counted in `aside` with its reason.
"""

import collections

LAG = (0.2, 1.3)  # s from a swing's record to its hit (measured: 0.3 to 0.7, one animation 0.9 to 1.1)
LATE = 1.6  # s, used only when no swing fits LAG: some animations land later (Gloomgong)
NEAR = 1000  # cm from the recording character: a first swing from here is taken as one at it
FIGHT = 5.0  # s, two swings of one monster closer than this belong to one fight
ATTACK_BUFF = 4  # BuffType: its hits count at the displayed attack (K268; K224 removed the difference of G-P3-111)
DEFENCE_BUFF = 2
PERCENT_DEFENCE_BUFF = 176  # `Undying`: the displayed defence rises, the hits taken do not show it
CURSED = 240.0  # s after a curse in which a loss without armour wear is one of its ticks (Curse I lasts 200 s)
ELEMENTS = ("fire", "ice", "lightning", "poison")


class Tables:
    """What is needed of our content: weapons and skill rows."""

    def __init__(self, weapons, strikes, arrows, buffs=None):
        self.weapons, self.strikes, self.arrows, self.buffs = weapons, strikes, arrows, buffs or {}

    def hit_kind(self, skill):
        """(formula kind, percent, flat part) of an own hit, or None when the formula does not know it. The flat
        part is the type-1 row's `AddDamage` against a monster (K224)."""
        if skill == 0:
            return "plain", 100, 0
        if skill in self.arrows:
            return "arrow", self.arrows[skill]["additional_damage_against_kurians"], 0
        if skill in self.strikes and self.strikes[skill]["attack_type"] != 2:
            row = self.strikes[skill]
            return "strike", row["hit"], int(row.get("additional_damage") or 0)
        return None

    def defence_left(self, skill):
        """The percent of the defence a defence-breaking buff leaves, or None for one that lowers it by an amount."""
        row = self.buffs.get(skill)
        if row is None or int(row["defense"] or 0):
            return None
        return int(row["defense_percent"])

    def element(self, items):
        """(element, amount) of the worn weapons, ("", 0) without; None when there is more than one."""
        found = [(e, self.weapons[i][e + "_damage"]) for i in items if i in self.weapons
                 for e in ELEMENTS if self.weapons[i][e + "_damage"]]
        return found[0] if len(found) == 1 else None if found else ("", 0)


FIXED = (1, 10, 20)  # the damage the family types 197 to 202 take (formulas-attack-defence.md section 2.2)


def fixed_damage(f):
    """The damage every own hit does whatever the attack, or None: such a monster has no defence to solve."""
    hits = collections.Counter()
    for key, n in f["dealt"].items():
        hits[key[-1]] += n
    return next(iter(hits)) if len(hits) == 1 and sum(hits.values()) >= 5 and next(iter(hits)) in FIXED else None


def new_facts():
    return {
        "dealt": collections.Counter(),  # (kind, percent, flat, defence %, attack, level, element, amount, damage) -> n
        "last": collections.Counter(),  # the same with the HP left at the killing hit
        "taken": collections.Counter(),  # (own defence, own class % 100, own level, damage) -> n
        "skill_hits": collections.Counter(), "other_hits": collections.Counter(),
        "ticks": collections.Counter(),
        "swings": 0, "missed": 0, "unhurt": 0, "hurt": 0, "gaps": [], "away": [], "rises": [], "rise_gaps": [],
        "casts": [], "curses": collections.Counter(), "cursing": [],
        "first_damage": collections.defaultdict(list), "aside": collections.Counter(), "arrows": 0}


def read_session(session, tables, facts, buffs=None):
    """Adds the session's fights to `facts`: monster id -> new_facts().

    `buffs`: {character key: {skill: end}} of the sessions before, the times since the epoch.
    """
    actors = {int(a): k for a, k in session["actors"].items() if k is not None}
    own = {"attack": None, "defence": None, "level": None, "items": [], "attack_bonus": 0, "defence_bonus": 0}
    category = (session["profile"] or {}).get("class", 0) % 100
    weak = {}
    began, who = session.get("began", 0), (category, (session["profile"] or {}).get("nation"))
    before = (buffs or {}).get(who, {})
    attack_buff = {k: until - began for k, until in before.items() if until > began and k != "cursed"}
    cursed, percent = before.get("cursed", 0) - began, -1
    swings, skills, used, died = collections.defaultdict(list), collections.defaultdict(list), set(), {}
    loss = None  # the last HP loss of the own character
    for n, e in enumerate(session["events"]):
        t, what = e["t"], e["what"]
        if what == "attributes":
            own.update({k: e[k] for k in own if k in e})
        elif what == "level":
            # without the UDP half no level-up is seen: the login's level would go stale
            own["level"] = e["level"] if session.get("build", "") is not None else None
        elif what == "weapon":
            own["items"] = e["items"]
        elif what == "buff":
            if e["actor"] is None and e["kind"] == ATTACK_BUFF:
                attack_buff[e["skill"]] = t + e["seconds"]
            elif e["actor"] is None and e["kind"] == PERCENT_DEFENCE_BUFF:
                percent = t + e["seconds"] + 1.5  # its end was seen up to 11.02 s after its start of 10 s
            elif e["actor"] is not None and e["kind"] == DEFENCE_BUFF:
                weak[e["actor"]] = (t + e["seconds"], tables.defence_left(e["skill"]))
        elif what == "buff_end":
            attack_buff.pop(e["skill"], None)
        elif what == "monster_skill" and e["actor"] in actors:
            skills[actors[e["actor"]]].append(t)
            facts[actors[e["actor"]]]["casts"].append((began, t, e["actor"], e["call"], e["skill"]))
        elif what == "arrow" and e["actor"] in actors:
            facts[actors[e["actor"]]]["arrows"] += 1
        elif what == "swing" and e["actor"] in actors:
            swings[actors[e["actor"]]].append((t, n, e["actor"], e["away"]))
        elif what == "dealt" and e["actor"] in actors:
            f = facts[actors[e["actor"]]]
            if e["hp"] == 0:
                died.setdefault(e["actor"], []).append(t)
            until, left = weak.get(e["actor"], (-1, None))
            why = dealt(f, e, own, tables, (left if until >= t else 100))
            if why:
                f["aside"][why] += 1
        if what == "taken":
            loss = e
        if what == "curse":
            cursed = t
            called = any(0 <= t - x[1] <= 2.5 for f in list(facts.values()) for x in f["casts"][-5:] if x[0] == began)
            found = None if called else oldest_swing(t, list(swings), swings, used)
            if found:
                used.add(found[1][1])
                facts[found[0]]["curses"][e["skill"]] += 1
                facts[found[0]]["cursing"].append((began, t, found[1][2], "", e["skill"]))
            elif called and loss and t - loss["t"] <= 0.1:
                for monster in loss["by"][:1]:
                    facts[monster]["first_damage"][e["skill"]].append(loss["damage"])
        elif what == "taken" and not e["worn"] and t - cursed <= CURSED:
            for monster in e["by"][:1]:
                facts[monster]["ticks"][e["damage"]] += 1
        elif what == "taken":
            taken(e, own, category, swings, skills, used, facts, percent >= t)
    for monster, found in swings.items():
        count_misses(facts[monster], found, used, died)
    first_blow(session, actors, swings, facts)
    health(session, actors, facts)
    if buffs is not None:
        buffs[who] = {"cursed": began + cursed} | {k: began + until for k, until in attack_buff.items()}


def dealt(f, e, own, tables, defence_left):
    """Files an own hit; the reason when it cannot be used.

    An attack buff needs nothing of its own: the hit counts at the displayed attack of its moment (K268).
    `defence_left`: the percent of the monster's defence a breaking buff leaves (100 without one), None for one
    that lowers it by an amount."""
    if e["skill"] is None:
        return "own hit without a strike record (pet, over time)"
    if own["attack"] is None or own["level"] is None:
        return "own attack or level not known yet"
    if defence_left is None:
        return "monster's defence lowered by an amount"
    kind, element = tables.hit_kind(e["skill"]), tables.element(own["items"])
    if kind is None or element is None:
        return "no formula for the skill" if kind is None else "two elements on the weapons"
    key = (kind[0], kind[1], kind[2], defence_left, own["attack"] * (100 + own["attack_bonus"]) // 100, own["level"],
           *element, e["damage"])
    f["last" if e["hp"] == 0 else "dealt"][key] += 1
    return None


def oldest_swing(t, monsters, swings, used, most=LAG[1]):
    """(monster, swing) of the oldest swing whose hit can land now, or None."""
    best = None
    for monster in monsters:
        for s in reversed(swings[monster]):
            if t - s[0] > most:
                break
            if s[1] not in used and t - s[0] >= LAG[0] and (best is None or s[0] < best[1][0]):
                best = (monster, s)
    return best if best or most == LATE else oldest_swing(t, monsters, swings, used, LATE)


def taken(e, own, category, swings, skills, used, facts, percent):
    """Finds the swing a hit belongs to and files the hit."""
    best = oldest_swing(e["t"], e["by"], swings, used)
    if best is None:
        for monster in e["by"][:1]:
            near = any(0 <= e["t"] - t <= 2.5 for t in skills[monster][-5:])
            facts[monster]["skill_hits" if near else "other_hits"][own["defence"], e["damage"]] += 1
        return
    monster, swing = best
    used.add(swing[1])
    f = facts[monster]
    if any(swing[0] < t <= e["t"] for t in skills[monster][-5:]):
        f["skill_hits"][own["defence"], e["damage"]] += 1
    elif own["defence"] is None or own["defence_bonus"]:
        f["aside"]["own defence not known"] += 1
    elif percent:
        f["aside"]["own percent defence buff active"] += 1
    else:
        f["taken"][own["defence"], category, own["level"], e["damage"]] += 1
        if swing[3] is not None:
            f["away"].append(swing[3])


def count_misses(f, swings, used, died):
    """A swing without a hit between two hits on the own character is a miss."""
    by_actor = collections.defaultdict(list)
    for s in swings:
        by_actor[s[2]].append(s)
    for actor, row in by_actor.items():
        for a, b in zip(row, row[1:]):
            if b[0] - a[0] <= FIGHT:
                f["gaps"].append(round(b[0] - a[0], 2))
        for i, s in enumerate(row):
            if s[1] in used:
                f["swings"] += 1
                continue
            before = next((x for x in reversed(row[:i]) if x[1] in used), None)
            after = next((x for x in row[i + 1 :] if x[1] in used), None)
            if before and after and after[0] - before[0] <= 3 * FIGHT and not any(
                    before[0] <= t <= after[0] for t in died.get(actor, [])):
                f["swings"] += 1
                f["missed"] += 1


def first_blow(session, actors, swings, facts):
    """How often a monster's first swing of a life came before it had lost any HP (it attacked first).

    Only swings near the recording character: far off, the HP of a monster is not always sent in time."""
    most = {e[0]: e[2] for e in session["entries"] if e[0] is not None}
    for actor, row in session["hp"].items():
        actor = int(actor)
        monster = actors.get(actor)
        if monster is None:
            continue
        mine = sorted((s[0], s[3]) for s in swings[monster] if s[2] == actor)
        lives, dead = [], True  # [start, time of the first loss]
        for t, value, opened in row:
            if value is None:  # bytes are missing: what comes next is not known to be unhurt
                lives.append([t, t])
                dead = False
            elif value == 0:
                dead = True
            elif dead or opened:
                lives.append([t, None if value == most.get(monster) else t])
                dead = False
            elif lives[-1][1] is None and value < most.get(monster, value):
                lives[-1][1] = t
        for i, (start, loss) in enumerate(lives):
            end = lives[i + 1][0] if i + 1 < len(lives) else float("inf")
            first, away = next((x for x in mine if start <= x[0] < end), (None, None))
            if first is not None and away is not None and away <= NEAR:  # else it fights somebody else
                facts[monster]["unhurt" if loss is None or first < loss - 0.5 else "hurt"] += 1


def health(session, actors, facts):
    """Regeneration: the rises of a living monster's HP, and the time between two of them."""
    most = {e[0]: e[2] for e in session["entries"] if e[0] is not None}
    for actor, row in session["hp"].items():
        monster = actors.get(int(actor))
        if monster is None:
            continue
        f, last, rose = facts[monster], None, None
        for t, value, opened in row:
            if opened or value is None or not last:
                rose = None
            elif value > last:
                if value != most.get(monster):  # a rise to the maximum may be cut
                    f["rises"].append([value - last, most.get(monster)])
                    if rose is not None and t - rose < 14:
                        f["rise_gaps"].append(round(t - rose, 2))
                    rose = t
                else:
                    rose = None
            last = value

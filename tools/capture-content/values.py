"""The rules: which measured value goes into the content. Pure: no files, no output.

A measured row is taken by its confidence: `official table` (the server's own list) and `good` as observed, `rough` as guessed with its interval,
everything else is only listed. A value whose premium state is not proven is refused (K238: all values are
values WITHOUT premium). A value with a source of its own is never replaced, a difference is listed.
"""

from base import InputError, is_item

RANK = {"official table": 4, "good": 3, "rough": 2, "only seen": 1}
STATUS = {"official table": "observed", "good": "observed", "rough": "guessed"}
SERVER_REPLY = "the server's own reply"  # how the tool marks a recorded table; every other one is published text
PLACEHOLDER = 5000  # K172
CHANCE_MAXIMUM = 10_000

INTEGERS = {
    "level": (1, 255), "maximum_health": (1, 2**31 - 1), "maximum_mana": (0, 2**31 - 1), "damage": (0, 2**31 - 1),
    "defense": (0, 2**31 - 1), "maximum_gold_drop_level": (0, 255), "hit_rate": (0, 2**31 - 1), "evade_rate": (0, 2**31 - 1),
    **{"%s_resistance" % kind: (-250, 10_000) for kind in (
        "fire", "cold", "lightning", "magic", "disease", "poison", "dagger", "sword", "axe", "mace", "spear", "bow",
        "jamadar", "mage_magic")},
}
LIMIT = "maximum_gold_drop_level"  # 0 = no limit
LEVEL_GAP = 30  # the server's rule for every monster: no gold further above it (loot/roll.rs, GOLD_LEVEL_GAP)
REALS = {"experience": (0, 2**31), "money": (0, 46_428), "attack_delay": (1, 60_000)}  # money x 70 % reaches the gold cap 32,500


def whole(text, what):
    try:
        number = float(text)
    except (TypeError, ValueError):
        raise InputError("%s: %r is not a number" % (what, text)) from None
    if number != int(number):
        raise InputError("%s: %r is not a whole number" % (what, text))
    return int(number)


def optional(text, what):
    return None if text in ("", None) else whole(text, what)


def checked(column, text, what):
    limits = INTEGERS.get(column) or REALS.get(column)
    if limits is None:
        raise InputError("%s: column %r is not one this generator writes" % (what, column))
    value = whole(text, what)
    if not limits[0] <= value <= limits[1]:
        raise InputError("%s: %s = %d is outside %d to %d" % (what, column, value, *limits))
    return value


def better(new, old):
    """Whether a new measurement replaces an older one: confidence, then the newer client build, then the sample.

    The same recordings read again always replace the older reading: the tool may have taken a value back."""
    if (new["capture_dates"], new["builds"]) == (old["capture_dates"], old["builds"]):
        return True

    def key(row):
        return RANK.get(row["confidence"], 0), max(row["builds"].split(";")), int(row["observations"] or 0)
    return key(new) >= key(old)


def merged(old, new):
    """{key: row}: every measurement kept so far, replaced where the new one is at least as good."""
    out = dict(old)
    for key, row in new.items():
        if key not in out or better(row, out[key]):
            out[key] = row
    return out


# --- drop chances -------------------------------------------------------------------------------------------

def slot_key(row, slots, what):
    """The slot a row names, checked against the client's display list."""
    key = whole(row["drop_table_id"], what), whole(row["slot_number"], what)
    target = optional(row.get("item_id"), what) or optional(row.get("drop_group_id"), what)
    if key[0] not in {table for table, _ in slots}:
        raise InputError("%s: monster %d has no drop table" % (what, key[0]))
    if slots.get(key) != target:
        raise InputError("%s: slot %d of monster %d gives %s, not %s" % (what, key[1], key[0], slots.get(key), target))
    return key


def chance_of(text, what):
    value = whole(text, what)
    if not 0 <= value <= CHANCE_MAXIMUM:
        raise InputError("%s: chance %d is outside 0 to %d" % (what, value, CHANCE_MAXIMUM))
    return value


def measured_chances(rows, slots, decided=()):
    """({slot: row}, [refused]) of proposed-chances.csv. A refused row of a `decided` slot needs no word."""
    out, refused = {}, []

    def refuse(key, text):
        if key not in decided:
            refused.append("monster %d slot %d: %s" % (*key, text))

    for number, row in enumerate(rows, 2):
        what = "proposed-chances.csv line %d" % number
        if not row["slot_number"]:
            item = whole(row["item_id"], what)
            refused.append("monster %s: item %d was found %s time(s) but no slot of ours gives it" % (
                row["npc_id"], item, row["times_dropped"]))
            continue
        key = slot_key(row, slots, what)
        if key in out:
            raise InputError("%s: slot %s of monster %s stands twice" % (what, key[1], key[0]))
        chance = None if row["chance_10000"] == "" else chance_of(row["chance_10000"], what)
        if chance is not None and not row["premium"].strip():
            refuse(key, "the premium of the recording is not known")
            continue
        if row["confidence"] == "official table" and row["bonus"] != SERVER_REPLY:
            refuse(key, "a published list is no recording, it belongs in decided-chances.csv")
            continue
        if row.get("warning"):
            refuse(key, "waits for a decision: %s" % row["warning"])
            continue
        if chance is not None and sum(table == key[0] and target == slots[key] for (table, _), target in slots.items()) > 1:
            refuse(key, "another of its slots gives the same, a find cannot be told apart")
            continue
        if row["confidence"] in STATUS and chance is None:
            raise InputError("%s: %s without a chance" % (what, row["confidence"]))
        dated(row, what)
        out[key] = {
            "chance": chance, "low": optional(row["low_10000"], what), "high": optional(row["high_10000"], what),
            "confidence": row["confidence"], "observations": optional(row["boxes_counted"], what),
            "times_dropped": optional(row["times_dropped"], what), "capture_dates": row["capture_dates"],
            "builds": row["builds"],
            "basis": "the server's own drop table" if row["confidence"] == "official table" else
            "looted boxes, %s; without premium (%s)" % ("one monster" if row["pooled"] == "no" else row["pooled"], row["premium"])}
    return out, refused


def dated(row, what):
    if not row["capture_dates"] or not row["builds"]:
        raise InputError("%s: a value without its capture date or client build" % what)


def last_day(row):
    """K239: a chance carries the day of its recording; of several, the last."""
    return max(row["capture_dates"].split(";"))


def final_chances(measured, decided, slots):
    """[row] of drop-chances.csv in slot order: what each slot with a finding or a decision gets.

    A decision with a source stands over a measurement, a measurement over a quest item's placeholder.
    A slot without a row here has the chance 0."""
    out = {}
    for key, m in measured.items():
        status = STATUS.get(m["confidence"], "listed")
        out[key] = {**m, "status": status, "chance": m["chance"] if status != "listed" else 0, "seen_chance": m["chance"],
                    "verified_on": last_day(m) if status != "listed" and m["chance"] else None}
    notes = []
    for key, d in decided.items():
        m = out.get(key)
        if d["status"] == "placeholder" and m and m["status"] != "listed":
            continue
        if m and m["status"] == "observed" and d["status"] != "placeholder" and not m["low"] <= d["chance"] <= m["high"]:
            notes.append("monster %d slot %d: %d by its source, but %d (%d to %d) measured; the source stays" % (
                *key, d["chance"], m["chance"], m["low"], m["high"]))
        out[key] = {**(m or dict.fromkeys(("low", "high", "confidence", "observations", "times_dropped", "capture_dates",
                                           "builds"))),
                    "chance": d["chance"], "status": d["status"], "basis": d["source"], "verified_on": d["recorded_on"] or None,
                    "seen_chance": m["chance"] if m else None}
    rows = []
    for key in sorted(out):
        target = slots[key]
        rows.append({"drop_table_id": key[0], "slot_number": key[1], "item_id": target if is_item(target) else None,
                     "drop_group_id": None if is_item(target) else target, **out[key]})
    return rows, notes


# --- monster values -----------------------------------------------------------------------------------------

def measured_values(rows, exp_gold, stats):
    """({(npc, column): row}, [refused]) of monster-values.csv and proposed-exp-gold.csv."""
    out, refused = {}, []

    def add(what, npc, column, row):
        if row["confidence"] == "contradiction":
            refused.append("monster %d %s: the recordings contradict each other (%s to %s)" % (npc, column, row["low"], row["high"]))
            return
        if (npc, column) in out:
            raise InputError("%s: monster %d %s stands twice" % (what, npc, column))
        dated(row, what)
        out[npc, column] = {**row, "value": checked(column, row["value"], what), "observations": whole(row["observations"], what)}

    for number, row in enumerate(rows, 2):
        what = "monster-values.csv line %d" % number
        fields = ("value", "low", "high", "observations", "confidence", "basis", "capture_dates", "builds")
        add(what, whole(row["npc_id"], what), row["column"], {k: row[k] for k in fields})
    for number, row in enumerate(exp_gold, 2):
        what, npc = "proposed-exp-gold.csv line %d" % number, whole(row["npc_id"], "proposed-exp-gold.csv line %d" % number)
        for column, part, count in (("experience", "experience", "experience_kills"), ("money", "gold", "gold_boxes")):
            if row[column] == "":
                continue
            if row[part + "_bonus"] != "proven":
                refused.append("monster %d %s: %s" % (npc, column, row[part + "_bonus"] or "the bonus of the recording is not known"))
                continue
            premium = "all bonuses taken off" if column == "experience" else "the gold premium of %s %% taken off" % row["gold_premium_percent"]
            add(what, npc, column, {
                "value": row[column], "low": row[column + "_low"], "high": row[column + "_high"], "observations": row[count],
                "confidence": row[part + "_confidence"], "basis": "solved from the %s, %s" % (
                    "experience per kill" if column == "experience" else "gold per box", premium),
                "capture_dates": row["capture_dates"], "builds": row["builds"]})
    known = {npc for npc, _ in out}
    return out, refused + ["monster %d: no npc_stat row of ours, its values wait for one" % npc for npc in sorted(known - set(stats))]


def level_of(npc, measured, stats):
    row = measured.get((npc, "level"))
    return row["value"] if row else stats.get(npc, {}).get("level", (0,))[0]


def refuted(ours, m, level):
    """Whether a level limit of ours lies outside the measured range; a range that holds it, or that the general
    rule explains, proves nothing against it."""
    low, high = whole(m["low"], LIMIT), optional(m["high"], LIMIT)
    if high is not None and high >= level + LEVEL_GAP:
        high = None
    if not ours:
        return high is not None
    return ours < low or high is not None and ours > high


DECIDED_STATUS = ("observed", "verified", "guessed")


def decided_values(rows, stats):
    """{(npc, column): row} of decided-values.csv: values with a source other than a measurement (K268).

    Each row names a monster we have a row of, a column this generator writes, a whole value in its range, a
    status and a source. A key stands once."""
    out = {}
    for number, row in enumerate(rows, 2):
        what = "decided-values.csv line %d" % number
        npc = whole(row["npc_id"], what)
        column = row["column_name"]
        if not row["source"] or row["status"] not in DECIDED_STATUS:
            raise InputError("%s: no source, or a status other than %s" % (what, ", ".join(DECIDED_STATUS)))
        if npc not in stats:
            raise InputError("%s: monster %d has no npc_stat row of ours" % (what, npc))
        if (npc, column) in out:
            raise InputError("%s: monster %d %s stands twice" % (what, npc, column))
        out[npc, column] = {"value": checked(column, row["value"], what), "status": row["status"], "source": row["source"]}
    return out


def apply_decided(rows, decided, stats):
    """`rows` of monster-values.csv with every decided value in front of a measurement, the outdated rule and the
    filling rule: its row says `decision` and carries its source."""
    out = {(r["npc_id"], r["column_name"]): r for r in rows}
    for (npc, column), d in decided.items():
        base, base_status = stats[npc].get(column, (None, "guessed"))
        out[npc, column] = {
            "npc_id": npc, "column_name": column, "value": d["value"], "status": d["status"], "low": None, "high": None,
            "confidence": "decision", "observations": 0, "capture_dates": "", "builds": "", "basis": d["source"],
            "hand_written_value": None if base is None else int(base), "hand_written_status": base_status}
    return [out[key] for key in sorted(out)]


def final_values(measured, stats, written=()):
    """[row] of monster-values.csv in key order; `status` says what became of each measurement.

    `written`: the values earlier migrations wrote. One a patch made outdated since stays, as a guess."""
    rows = []
    for (npc, column), m in sorted(measured.items()):
        base, base_status = stats.get(npc, {}).get(column, (None, "guessed" if npc in stats else "no row"))
        status = STATUS.get(m["confidence"], "listed")
        if m["confidence"] == "outdated" and (npc, column) in written:
            status = "guessed"
        if column == LIMIT and (npc, column) not in written and not refuted(base, m, level_of(npc, measured, stats)):
            status = "listed"
        if status != "listed":
            if npc not in stats:
                status = "no row"
            elif base_status != "guessed":
                status = "confirmed" if base == m["value"] else "conflict"
        rows.append({"npc_id": npc, "column_name": column, **m, "status": status,
                     "hand_written_value": None if base is None else int(base), "hand_written_status": base_status})
    # a resistance and the defence were solved together: one without the other fits no hit
    taken = {r["npc_id"] for r in rows if r["column_name"] == "defense" and r["status"] in ("observed", "guessed", "confirmed")}
    for row in rows:
        if row["column_name"].endswith("_resistance") and row["status"] in ("observed", "guessed") and row["npc_id"] not in taken:
            row["status"] = "listed"
    return rows

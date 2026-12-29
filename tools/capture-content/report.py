"""The header of the migration and the readable page of the last run. Pure text."""

from values import PLACEHOLDER


def days(changes):
    rows = [r for r, _ in changes["chances"] + changes["values"]]
    split = lambda name: sorted({d for r in rows for d in (r.get(name) or "").split(";") if d})  # noqa: E731
    return split("capture_dates"), split("builds")


def header(changes):
    dates, builds = days(changes)
    chances = changes["chances"]
    values = [c for c in changes["values"] if c[0]["confidence"] not in ("rule", "decision", "family", "calibrated")]
    decided = [c for c in changes["values"] if c[0]["confidence"] == "decision"]
    family = [c for c in changes["values"] if c[0]["confidence"] == "family"]
    calibrated = [c for c in changes["values"] if c[0]["confidence"] == "calibrated"]
    ruled = len(changes["values"]) - len(values) - len(decided) - len(family) - len(calibrated)
    measured = [r for r, _ in chances if r["status"] in ("observed", "guessed") and r.get("times_dropped")]
    out = ["Official values from recordings (K238), all WITHOUT premium.",
           "Recorded: %s; client build: %s." % (", ".join(dates) or "nothing new", ", ".join(builds) or "none"),
           "Drop chances: %d slot(s) named, %d of them measured (%s looted boxes of one slot)." % (
               len(chances), len(measured), spread([r["observations"] for r in measured])),
           "Monster values: %d of %d monster(s) (%s observations each)." % (
               len(values), len({r["npc_id"] for r, _ in values}), spread([int(r["observations"]) for r, _ in values]))]
    if decided:
        out.append("%d decided value(s) with their source (decided-values.csv, K268): %s." % (
            len(decided), "; ".join("%d %s %s (%s)" % (r["npc_id"], r["column_name"], r["value"], r["basis"]) for r, _ in decided)))
    if ruled:
        out.append("%d attack and defence value(s) of monsters nobody measured follow the rule of K244 (3), guessed." % ruled)
    if family:
        out.append("%d HP, attack and defence value(s) of %d monster(s) nobody measured follow the family estimates of K355 "
                   "(family-estimates.csv, tools/monster-family), guessed." % (len(family), len({r["npc_id"] for r, _ in family})))
    if calibrated:
        out.append("%d value(s) of %d monster(s) nobody measured follow the calibration of K400 (calibrated-values.csv, "
                   "tools/monster-calibration), guessed." % (len(calibrated), len({r["npc_id"] for r, _ in calibrated})))
    if changes["first"]:
        out.append("The first of its kind: every slot at the K172 placeholder that is not named here goes to 0.")
    out += ["A row counts only while it holds the value the repository wrote before; any other value is an operator's",
            "own, stays, and is named in a WARNING. Every new monster value carries its evidence in npc_stat_value_status."]
    return out


def spread(numbers):
    return "%d to %d" % (min(numbers), max(numbers)) if numbers else "no"


def table(head, rows):
    return ["| %s |" % " | ".join(head), "|%s" % ("---|" * len(head)),
            *("| %s |" % " | ".join("" if c is None else str(c).replace("|", "/") for c in row) for row in rows), ""]


def percent(chance):
    return None if chance is None else "%g %%" % (chance / 100)


def gives(row):
    return "item %s" % row["item_id"] if row["item_id"] else "group %s" % row["drop_group_id"]


def page(changes, name):
    slots, rows = changes["slots"], changes["chance_rows"]
    dropping = [r for r in rows if r["chance"]]
    kept = [r for r in rows if r["status"] == "placeholder"]
    out = ["# Official values: the last run", "",
           "Written by `tools/capture-content/generate.py`; never edited by hand. Migration: %s." % ("`%s`" % name if name else "none"), "",
           "## Drop chances", ""]
    before = "%d (all at the K172 placeholder)" % len(slots) if changes["first"] else "see the page of the run before"
    out += table(("Slots", "Count"), [
        ("before this run", before), ("now 0", len(slots) - len(dropping)), ("now with a chance", len(dropping)),
        ("of these: a source of their own or measured", len(dropping) - len(kept)),
        ("of these: quest items that keep the placeholder", len(kept)),
        ("monsters that still drop an item", "%d of %d" % (len({r["drop_table_id"] for r in dropping}), len({t for t, _ in slots})))])
    out += ["### Changed in this run" + (" (without the slots that only went to 0)" if changes["first"] else ""), ""]
    out += table(("Monster", "Slot", "Gives", "Before", "After", "Verified on", "Status", "Interval", "Found", "Boxes", "Basis"), [
        (r["drop_table_id"], r["slot_number"], gives(r), percent(old), percent(r["chance"]), r["verified_on"], r["status"],
         "" if r.get("low") is None else "%s to %s" % (percent(r["low"]), percent(r["high"])), r.get("times_dropped"),
         r.get("observations"), r["basis"]) for r, old in changes["chances"] if r["status"] != "placeholder" and (r["chance"] or not changes["first"])])
    listed = [r for r in rows if r["status"] == "listed" and r["seen_chance"]]
    out += ["### Seen, but too rarely for a chance", ""]
    out += table(("Monster", "Slot", "Gives", "Seen as", "Boxes"), [
        (r["drop_table_id"], r["slot_number"], gives(r), percent(r["seen_chance"]), r["observations"]) for r in listed])
    out += ["### Quest items at the placeholder of %s" % percent(PLACEHOLDER), ""]
    out += table(("Monster", "Slot", "Gives", "Why"), [(r["drop_table_id"], r["slot_number"], gives(r), r["basis"]) for r in kept])
    out += ["## Monster values", "", "### Changed in this run", ""]
    out += table(("Monster", "Value", "Before", "After", "Status", "Interval", "Observations"), [
        (r["npc_id"], r["column_name"], old, r["value"], r["status"], "" if str(r["low"]) == str(r["high"]) else "%s to %s" % (r["low"], r["high"]),
         r["observations"]) for r, old in changes["values"] if r["confidence"] not in ("rule", "family", "calibrated")])
    ruled = {}
    for r, old in changes["values"]:
        if r["confidence"] == "rule":
            ruled.setdefault(r["npc_id"], {})[r["column_name"]] = (old, r["value"], r["basis"].rsplit(" ", 1)[1])
    out += ["### Never measured: attack and defence by the rule of K244 (3)", ""]
    out += table(("Monster", "Level", "Attack before", "Attack after", "Defence before", "Defence after"), [
        (npc, next(iter(c.values()))[2], *c.get("damage", ("", ""))[:2], *c.get("defense", ("", ""))[:2]) for npc, c in sorted(ruled.items())])
    out += ["### Never measured: HP, attack and defence by the family estimates of K355", ""]
    out += table(("Monster", "Value", "Before", "After", "Basis"), [
        (r["npc_id"], r["column_name"], old, r["value"], r["basis"]) for r, old in changes["values"] if r["confidence"] == "family"])
    out += ["### Never measured: values by the calibration of K400", ""]
    out += table(("Monster", "Value", "Before", "After", "Basis"), [
        (r["npc_id"], r["column_name"], old, r["value"], r["basis"]) for r, old in changes["values"] if r["confidence"] == "calibrated"])
    out += ["### Seen too rarely: the rule stands, but this is what was seen", ""]
    out += table(("Monster", "Value", "By the rule", "Seen", "Interval", "Observations", "The rule"), [
        (r["npc_id"], r["column_name"], r["value"], r["seen"]["value"], "%s to %s" % (r["seen"]["low"], r["seen"]["high"]), r["seen"]["observations"],
         "fits" if int(r["seen"]["low"]) <= r["value"] <= int(r["seen"]["high"]) else "disagrees") for r in changes["value_rows"] if r.get("seen")])
    for status, title in (("conflict", "Differs from a value with a source: not changed"), ("no row", "No row of ours yet"),
                          ("listed", "Too few observations, or outdated by a patch: only listed")):
        found = [r for r in changes["value_rows"] if r["status"] == status]
        out += ["### %s" % title, ""]
        out += table(("Monster", "Value", "Measured", "Interval", "Ours", "Observations"), [
            (r["npc_id"], r["column_name"], r["value"], "%s to %s" % (r["low"], r["high"]), r["hand_written_value"], r["observations"])
            for r in found])
    out += ["## Refused and open", ""] + ["- %s" % line for line in changes["notes"] + changes["refused"]] + [""]
    return "\n".join(out).rstrip("\n") + "\n"

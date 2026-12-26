"""Writes the results of drop_stats.py: report.md and CSV files (English), index.html (Turkish)."""

import collections
import csv
import html
import json
import re
import statistics

import drop_gate
import drop_rates as dr
import drop_values

DROP_INFO_BUILD = "2026-12-04"  # the only recording with a reply is of this build (phase3-anvil, 2026-12-12)
CSV_FILES = ("sessions", "monsters", "items", "slots", "segments", "world", "gates", "behind_gate", "proposed-chances", "proposed-exp-gold", "seen-too-few",
             "other-yields", "proposed-level-limits")


def pct(x, digits=1):
    return "" if x is None else "%.*f" % (digits, 100 * x)


def spread(values):
    if not values:
        return ""
    return "%.1f / %.1f / %.1f" % (min(values), statistics.median(values), max(values))


def amounts(counter):
    return ", ".join("%sx%d" % (a, n) if a != "?" else "unknown x%d" % n
                     for a, n in sorted(counter.items(), key=lambda x: str(x[0])))


def build_tables(files, sessions, content):
    counted = [s for s in sessions if s["counted"]]
    found, behind, findings, gates = dr.groups(counted, content)
    levels = drop_gate.official_levels(counted)
    groups = sorted(found.values(), key=lambda g: (-g.kills(), g.monster, str(g.premium)))
    name, item = content.monster_name, content.item_name
    monsters, items, segments = [], [], []
    for g in groups:
        m = dr.monster_row(g, content)
        monsters.append({
            "monster_id": g.monster, "monster": name(g.monster), "monster_level_official": levels.get(g.monster),
            "monster_level_ours": content.monsters.get(g.monster, {}).get("level"),
            "build": g.build, "premium_type": g.premium, "character_levels": " ".join(map(str, m["levels"])),
            "kills": m["kills"], "looted": m["looted"], "opened_by_hand": m["full"],
            "gold_min": m["gold_low"], "gold_mean": m["gold_mean"] and round(m["gold_mean"], 1),
            "gold_max": m["gold_high"], "gold_n": len(m["gold"]),
            "gold_ours_min": m["gold_ours"] and m["gold_ours"][0], "gold_ours_max": m["gold_ours"] and m["gold_ours"][1],
            "gold_verdict": "" if not m["gold"] or not m["gold_ours"] else
            "inside" if m["gold_ours"][0] <= m["gold_low"] and m["gold_high"] <= m["gold_ours"][1] else "outside",
            "exp_per_kill": "; ".join("level %s: %d (%d kills%s)" % (
                e["level"], e["exp"], e["kills"], ", %d shared" % e["shared"] if e["shared"] else "") for e in m["exp"]),
            "exp_ours": "; ".join("level %s: %s" % (e["level"], e["ours"]) for e in m["exp"]),
            "items_per_box": "; ".join("%d items: %d boxes" % x for x in m["items_per_box"].items()),
            "slot_holes": m["slot_holes"]})
        for r in dr.item_rows(g, content):
            items.append({
                "monster_id": g.monster, "monster": name(g.monster), "build": g.build, "premium_type": g.premium,
                "item_id": r["item"], "item": item(r["item"]), "boxes_with": r["boxes_with"],
                "boxes_seeable": r["boxes_seeable"], "rate_pct": pct(r["rate"], 2), "low_pct": pct(r["low"], 2),
                "high_pct": pct(r["high"], 2), "full_view_with": r["full_with"], "full_view_boxes": r["full_boxes"],
                "amounts": amounts(r["amounts"]), "derived_no_premium_pct": pct(r["derived_rate"], 2),
                "ours_pct": pct(r["ours"], 2), "ours_with_premium_pct": pct(r["ours_with_premium"], 2),
                "verdict": r["verdict"], "more_boxes_needed": r["more_boxes"], "against_filter": r["against_filter"]})
        for key in sorted({(b["session"], b["level"]) for b in g.boxes}, key=str):
            part = [b for b in g.looted() if (b["session"], b["level"]) == key]
            gold = [b["gold"] for b in part if b["gold"] and b["gold_paid"]]
            exp = {b["exp"] for b in g.boxes if (b["session"], b["level"]) == key and b["exp"] is not None}
            segments.append({
                "monster_id": g.monster, "monster": name(g.monster), "session": key[0], "character_level": key[1],
                "premium_type": g.premium, "looted": len(part), "exp": " ".join(map(str, sorted(exp))),
                "gold_mean": round(statistics.fmean(gold), 1) if gold else None,
                "boxes_with_items": sum(bool(b["items"]) for b in part), "items": sum(len(b["items"]) for b in part)})
    model = dr.slot_model(groups, content)
    slots = [{"monster_id": r["monster"], "monster": name(r["monster"]), "build": r["build"], "premium_type": r["premium"],
              "slot": r["slot"], "gives": "group %d" % r["names"] if r["is_group"] else item(r["names"]),
              "boxes_with": r["k"], "looted": r["n"], "rate_pct": pct(r["k"] / r["n"] if r["n"] else None, 2),
              "low_pct": pct(r["low"], 2), "high_pct": pct(r["high"], 2)} for r in model["rows"]]
    world = []
    for m, r in sorted(dr.world_rows(counted).items(), key=lambda x: -x[1]["deaths"]):
        world.append({"monster_id": m, "monster": name(m) if m is not None else "unknown", "deaths_seen": r["deaths"],
                      "own_boxes": r["boxes_own"], "other_players_boxes": r["boxes_other"],
                      "body_s_min_median_max": spread(r["body"]), "respawns": len(r["respawn"]),
                      "respawn_s_min_median_max": spread(r["respawn"]),
                      "untouched_box_s_min_median_max": spread(r["life_untouched"])})
    tables = [t for s in sessions if not s.get("duplicate") for t in (
        {**x, "date": s["start"][:10], "build": s["build"] if s["counted"] else DROP_INFO_BUILD} for x in s.get("official_tables", []))]
    unique = {json.dumps(t, sort_keys=True): t for t in tables}
    lines = []
    for f in files:
        if "same_as" in f:
            lines.append({"file": f["name"], "number": "", "start": "", "status": "not counted",
                          "why": "the same bytes as %s" % f["same_as"]})
        for note in f.get("notes", []):
            lines.append({"file": f["name"], "number": "", "start": "", "status": "not counted", "why": note})
    for s in sessions:
        own = [b for b in s.get("boxes", []) if b["own"]]
        first = s.get("level")
        top = max([l for _, l in s.get("levels", [])] + [first or 0]) if s["counted"] else None
        lines.append({
            "file": s["file"], "number": s["number"], "start": s.get("start", ""), "status": "counted" if s["counted"] else
            "own server" if s["server"] == "own" else "duplicate" if s.get("duplicate") else "not counted",
            "why": s.get("why", ""), "build": s.get("build", ""), "map": s.get("map") or "", "zone": s.get("zone"),
            "minutes": round(s["duration"] / 60, 1) if s.get("duration") else "",
            "character_level": "" if not s["counted"] else "%s-%s" % (first, top) if top != first else first,
            "premium_type": s.get("premium"), "premium_from": s.get("premium_by", ""), "own_boxes": len(own),
            "looted": sum(b["view"] != "unknown" for b in own), "opened_by_hand": sum(b["view"] == "full" for b in own),
            "other_boxes": len(s.get("boxes", [])) - len(own), "by_hand": s.get("taken", {}).get("by hand", ""),
            "by_pet_or_auto_loot": s.get("taken", {}).get("by pet or auto-loot", ""),
            "pet_in_view": s.get("pet_in_view", ""),
            "pickups_without_box": s.get("pickups_without_box", ""),
            "received_not_from_boxes": s.get("items_not_from_boxes", ""),
            "auto_loot_filter": json.dumps(s["filters"][-1][1]) if s.get("filters") else ""})
    lines.sort(key=lambda r: (r["file"], str(r["number"])))
    return {"sessions": lines, "monsters": monsters, "items": items, "slots": slots, "segments": segments,
            "world": world, "model": model, "official": list(unique.values()),
            "check": dr.official_check(unique.values(), groups, content),
            "jumps": [(s["id"], j) for s in counted for j in dr.exp_jumps(s)],
            "exp_other": collections.Counter(kind for s in counted for _, _, _, kind in s["exp_without_box"]),
            "loose": [(s["id"], i) for s in counted for i in s["items_without_box"]],
            "exp_rule": dr.official_exp(counted, content),
            "proposed-chances": drop_values.chance_rows(groups, content, [*unique.values(), *drop_values.published()]),
            "proposed-exp-gold": drop_values.exp_gold_rows(groups, counted, content),
            "proposed-level-limits": drop_gate.limit_rows(dr.own_kills(counted), levels, content),
            "seen-too-few": drop_values.few_rows(items), "other-yields": drop_values.other_rows(counted, content),
            "gates": drop_gate.pairs(dr.own_kills(counted), levels, content), "gate_of": gates,
            "behind_gate": [kill_row(b, levels, content) for b in behind],
            "findings": [kill_row(b, levels, content) for b in findings],
            "no_box": [(s["id"], round(t), content.monster_name(m), exp) for s in counted
                       for t, m, exp, kind in s["exp_without_box"] if kind == "kill without a box in view"]}


def kill_row(b, levels, content):
    level = levels.get(b["monster"], content.monsters.get(b["monster"], {}).get("level"))
    return {"session": b["session"], "session_start": b["start"], "second": b["t"], "monster_id": b["monster"],
            "monster": content.monster_name(b["monster"]), "monster_level": level,
            "monster_level_from": "traffic" if b["monster"] in levels else "our table", "character_level": b["level"],
            "difference": None if level is None or b["level"] is None else b["level"] - level, "view": b["view"],
            "vanished_at_once": drop_gate.vanished(b), "gold": b["gold"], "items": "; ".join(content.item_name(i) for i, _ in b["items"]), "exp": b["exp"]}


def write_csv(path, rows):
    fields = list(dict.fromkeys(k for r in rows for k in r))
    with open(path, "w", encoding="utf-8-sig", newline="") as f:
        w = csv.DictWriter(f, fields)
        w.writeheader()
        w.writerows(rows)


def table(head, rows):
    def cell(x):
        return "" if x is None else str(x).replace("|", "/")
    return "\n".join(["| " + " | ".join(head) + " |", "|" + "---|" * len(head)] +
                     ["| " + " | ".join(cell(x) for x in r) + " |" for r in rows])


def left_out(t):
    """What no rate contains, and why; first thing in the report."""
    behind = t["behind_gate"]
    looted = [b for b in behind if b["view"] != "unknown"]
    out = ["A kill without a box or gold says nothing about chances (user, 2026-12-22): a monster gives at least gold,"
           " until the character is too many levels above it.", "",
           "- %d of %d own boxes are behind the level gate: %d vanished within a second (empty, guessed), %d never looted,"
           " %d looted without gold (%d of these empty, %d with an item). They are in behind_gate.csv." % (
               len(behind), len(behind) + sum(m["kills"] for m in t["monsters"]), sum(b["vanished_at_once"] for b in behind),
               len(behind) - len(looted) - sum(b["vanished_at_once"] for b in behind), len(looted),
               sum(not b["items"] for b in looted), sum(bool(b["items"]) for b in looted)),
           "- %d kills gave exp but showed no own box: %s." % (len(t["no_box"]), "; ".join(
               "%s, second %d" % (m, at) for _, at, m, _ in t["no_box"]) or "none"),
           "- %d looted boxes without gold BEFORE any gate are kept and listed under \"Findings\"." % len(t["findings"])]
    return out


def gate_text(t, content):
    out = ["Difference = character level - monster level. Our rule: crates/ro-game/src/loot/roll.rs `gold_part`"
           " (no gold above `maximum_gold_drop_level`, nor above monster level + 30, `GOLD_LEVEL_GAP`);"
           " docs/phase-3/formulas-progression-loot.md section 5.3.", "",
           table(["Monster", "Official level", "Our level", "Last level with gold", "First level without", "How", "Our column"],
                 [["%d %s" % (m, content.monster_name(m)), next((r["monster_level_official"] for r in t["gates"]
                   if r["monster_id"] == m), None), content.monsters.get(m, {}).get("level"), g["last_gold"], g["first_none"],
                   g["how"], content.monsters.get(m, {}).get("maximum_gold_drop_level")]
                  for (m, _), g in sorted(t["gate_of"].items())]), "", "Per level pair:", "",
           table(["Monster", "Monster level", "Character", "Difference", "Kills", "With gold", "Without", "Vanished", "Never looted",
                  "With exp", "Official gives gold", "Ours", "+30 alone", "Same"],
                 [[r["monster"], r["monster_level_official"] or "%s (ours)" % r["monster_level_ours"], r["character_level"],
                   r["difference"], r["kills"], r["gold"], r["no_gold"], r["vanished_at_once"], r["never_looted"], r["exp"],
                   r["official_gives_gold"], r["ours_gives_gold"], r["gap_rule_alone"], r["same"]] for r in t["gates"]]),
           "", "### Findings: looted, no gold, though no gate explains it", ""]
    rows = [[b["monster"], b["monster_level"], b["character_level"], b["difference"], b["view"], b["items"]] for b in t["findings"]]
    return out + [table(["Monster", "Its level", "Character", "Difference", "View", "Items"], rows) if rows else "None."]


def exp_text(t, content):
    out = ["Guessed from the numbers, exact on every kill it lists: exp = trunc(base x band, half to even x (100 + premium"
           " + extra) %). Band by difference: below 8 the whole, 8 to 9 75 %, 10 to 19 50 %, from 20 on 25 %.", ""]
    for session, known, stretches, missed, n, _ in t["exp_rule"]:
        out += ["%s: %d whole kills, %d not explained%s. Extra bonus: %s." % (
            session, n, len(missed), "" if not missed else " (%s)" % "; ".join(
                "%s, difference %d, exp %d" % (content.monster_name(m), d, e) for _, m, d, _, e in missed),
            "; ".join("+%d %% from second %d" % (x, at) for at, x in stretches)), "",
            table(["Monster", "Official base exp", "Our exp"], [["%d %s" % (m, content.monster_name(m)),
                  " or ".join(map(str, sorted(b))), content.monsters.get(m, {}).get("experience")] for m, b in sorted(known.items())]), ""]
    return out


def markdown(t, content, precision):
    by_monster = collections.defaultdict(list)
    for r in t["items"]:
        by_monster[r["monster_id"], r["premium_type"], r["build"]].append(r)
    out = ["# Official drop statistics", "",
           "Measured from recordings of the official server. A rate is k of n looted boxes in which the item could have"
           " been seen, with the 95 % Wilson interval. Never-looted boxes are unknown, not empty. `derived` = computed"
           " back to no premium (each slot chance x (100 + premium) / 100). `guessed` marks what is not proven.",
           "\"Ours\" is our content table; its chances are placeholders of 50 %% per slot (K172). Verdict `too few` ="
           " our value lies in the interval, but the interval is wider than +/- %d %% of the rate." % (100 * precision),
           "", "## Left out of the rates", "", *left_out(t), "", "## Recordings", "",
           table(["File", "#", "Start", "Status", "Build", "Map", "Min", "Level", "Premium", "Own boxes", "Looted",
                  "By hand", "Others' boxes", "Why not"],
                 [[r["file"], r["number"], r["start"], r["status"], r.get("build"), r.get("map"), r.get("minutes"),
                   r.get("character_level"), r.get("premium_type"), r.get("own_boxes"), r.get("looted"),
                   r.get("opened_by_hand"), r.get("other_boxes"), r["why"]] for r in t["sessions"]
                  if r["status"] != "own server"])]
    own = collections.Counter((r["file"], r["why"]) for r in t["sessions"] if r["status"] == "own server")
    if own:
        out += ["", "Sessions with our own server, left out: " + "; ".join("%s: %d (%s)" % (f, n, w) for (f, w), n in own.items())]
    out += ["", "## Monsters", "",
            table(["Monster", "Premium", "Kills", "Looted", "By hand", "Gold min/mean/max", "Our gold",
                   "Exp per kill", "Our exp", "Items per box"],
                  [["%s %s" % (r["monster_id"], r["monster"]), r["premium_type"], r["kills"], r["looted"],
                    r["opened_by_hand"], "%s / %s / %s" % (r["gold_min"], r["gold_mean"], r["gold_max"]) if r["gold_n"] else "",
                    "%s to %s (%s)" % (r["gold_ours_min"], r["gold_ours_max"], r["gold_verdict"]) if r["gold_ours_min"] is not None else "",
                    r["exp_per_kill"], r["exp_ours"], r["items_per_box"]] for r in t["monsters"]]),
            "", "## Every item that dropped", ""]
    for r in t["monsters"]:
        rows = [i for i in by_monster[r["monster_id"], r["premium_type"], r["build"]] if i["boxes_with"]]
        out += ["### %s %s: %d kills, %d looted, premium type %s, build %s" % (
            r["monster_id"], r["monster"], r["kills"], r["looted"], r["premium_type"], r["build"]), "",
            table(["Item", "Boxes", "Rate %", "95 %", "Amounts", "Derived, no premium %", "Ours with premium %", "Verdict",
                   "More boxes needed"],
                  [["%d %s" % (i["item_id"], i["item"]), "%d of %d" % (i["boxes_with"], i["boxes_seeable"]), i["rate_pct"],
                    "%s to %s" % (i["low_pct"], i["high_pct"]), i["amounts"], i["derived_no_premium_pct"],
                    i["ours_with_premium_pct"], i["verdict"], i["more_boxes_needed"]] for i in rows])
            if rows else "No item seen.", ""]
    out += ["## Level gate", "", *gate_text(t, content), "", "## Exp rule", "", *exp_text(t, content), ""]
    missing = [i for i in t["items"] if i["verdict"] == "not in our table"]
    never = [i for i in t["items"] if not i["boxes_with"] and i["verdict"] == "outside"]
    out += ["## Dropped officially, missing in our table", "",
            table(["Monster", "Item", "Boxes"], [["%s %s" % (i["monster_id"], i["monster"]), "%d %s" % (
                i["item_id"], i["item"]), "%d of %d" % (i["boxes_with"], i["boxes_seeable"])] for i in missing]) if missing else "None.",
            "", "## In our table, never seen, and our chance is above the interval", "",
            table(["Monster", "Item", "Looted boxes", "Official at most %", "Ours with premium %"],
                  [["%s %s" % (i["monster_id"], i["monster"]), "%d %s" % (i["item_id"], i["item"]), i["boxes_seeable"],
                    i["high_pct"], i["ours_with_premium_pct"]] for i in never]) if never else "None.",
            "", "## Slots (our slot list, measured chances)", "",
            table(["Monster", "Premium", "Slot", "Gives", "Boxes", "Rate %", "95 %"],
                  [["%s %s" % (r["monster_id"], r["monster"]), r["premium_type"], r["slot"], r["gives"],
                    "%d of %d" % (r["boxes_with"], r["looted"]), r["rate_pct"], "%s to %s" % (r["low_pct"], r["high_pct"])]
                   for r in t["slots"]])]
    m = t["model"]
    out += ["", "Independent slots: %d pairs of slots fired in one box, %.1f expected if slots are independent (chance of so few"
            " or fewer: %.0f %%). Two items of one group in one box: %d times." % (
                m["pairs_observed"], m["pairs_expected"], 100 * m["pairs_probability"], len(m["group_doubles"])),
            "", "## Official drop table, one monster (a single GM reply, reference only)", ""]
    for o in t["official"]:
        out.append("%d %s: %s" % (o["monster"], content.monster_name(o["monster"]), ", ".join(
            "slot %d %s = %.2f %%" % (n + 1, content.item_name(i) if i > 1000000 else "group %d" % i, p / 100)
            for n, (i, p) in enumerate(zip(o["items"], o["rates"])) if i)))
    out += ["", table(["Slot gives", "Official %", "x premium %", "Measured on other monsters (guessed: same chance there)", "Inside"],
                      [[r["slot_names"], pct(r["official"], 2), pct(r["with_premium"], 2), "%d of %d = %s to %s %%, %d monsters" % (
                          r["k"], r["n"], pct(r["low"]), pct(r["high"]), r["monsters"]), r["inside"]] for r in t["check"]]),
            "", "## Changes of the exp per kill inside a session", "",
            table(["Session", "Second", "Monster", "From", "To", "Cause"],
                  [[i, round(j["t"]), content.monster_name(j["monster"]), j["from"], j["to"], j["why"]] for i, j in t["jumps"]]),
            "", "Item rates are pooled over character levels (segments.csv has them apart). Exp events that are no own box: %s." % (
                "; ".join("%s: %d" % x for x in t["exp_other"].items()) or "none"),
            "", "## All kills in view, everybody's (no content known from other players)", "",
            table(["Monster", "Deaths", "Own boxes", "Others' boxes", "Body gone s", "Respawns", "Respawn s", "Untouched box s"],
                  [["%s %s" % (r["monster_id"], r["monster"]), r["deaths_seen"], r["own_boxes"], r["other_players_boxes"],
                    r["body_s_min_median_max"], r["respawns"], r["respawn_s_min_median_max"],
                    r["untouched_box_s_min_median_max"]] for r in t["world"]]),
            "", "Times are min / median / max. Long respawns are under-counted: the monster must stay in view.", ""]
    if t["loose"]:
        out += ["Items whose box could not be told: " + "; ".join("%s x%s (%s)" % (
            content.item_name(i), n, s) for s, (i, n) in t["loose"]), ""]
    return "\n".join(out)


HTML_TABLES = (
    ("items", "Eşyalar", "Her canavardan düşen her eşya. Çubuk: gerçek oranın %95 olasılıkla içinde olduğu aralık;"
     " dikey çizgi: bizim oyundaki değer.",
     (("monster", "Canavar"), ("item", "Eşya"), ("boxes_with", "Kaç kutuda çıktı"), ("boxes_seeable", "Bakılan kutu"),
      ("rate_pct", "Oran %"), ("bar", "Aralık"), ("low_pct", "En az %"), ("high_pct", "En çok %"),
      ("derived_no_premium_pct", "Premiumsuz % (hesap)"), ("ours_with_premium_pct", "Bizde %"), ("verdict", "Sonuç"),
      ("amounts", "Adet"), ("more_boxes_needed", "Gereken ek kutu"), ("premium_type", "Premium"))),
    ("proposed-chances", "Önerilen oranlar", "Premium etkisi çıkarılmış şanslar. Aynı eşyayı veya grubu veren canavarlar"
     " birlikte sayıldı. Şans boşsa hiç düşmedi; en çok sütunu üst sınırdır.",
     (("monster", "Canavar"), ("slot_number", "Yuva"), ("gives", "Ne verir"), ("chance", "Şans %"), ("lowest", "En az %"),
      ("highest", "En çok %"), ("confidence", "Güven"), ("times_dropped", "Kaç kez düştü"), ("boxes_counted", "Bakılan kutu"),
      ("own_times_dropped", "Bu canavarda"), ("own_boxes_counted", "Bu canavarın kutuları"))),
    ("monsters", "Canavarlar", "Kesim sayısı, altın ve tecrübe. Bizdeki değerler aynı premium ile hesaplandı.",
     (("monster", "Canavar"), ("kills", "Kesim"), ("monster_level_official", "Seviyesi (resmi)"), ("monster_level_ours", "Seviyesi (bizde)"), ("looted", "Toplanan kutu"),
      ("opened_by_hand", "Elle açılan"), ("gold_min", "Altın en az"), ("gold_mean", "Altın ortalama"),
      ("gold_max", "Altın en çok"), ("gold_ours_min", "Bizde altın en az"), ("gold_ours_max", "Bizde altın en çok"),
      ("exp_per_kill", "Kesim başına tecrübe"), ("exp_ours", "Bizde tecrübe"), ("premium_type", "Premium"))),
    ("slots", "Düşme yuvaları", "Oyun her kesimde her yuva için ayrı zar atar; grup yuvası listesinden tek eşya verir.",
     (("monster", "Canavar"), ("slot", "Yuva"), ("gives", "Ne verir"), ("boxes_with", "Kaç kutuda"),
      ("looted", "Bakılan kutu"), ("rate_pct", "Oran %"), ("bar", "Aralık"), ("low_pct", "En az %"), ("high_pct", "En çok %"))),
    ("gates", "Seviye farkı", "Karakter canavardan çok yüksek seviyedeyse altın gelmez. O kesimler oranlara katılmadı;"
     " bu tablo hangi farkta kesildiğini gösterir.",
     (("monster", "Canavar"), ("monster_level_official", "Seviyesi (resmi)"), ("monster_level_ours", "Seviyesi (bizde)"),
      ("character_level", "Karakter seviyesi"), ("difference", "Fark"), ("kills", "Kesim"), ("gold", "Altın gelen kutu"),
      ("no_gold", "Altınsız kutu"), ("vanished_at_once", "Hemen kaybolan (boş) kutu"), ("never_looted", "Toplanmayan"), ("exp", "Tecrübe gelen"),
      ("ours_gives_gold", "Bizde altın gelir mi"), ("same", "Aynı mı"))),
    ("world", "Doğma süreleri", "Çevredeki herkesin kesimleri. Başkalarının kutularının içi görünmez.",
     (("monster", "Canavar"), ("deaths_seen", "Görülen ölüm"), ("own_boxes", "Bizim kutular"),
      ("other_players_boxes", "Başkalarının kutuları"), ("respawn_s_min_median_max", "Yeniden doğma sn (en az / orta / en çok)"),
      ("untouched_box_s_min_median_max", "Dokunulmayan kutunun ömrü sn"))),
    ("sessions", "Kayıtlar", "Hangi kayıt sayıldı, hangisi neden sayılmadı.",
     (("file", "Dosya"), ("start", "Başlangıç"), ("status", "Durum"), ("map", "Harita"), ("minutes", "Dakika"),
      ("character_level", "Seviye"), ("premium_type", "Premium"), ("own_boxes", "Bizim kutular"), ("looted", "Toplanan"),
      ("opened_by_hand", "Elle açılan"), ("why", "Neden sayılmadı"))),
)
WORDS = {"inside": "uyuyor", "outside": "uymuyor", "too few": "kesim az", "one find": "tek düşme", "good": "sağlam", "rough": "kaba", "only seen": "yalnız görüldü",
         "official table": "resmi tablo", "not seen": "hiç düşmedi", "not in our table": "bizde yok",
         "not comparable": "karşılaştırılamaz", "counted": "sayıldı", "not counted": "sayılmadı",
         "own server": "kendi sunucumuz", "duplicate": "aynı kayıt"}
TRANSLATED = {"amounts", "gives", "exp_per_kill", "exp_ours", "why", "item"}
PHRASES = (  # the few English phrases inside values
    (r"unknown x(\d+)", r"belirsiz x\1"), (r"\bgroup (\d+)", r"grup \1"), (r"level (\d+)", r"seviye \1"),
    (r"(\d+) kills", r"\1 kesim"), (r"(\d+) shared", r"\1 paylaşılan"), (r": None", ": bizde yok"),
    (r"item (\d+) \(not in our content\)", r"eşya \1 (bizde yok)"),
    (r"no loot or exp call occurs in it", "içinde kutu veya tecrübe yok"), (r"no zone login in the file", "oyuna giriş yok"),
    (r"no UDP datagram in the file", "oyun trafiği yok"), (r"the same bytes as (.+)", r"\1 ile aynı dosya"),
    (r"the same session as (.+)", r"\1 ile aynı oturum"), (r"(\d+) official logins gave no content", r"\1 giriş boş kaldı"),
    (r"server on this PC or in the home network", "kendi sunucumuz"),
    (r"copy of an official session through the local proxy", "resmi oturumun yerel kopyası"),
    (r"recording starts in the middle of the session.*", "kayıt oturumun ortasında başlıyor, giriş eksik"))
PREMIUM = {None: "bilinmiyor", 0: "yok", 1: "Elite", 2: "Royal", 3: "Farm", 4: "XP", 5: "Battle", 6: "Craft"}
STYLE = """
:root{--page:#f9f9f9;--card:#ffffff;--ink:#191919;--soft:#666666;--line:#e7e7e7;--bar:#257de0;--track:#e7e7e7}
@media(prefers-color-scheme:dark){:root{--page:#0b0b0b;--card:#191919;--ink:#efefef;--soft:#9c9c9c;--line:#303030;--bar:#338ced;--track:#474747}}
body{margin:0;padding:24px;background:var(--page);color:var(--ink);font:14px/1.45 system-ui,"Segoe UI",sans-serif}
h1{font-size:22px;margin:0 0 4px}p{color:var(--soft);margin:4px 0 12px;max-width:80ch}
.row{display:flex;flex-wrap:wrap;gap:8px;margin:12px 0;align-items:center}
button,input,select{font:inherit;color:inherit;background:var(--card);border:1px solid var(--line);border-radius:6px;padding:6px 10px}
button{cursor:pointer}button[aria-pressed=true]{border-color:var(--bar);box-shadow:inset 0 -2px var(--bar)}
.wrap{overflow:auto;max-height:75vh;background:var(--card);border:1px solid var(--line);border-radius:8px}
table{border-collapse:collapse;width:100%}th,td{padding:6px 10px;text-align:left;border-bottom:1px solid var(--line);vertical-align:top}
th{position:sticky;top:0;background:var(--card);cursor:pointer;white-space:nowrap}td.n{text-align:right;font-variant-numeric:tabular-nums}
svg{display:block}.track{fill:var(--track)}.ci{fill:var(--bar)}.ours{stroke:var(--ink);stroke-width:2}
"""
SCRIPT = """
const D=JSON.parse(document.getElementById('data').textContent);let at=0,sort=null,dir=1;const $=i=>document.getElementById(i);
const num=v=>v!==null&&v!==''&&!isNaN(v);
function bar(r){const NS='http://www.w3.org/2000/svg',s=document.createElementNS(NS,'svg');s.setAttribute('width',140);s.setAttribute('height',16);
 const add=(n,a,c)=>{const e=document.createElementNS(NS,n);for(const k in a)e.setAttribute(k,a[k]);e.setAttribute('class',c);s.append(e)};
 const x=v=>Math.min(100,+v)*1.4;add('rect',{x:0,y:6,width:140,height:4,rx:2},'track');
 add('rect',{x:x(r.low_pct),y:4,width:Math.max(2,x(r.high_pct)-x(r.low_pct)),height:8,rx:4},'ci');
 if(num(r.ours_with_premium_pct))add('line',{x1:x(r.ours_with_premium_pct),x2:x(r.ours_with_premium_pct),y1:0,y2:16},'ours');
 const t=document.createElementNS(NS,'title');t.textContent='Ölçülen %'+r.rate_pct+' (%'+r.low_pct+' – %'+r.high_pct+')'+(num(r.ours_with_premium_pct)?', bizde %'+r.ours_with_premium_pct:'');s.append(t);return s}
function draw(){const T=D[at],q=$('q').value.toLocaleLowerCase('tr'),m=$('m').value,v=$('v').value,only=$('only').checked;$('note').textContent=T.note;
 $('tabs').querySelectorAll('button').forEach((b,i)=>b.setAttribute('aria-pressed',i===at));
 $('vb').hidden=$('ob').hidden=T.key!=='items';$('mb').hidden=T.key==='sessions';
 let R=T.rows.filter(r=>(!q||T.columns.some(c=>String(r[c[0]]??'').toLocaleLowerCase('tr').includes(q)))&&(T.key==='sessions'||!m||r.monster===m)&&(T.key!=='items'||((!v||r.verdict===v)&&(!only||r.boxes_with>0))));
 if(sort)R=[...R].sort((a,b)=>{const x=a[sort],y=b[sort];return dir*(num(x)&&num(y)?x-y:num(x)?-1:num(y)?1:String(x??'').localeCompare(String(y??''),'tr'))});
 const h=document.createElement('tr');T.columns.forEach(c=>{const e=document.createElement('th');e.textContent=c[1]+(sort===c[0]?(dir>0?' ▲':' ▼'):'');
  if(c[0]!=='bar')e.onclick=()=>{dir=sort===c[0]?-dir:-1;sort=c[0];draw()};h.append(e)});$('head').replaceChildren(h);
 $('body').replaceChildren(...R.slice(0,3000).map(r=>{const l=document.createElement('tr');T.columns.forEach(c=>{const e=document.createElement('td');
  if(c[0]==='bar')e.append(bar(r));else{e.textContent=r[c[0]]??'';if(num(r[c[0]]))e.className='n'}l.append(e)});return l}));
 $('count').textContent=R.length+' satır'+(R.length>3000?' (ilk 3000 gösteriliyor)':'')}
D.forEach((T,i)=>{const b=document.createElement('button');b.textContent=T.title;b.onclick=()=>{at=i;sort=null;draw()};$('tabs').append(b)});
[...new Set(D[0].rows.map(r=>r.monster))].sort((a,b)=>a.localeCompare(b,'tr')).forEach(x=>$('m').append(new Option(x,x)));
[...new Set(D[0].rows.map(r=>r.verdict))].sort().forEach(x=>$('v').append(new Option(x,x)));
for(const i of ['q','m','v','only'])$(i).oninput=draw;draw();
"""


def page(t):
    data = []
    for key, title, note, columns in HTML_TABLES:
        keys = {c for c, _ in columns} | {"low_pct", "high_pct", "ours_with_premium_pct", "rate_pct"}
        rows = []
        for r in t[key]:
            row = {k: v for k, v in r.items() if k in keys}
            for new, old in (("chance", "chance_10000"), ("lowest", "low_10000"), ("highest", "high_10000")):
                if key == "proposed-chances" and r.get(old) is not None:
                    row[new] = r[old] / 100
            for k in TRANSLATED & set(row):
                for english, turkish in PHRASES:
                    row[k] = re.sub(english, turkish, str(row[k] if row[k] is not None else ""))
            for k in ("verdict", "status", "confidence"):
                if k in row:
                    row[k] = WORDS[row[k]]
            for k in ("ours_gives_gold", "same"):
                if k in row:
                    row[k] = {True: "evet", False: "hayır", None: ""}[row[k]]
            if "premium_type" in row:
                row["premium_type"] = PREMIUM.get(row["premium_type"], row["premium_type"])
            rows.append(row)
        data.append({"key": key, "title": title, "note": note, "columns": columns, "rows": rows})
    text = json.dumps(data, ensure_ascii=False).replace("<", "\\u003c")
    kills = sum(r["kills"] for r in t["monsters"])
    return ("<!DOCTYPE html><html lang=\"tr\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">"
            "<title>Resmi sunucu düşme oranları</title><style>%s</style><h1>Resmi sunucu düşme oranları</h1>"
            "<p>%s</p><div class=\"row\" id=\"tabs\"></div><p id=\"note\"></p><div class=\"row\">"
            "<input id=\"q\" type=\"search\" placeholder=\"Ara\" aria-label=\"Ara\">"
            "<label id=\"mb\">Canavar <select id=\"m\"><option value=\"\">hepsi</option></select></label>"
            "<label id=\"vb\">Sonuç <select id=\"v\"><option value=\"\">hepsi</option></select></label>"
            "<label id=\"ob\"><input id=\"only\" type=\"checkbox\" checked> yalnız düşenler</label>"
            "<span id=\"count\"></span></div><div class=\"wrap\"><table><thead id=\"head\"></thead><tbody id=\"body\"></tbody></table></div>"
            "<script type=\"application/json\" id=\"data\">%s</script><script>%s</script></html>") % (
                STYLE, html.escape("Bizim karakterin %d kesiminden. Hiç toplanmayan kutular boş sayılmaz, hesaba katılmaz."
                                   " Seviye farkı yüzünden altın vermeyen kesimler de dışarıda (%d kutu)."
                                   " Az kesimle bulunan oran geniş bir aralık verir." % (kills, len(t["behind_gate"]))), text, SCRIPT)


def write(folder, files, sessions, content, precision):
    folder.mkdir(parents=True, exist_ok=True)
    t = build_tables(files, sessions, content)
    for name in CSV_FILES:
        write_csv(folder / (name + ".csv"), t[name])
    (folder / "report.md").write_text(markdown(t, content, precision), encoding="utf8", newline="\n")
    (folder / "index.html").write_text(page(t), encoding="utf8", newline="\n")
    return t

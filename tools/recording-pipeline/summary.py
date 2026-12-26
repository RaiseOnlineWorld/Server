"""The summary for the user (Turkish, plain words): what is new, what is unknown, what is still missing."""

import collections
import re

import drop_rates
from drop_report import PHRASES
from rule_check import KINDS, groups, read

FAR = 1.5  # times the rule: an ordinary monster this far off is named
MOST = 12  # lines per list; the rest is counted and stands in the CSV files
COLUMNS = {"level": "seviye", "maximum_health": "can", "maximum_mana": "mana", "damage": "saldırı", "defense": "savunma",
           "attack_delay": "vuruş aralığı", "experience": "tecrübe", "money": "altın", "maximum_gold_drop_level": "altın veren en yüksek seviye",
           "poison_resistance": "zehir direnci"}


def shorten(lines, most=MOST):
    return lines[:most] + (["- … ve %d satır daha (CSV dosyalarında)" % (len(lines) - most)] if len(lines) > most else [])


def percent(chance):
    return ("%.2f" % (chance / 100)).rstrip("0").rstrip(".") + " %" if chance is not None else "yok"


def turkish(text):
    for english, words in PHRASES:
        text = re.sub(english, words, text)
    return text


def recorded(sessions, new):
    """What the new recordings hold; those without a countable game only by number and reason."""
    out, empty = [], collections.Counter()
    for name in new:
        mine = [r for r in sessions if r["file"] == name]
        counted = [r for r in mine if r["status"] == "counted"]
        if not counted:
            why = turkish(next((r["why"] for r in mine if r["why"]), ""))
            empty["aynı kayıt başka dosyada da var" if "aynı" in why else why] += 1
            continue
        maps = ", ".join(dict.fromkeys(r["map"].removeprefix("L_") for r in counted if r["map"]))
        out.append("- %s: %.0f dakika, %s, seviye %s, %d kutumuz, %d tanesi toplandı" % (
            name, sum(float(r["minutes"] or 0) for r in counted), maps, " / ".join(dict.fromkeys(r["character_level"] for r in counted)),
            sum(int(r["own_boxes"]) for r in counted), sum(int(r["looted"]) for r in counted)))
    if empty:
        out.append("- Oyun sayılmayan %d kayıt: %s" % (sum(empty.values()), "; ".join("%s (%d)" % x for x in empty.most_common())))
    return out


def new_monsters(seen, tracked):
    """Monsters the recordings show that the tracked values do not have yet."""
    known = {r["npc_id"] for r in tracked}
    return {r["monster_id"]: r for r in seen if r["monster_id"] not in known}


def chance_lines(changes, names, gives):
    out = []
    for c in changes:
        what = gives.get((str(c["npc_id"]), str(c["slot"])), "grup %s" % c["group"] if c["group"] else "eşya %s" % c["item_id"])
        out.append("- %s, %s: %s → %s%s" % (names.get(str(c["npc_id"]), c["npc_id"]), what.replace("group", "grup"), percent(c["old"]),
                                            percent(c["new"]), " (kaba)" if c["status"] == "guessed" else ""))
    return out


def value_lines(changes, names):
    by = collections.defaultdict(list)
    for c in changes:
        if c["confidence"] != "rule":
            by[str(c["npc_id"])].append("%s %s → %s%s" % (COLUMNS.get(c["column"], c["column"]), "yok" if c["old"] is None else c["old"],
                                                         c["new"], " (kaba)" if c["status"] == "guessed" else ""))
    return ["- %s: %s" % (names.get(m, m), "; ".join(v)) for m, v in sorted(by.items(), key=lambda x: int(x[0]))]


def unknown_lines(unknown):
    out, waiting = [], 0
    for name, sections in unknown:
        out += ["- %s" % text for mark, text in sections["A"] if mark == "NEW"]
        waiting += sum(mark != "NEW" for mark, _ in sections["A"])
    return list(dict.fromkeys(out)), waiting


def missing_values(cover, maps):
    """(ordinary, bosses): monsters of the visited maps whose values are not complete. First those that have
    been met already, the ones with the fewest missing hits on top."""
    out, bosses = [], []
    for r in cover:
        lacks = [text for column, text in (("level_hp_mp", "can"), ("attack", "saldırı"), ("defence", "savunma")) if r[column] == "missing"]
        if lacks and set(r["maps"].split()) & maps:
            hits = [(int(r[column] or 0), text) for column, text in (("more_hits_taken", "yenecek"), ("more_hits_dealt", "vurulacak"))]
            line = (len(lacks), sum(n for n, _ in hits), r["name"] or r["npc_id"], lacks, ["%d vuruş %s" % x for x in hits if x[0]])
            (bosses if r["boss"] == "True" else out).append(line)
    return [x[2:] for x in sorted(out)], [x[2:] for x in sorted(bosses)]


def missing_chances(chances):
    """{what a slot gives: (finds, boxes, boxes still needed)} of the chances that are only rough."""
    out = {}
    for r in chances:
        if r["confidence"] in ("rough", "only seen") and r["boxes_counted"] and r["slot_number"]:
            k, n = int(r["times_dropped"]), int(r["boxes_counted"])
            out[r["gives"]] = (k, n, max(0, drop_rates.boxes_needed(k / n) - n) if k < n else 0)
    return dict(sorted(out.items(), key=lambda x: -x[1][1]))


def rule_lines(table):
    out = []
    for kind, found in groups(table).items():
        parts = []
        for name, key in (("saldırı", "attack"), ("savunma", "defence")):
            if found[key]:
                n, low, middle, high = found[key]
                parts.append("%s orta %.2f kat (%.2f ile %.2f arası, %d canavar)" % (name, middle, low, high, n))
        out.append("- %s: %s" % (KINDS[kind], "; ".join(parts) or "henüz ölçülen yok"))
    far = sorted((r for r in table if r["kind"] == "ordinary" and max(r.get("attack_ratio", 0), r.get("defence_ratio", 0)) >= FAR),
                 key=lambda r: -max(r.get("attack_ratio", 0), r.get("defence_ratio", 0)))
    return out + ["- %s (%s, seviye %d): saldırı %s kat, savunma %s kat" % (
        r["name"], KINDS[r["kind"]], r["level"], r.get("attack_ratio", "?"), r.get("defence_ratio", "?"))
        for r in [x for x in table if x["kind"] != "ordinary"] + far]


def text_of(facts, data):
    """`facts`: what the driver found; `data`: the rows of the CSV files by name."""
    names = {r["npc_id"]: r["name"] for r in data["coverage"]} | {r["npc_id"]: r["monster"] for r in data["chances"]} | {
        r["monster_id"]: r["name"] for r in data["seen"]}
    gives = {(r["npc_id"], r["slot_number"]): r["gives"] for r in data["chances"]}
    lines = ["# Kayıt özeti, %s" % facts["made"], "", "## Yeni kayıtlar", ""]
    lines += recorded(data["sessions"], facts["new"]) or ["- Yeni kayıt yok; önceki %d kayıt geçerli." % len(facts["all"])]
    lines += ["- %s hâlâ yazılıyor, bu seferlik dışarıda." % name for name in facts["open"]]

    fresh = new_monsters(data["seen"], data["tracked"])
    lines += ["", "## Yeni canavarlar: %d" % len(fresh), ""]
    lines += shorten(["- %s: seviye %s, can %s" % (r["name"] or m, r["level"], r["hp"]) for m, r in fresh.items()]) or ["- Yok."]

    preview = facts["preview"]
    if "error" in preview:
        lines += ["", "## Veritabanı değerleri", "", "- Üretici dosyaları kabul etmedi: %s" % preview["error"]]
    else:
        chances, values = chance_lines(preview["chances"], names, gives), value_lines(preview["values"], names)
        lines += ["", "## Değişecek düşme şansları: %d" % len(chances), "", *(shorten(chances) or ["- Yok."]),
                  "", "## Değişecek canavar değerleri: %d canavar" % len(values), "", *(shorten(values) or ["- Yok."])]

    new, waiting = unknown_lines(facts["unknown"])
    lines += ["", "## Bilinmeyen paketler: %d" % len(new), "", *(shorten(new) or ["- Yok."])]
    if waiting:
        lines.append("- %d tanesi zaten listemizde, adı aranıyor." % waiting)

    lines += ["", "## Boss kuralı kontrolü", "", "Ölçülen değer, bizim tahmin kuralının kaç katı:", "", *rule_lines(facts["rule"])]

    maps = {r["map"] for r in data["sessions"] if r["status"] == "counted" and r["map"] and (r["file"] in facts["new"] or not facts["new"])}
    lacks = missing_values(data["coverage"], maps)
    ordinary, bosses = lacks
    lines += ["", "## Hâlâ eksik", "", "Gezilen haritalarda değeri tam ölçülmemiş canavar: %d (ayrıca %d boss)" % (len(ordinary), len(bosses)), ""]
    lines += shorten(["- %s: %s eksik%s" % (n, ", ".join(what), "; " + ", ".join(hits) if hits else "") for n, what, hits in ordinary])
    rough = missing_chances(data["chances"])
    lines += ["", "Şansı kesinleşmemiş düşmeler:", ""]
    lines += shorten(["- %s: %d kutuda %d kez%s" % (what.replace("group", "grup"), n, k,
                                                   ", yaklaşık %d kutu daha" % need if need else "")
                      for what, (k, n, need) in rough.items()]) or ["- Yok."]
    return "\n".join(lines) + "\n"


def write(out, facts, root):
    data = {"sessions": read(out / "drops" / "sessions.csv"), "chances": read(out / "for-generator" / "proposed-chances.csv"),
            "coverage": read(out / "coverage.csv"), "seen": read(out / "monsters-seen.csv"),
            "tracked": read(root / "data" / "official-values" / "measured-values.csv")}
    text = text_of(facts, data)
    (out / "ozet.md").write_text(text, encoding="utf8", newline="\n")
    return text

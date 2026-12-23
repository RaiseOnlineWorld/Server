"""The recording summary: every own looted box of the official recordings, without anything private.

    bash C:/rizeonline/.superpowers/scripts/capture-lock.sh droprates \
        python tools/drop-list-chances/export_boxes.py --tool <checkout>/tools/drop-tables --out <file>

Reads the recordings through tools/drop-tables (its cache; a recording the cache lacks is read once, one at a
time, so run it through the readers' lock). Kills behind the level gate (no item can drop there) and kills of
other players are left out, as tools/drop-tables leaves them out. The lists of `--lists` name the items whose
visibility is written per box: `unseen` holds the items of the monster's lists that the box could NOT have shown
(the auto-loot filter would have hidden them, or cannot tell), so a box counts for an entry only when it could
have shown every item of it.

The summary holds per box: monster, client build, day of the recording, premium type and its drop percent,
whether it was looted, the items with their pieces, the gold and `unseen`. No file name, time, character,
account, address or text: generate.py refuses a summary with anything else.
"""

import argparse
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import lists as lists_mod  # noqa: E402

ROOT = HERE.parents[1]


def summary(sessions, groups, behind, content, lists, build):
    """The summary rows of one build: own kills in front of the gate, plus the count behind it."""
    out = []
    for g in sorted(groups.values(), key=lambda g: (g.monster, str(g.premium), g.build)):
        if g.build != build:
            continue
        premium = content.premium.get(g.premium)
        candidates = lists.candidates(g.monster)
        for b in sorted(g.boxes, key=lambda b: (b["start"], b["killed"])):
            looted = b["view"] != "unknown"
            row = {"monster": g.monster, "build": g.build, "day": b["start"][:10], "premium": g.premium,
                   "drop_percent": None if premium is None else premium["drop_percent"], "looted": looted,
                   "items": [[i, a] for i, a in b["items"]] if looted else [],
                   "gold": b["gold"] if looted and b["gold"] and b["gold_paid"] else None, "unseen": []}
            if looted:
                seen_items = {i for i, _ in b["items"]}
                row["unseen"] = sorted(i for i in candidates if i not in seen_items
                                       and visible(b, content.items.get(i)) is not True)
            out.append(row)
    gated = {}
    for b in behind:
        if b["build"] == build:
            gated[b["monster"]] = gated.get(b["monster"], 0) + 1
    return {"build": build, "boxes": out, "behind_gate": [[m, n] for m, n in sorted(gated.items())]}


def visible(box, row):
    import drop_rates  # noqa: PLC0415 (the tool's own module, on the path once main() set it)
    return drop_rates.visible(box, row)


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("--tool", type=Path, required=True, help="the tools/drop-tables folder")
    p.add_argument("--lists", type=Path, default=ROOT / "data/builds/2026-12-17")
    p.add_argument("--build", default="2026-12-17")
    p.add_argument("--out", type=Path, required=True)
    a = p.parse_args()
    tool = a.tool.resolve()
    sys.path.insert(0, str(tool))
    import drop_rates  # noqa: PLC0415
    import recordings  # noqa: PLC0415
    from drop_content import Content  # noqa: PLC0415

    recordings.quiet()
    content = Content(tool / "out" / "content")
    lists = lists_mod.load(a.lists)
    files, read = recordings.load(recordings.recordings(), tool / "out", False)
    if not files:
        raise SystemExit("no recording found")
    recordings.check_reasons(files)
    sessions = recordings.evaluate(files)
    groups, behind, _, _ = drop_rates.groups(sessions, content)
    result = summary(sessions, groups, behind, content, lists, a.build)
    if not result["boxes"]:
        raise SystemExit("no own kill of build %s in the recordings" % a.build)  # the vacuum guard
    a.out.parent.mkdir(parents=True, exist_ok=True)
    a.out.write_text(json.dumps(result, indent=0, sort_keys=True) + "\n", encoding="utf8")
    print("%d files (%d read now), %d own kills of build %s, %d behind the level gate; written to %s" % (
        len(files), read, len(result["boxes"]), a.build, sum(n for _, n in result["behind_gate"]), a.out.name))


if __name__ == "__main__":
    main()

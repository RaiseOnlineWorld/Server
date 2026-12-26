"""What the generator of tools/capture-content would change, as JSON. Writes nothing.

    python preview.py <checkout> <folder with the measured files>

Runs in a process of its own: the tools have modules of the same name.
"""

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "capture-content"))

import generate  # noqa: E402

MONSTERS = ("monster-values.csv", "proposed-level-limits.csv")


def main():
    root, folder = Path(sys.argv[1]), Path(sys.argv[2])
    try:
        work = generate.plan(root, generate.read(folder / "proposed-chances.csv"), generate.read(folder / "proposed-exp-gold.csv"),
                             [r for name in MONSTERS for r in generate.read(folder / name)])
    except generate.InputError as error:
        print(json.dumps({"error": str(error)}))
        return
    changes = work["changes"] if work else {"chances": [], "values": [], "refused": []}
    print(json.dumps({
        "chances": [{"npc_id": r["drop_table_id"], "slot": r["slot_number"], "item_id": r["item_id"], "group": r["drop_group_id"],
                     "old": old, "new": r["chance"], "status": r["status"]} for r, old in changes["chances"]],
        "values": [{"npc_id": r["npc_id"], "column": r["column_name"], "old": old, "new": r["value"], "status": r["status"],
                    "confidence": r["confidence"]} for r, old in changes["values"]],
        "refused": [str(x) for x in changes["refused"]]}))


if __name__ == "__main__":
    main()

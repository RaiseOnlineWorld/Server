"""Drop statistics from every recording of the official server.

    python tools/drop-tables/drop_stats.py --all                 every known folder
    python tools/drop-tables/drop_stats.py FILE [FILE ...]       only these files
    options: --out DIR, --fresh (ignore the cache), --precision 0.25

Writes report.md, monsters.csv, items.csv, slots.csv, segments.csv, sessions.csv,
gates.csv, behind_gate.csv, world.csv, proposed-chances.csv, proposed-exp-gold.csv, seen-too-few.csv, other-yields.csv, proposed-level-limits.csv and index.html (Turkish)
to tools/drop-tables/out (git-ignored). A file's result is cached by its content and by the code that
read it, so a new recording costs only itself. A recording that is still being written is read from a
copy; files of an interrupted recording are read as one. One recording is read at a time. On the
PC the recordings are made on, run it through the readers' lock:
    bash C:/rizeonline/.superpowers/scripts/capture-lock.sh drops python tools/drop-tables/drop_stats.py --all

The run fails when a file gives no session and nothing says why.

Our own numbers come from out/content: run `python tools/drop-tables/drop_content.py` once before.
"""

import argparse
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import drop_rates  # noqa: E402
import drop_report  # noqa: E402
import recordings  # noqa: E402
from drop_content import Content  # noqa: E402


def main():
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("files", nargs="*", type=Path)
    p.add_argument("--all", action="store_true")
    p.add_argument("--out", type=Path, default=HERE / "out")
    p.add_argument("--fresh", action="store_true")
    p.add_argument("--precision", type=float, default=drop_rates.PRECISION)
    a = p.parse_args()
    if a.all == bool(a.files):
        p.error("give --all or files")
    if any(recordings.KEYS in f.name for f in a.files):
        p.error("key files are never read")
    recordings.quiet()
    drop_rates.PRECISION = a.precision
    content = Content()
    files, read = recordings.load(
        recordings.recordings() if a.all else recordings.joined(a.files), a.out, a.fresh)
    if not files:
        raise SystemExit("no recording found")
    recordings.check_reasons(files)
    sessions = recordings.evaluate(files)
    drop_report.write(a.out, files, sessions, content, a.precision)
    counted = [s for s in sessions if s["counted"]]
    print("%d files (%d read now, the rest from the cache), %d sessions counted, %d own kills; report in %s" % (
        len(files), read, len(counted), sum(b["own"] for s in counted for b in s["boxes"]), a.out))


if __name__ == "__main__":
    main()

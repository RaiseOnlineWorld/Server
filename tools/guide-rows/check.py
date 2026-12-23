#!/usr/bin/env python3
"""Finds rows of the player guide in tracked files (K220 (4); since K286 the guide's data may stay in
`docs/research/guide/`, which this check skips).

Usage: python tools/guide-rows/check.py [--list-citations]
Tests: python tools/guide-rows/test_check.py

Four checks over `git ls-files`:
  1. no tracked file lies in a folder that is local only;
  2. no data file, and no Markdown table row, carries a source key of the guide (`RR-...`), the
     certainty mark GUIDE in a CSV, or an address of a page of the guide;
  3. if the local tables are on this machine, no Markdown line under `docs/research` or in the
     plans of Phases 5 to 8 holds the name and the large number of one of their rows. (A CSV row is
     judged by its source key: an official row may have the same value.)
  4. no `.rs`, `.sql` or `.toml` file holds a number of two or more digits (an item id, a level, an
     amount) in its code within NEAR lines of a citation of the guide. A Rust constant whose text cites
     the guide is a citation wherever the file names it, for the whole record it stands in. Numbers in comments and in texts do not count.
     Places a person has read and found to rest on another source stand in REVIEWED, with the reason.
A sentence that names the guide as evidence is a citation. It is allowed and only listed on request.
Exit code 0 = clean, 1 = guide rows found, 2 = the check itself could not run.
"""

import csv
import pathlib
import re
import subprocess
import sys

LOCAL_ONLY = ("docs/research/riserehberi/", "docs/research/local/")
LOCAL_TABLES = "docs/research/local/guide-tables"
DATA_SUFFIXES = {".csv", ".json", ".jsonl", ".toml", ".sql", ".ron", ".yaml", ".yml"}
CODE_SUFFIXES = {".rs", ".sql", ".toml"}
TEXT_SUFFIXES = DATA_SUFFIXES | {".md", ".rs", ".py"}
ROW_FOLDERS = ("docs/research/", "docs/superpowers/plans/2026-12-22-")
NOT_A_NAME = {"source", "note", "unit", "certainty", "topic"}
SELF = "tools/guide-rows/"
# K286: the guide's own data may be kept in the repository in this folder.
GUIDE_DATA = "docs/research/guide/"
SKIP = ("graphify-out/", SELF, GUIDE_DATA)
# Lines between a citation and a value that belongs to it.
NEAR = 3
# The most lines of a record read on each side of a constant that cites the guide.
BLOCK = 60

# (file, a text of the cited line, why the numbers beside it are not the guide's).
REVIEWED: tuple[tuple[str, str, str], ...] = (
    (
        "migrations/content/0050_premium_override.sql",
        "official shop text (2026-12-19) and fan site",
        "the official shop names the same limit (K189)",
    ),
    (
        "migrations/content/0054_cash_shop_product.sql",
        "the fan guide names",
        "price from the official shop, item number and uses from the client; the guide was compared",
    ),
)

SOURCE_KEY = re.compile(r"\bRR-[a-z][a-z0-9]*\b")
CSV_MARK = re.compile(r"(^|,)GUIDE(,|$)")
PAGE = re.compile(r"riserehberi\.com/[a-z]")
CITATION = re.compile(r"riserehberi|\bfan[- ](?:site|guide)\b|\bplayer guide\b", re.IGNORECASE)
# What every match above holds, in lower case: a file without any of them needs no line by line look.
HINTS = ("riserehberi", "fan site", "fan-site", "fan guide", "fan-guide", "player guide", "rr-", "guide,", ",guide")
RUST_CONSTANT = re.compile(r"\b(?:const|static)\s+([A-Z][A-Z0-9_]*)\s*:")
TEXTS = {
    ".rs": re.compile(r'"(?:[^"\\]|\\.)*"'),
    ".sql": re.compile(r"'(?:[^']|'')*'"),
    ".toml": re.compile(r'"(?:[^"\\]|\\.)*"|\'[^\']*\''),
}
COMMENTS = {".rs": "//", ".sql": "--", ".toml": "#"}
NUMBER = re.compile(r"(?<![\w.])\d[\d_]+(?![\w.]*[A-Za-z])")


def git(*args: str) -> str:
    return subprocess.run(
        ["git", *args], capture_output=True, check=True, encoding="utf-8"
    ).stdout


def main_checkout(root: pathlib.Path) -> pathlib.Path:
    """The local tables lie in the main checkout, also when this runs in a worktree."""
    common = pathlib.Path(git("rev-parse", "--path-format=absolute", "--git-common-dir").strip())
    return common.parent if common.name == ".git" else root


def fingerprints(folder: pathlib.Path) -> dict[str, tuple[str, str]]:
    """Per guide row the cells that must all appear in one line: a name and a large number."""
    marks: dict[str, tuple[str, str]] = {}
    for path in sorted(folder.glob("*.csv")):
        if path.name == "sources.csv":
            continue
        with path.open(encoding="utf-8", newline="") as file:
            for number, row in enumerate(csv.DictReader(file), start=2):
                if not all(key.startswith("RR") for key in row["source"].split("+")):
                    continue
                cells = [value for key, value in row.items() if key not in NOT_A_NAME and value]
                large = [value for value in cells if re.fullmatch(r"\d{5,}", value)]
                names = [value for value in cells if " " in value and re.search(r"[A-Za-z]{4}", value)]
                if large and names:
                    marks[f"{path.name}:{number}"] = (max(names, key=len), large[0])
    return marks


def block(lines: list[str], number: int) -> range:
    """The lines around `number` that are indented at least as deep: the record a field belongs to."""
    def is_inside(line: str) -> bool:
        return not line.strip() or len(line) - len(line.lstrip()) >= depth

    depth = len(lines[number]) - len(lines[number].lstrip())
    first = last = number
    while depth and first > 0 and number - first < BLOCK and is_inside(lines[first - 1]):
        first -= 1
    while depth and last + 1 < len(lines) and last - number < BLOCK and is_inside(lines[last + 1]):
        last += 1
    return range(first, last + 1)


def code_values(name: str, lines: list[str]) -> list[str]:
    """Check 4: the numbers in the code of `lines` that stand beside a citation of the guide."""
    suffix = pathlib.PurePosixPath(name).suffix
    texts, comment = TEXTS[suffix], COMMENTS[suffix]
    reviewed = [text for file, text, _ in REVIEWED if file == name]
    cited = {
        number
        for number, line in enumerate(lines)
        if CITATION.search(line) and not any(text in line for text in reviewed)
    }
    blocks: set[int] = set()
    if suffix == ".rs":
        constants = set()
        for number in cited:
            # The name stands on the line of the text or, in a long constant, just above it.
            for above in range(number, max(-1, number - NEAR), -1):
                if constant := RUST_CONSTANT.search(lines[above]):
                    constants.add(constant.group(1))
                    break
        if constants:
            used = re.compile(r"\b(?:" + "|".join(sorted(constants)) + r")\b")
            named = [number for number, line in enumerate(lines) if used.search(line)]
            cited.update(named)
            for number in named:
                blocks.update(block(lines, number))
    beside = blocks | {
        near
        for number in cited
        for near in range(max(0, number - NEAR), min(len(lines), number + NEAR + 1))
    }
    found = []
    for number in sorted(beside):
        code = texts.sub('""', lines[number]).split(comment, 1)[0]
        if value := NUMBER.search(code):
            found.append(f"{name}:{number + 1}: the value {value.group(0)} beside a citation of the guide")
    return found


def findings(name: str, text: str, marks: dict[str, tuple[str, str]]) -> tuple[list[str], list[str]]:
    """What is wrong in the tracked file `name`, and its citations."""
    suffix = pathlib.PurePosixPath(name).suffix
    is_data = suffix in DATA_SUFFIXES
    in_row_folder = name.startswith(ROW_FOLDERS)
    compared = marks if suffix == ".md" and in_row_folder else {}
    low = text.lower()
    if not compared and not any(hint in low for hint in HINTS):
        return [], []
    found: list[str] = []
    citations: list[str] = []
    lines = text.splitlines()
    for number, line in enumerate(lines, start=1):
        place = f"{name}:{number}"
        is_row = is_data or (suffix == ".md" and line.lstrip().startswith("|"))
        if is_row and SOURCE_KEY.search(line) and in_row_folder:
            found.append(f"{place}: a source key of the guide")
        elif suffix == ".csv" and CSV_MARK.search(line):
            found.append(f"{place}: the mark GUIDE")
        elif is_data and PAGE.search(line):
            found.append(f"{place}: the address of a page of the guide")
        elif compared:
            plain = re.sub(r"(?<=\d)[.,](?=\d{3})", "", line)
            numbers = set(re.findall(r"\d+", plain))
            for row, (label, value) in compared.items():
                if value in numbers and label in line:
                    found.append(f"{place}: the values of the local row {row}")
                    break
        if CITATION.search(line):
            citations.append(f"{place}: {line.strip()[:160]}")
    if citations and suffix in CODE_SUFFIXES:
        found.extend(code_values(name, lines))
    return found, citations


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    root = pathlib.Path(git("rev-parse", "--show-toplevel").strip())
    tables = main_checkout(root) / LOCAL_TABLES
    marks = fingerprints(tables) if tables.is_dir() else {}
    found: list[str] = []
    citations: list[str] = []
    read = 0
    for name in git("-C", str(root), "ls-files", "-z").split("\0"):
        if not name:
            continue
        if name.startswith(LOCAL_ONLY):
            found.append(f"{name}: a tracked file in a local folder")
            continue
        path = root / name
        if name.startswith(SKIP) or path.suffix not in TEXT_SUFFIXES or not path.is_file():
            continue
        read += 1
        wrong, cited = findings(name, path.read_text(encoding="utf-8", errors="replace"), marks)
        found.extend(wrong)
        citations.extend(cited)
    if read == 0:
        print("guide rows: no file was read", file=sys.stderr)
        return 2
    for entry in found:
        print(entry)
    if "--list-citations" in sys.argv[1:]:
        print("\n".join(["Citations (allowed):", *citations]))
    values = f"{len(marks)} local rows compared" if marks else "local tables not here, values not compared"
    print(f"guide rows: {read} files, {len(found)} findings, {len(citations)} citations, {values}")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())

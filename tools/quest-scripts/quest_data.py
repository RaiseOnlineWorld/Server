"""Reads the quests of a build snapshot (`data/builds/<build>`), which is not in git.

A new build is often read in two steps: the packages at once, the client's memory tables (NPC of a
quest, on or off, item names) later. `--quests` names an export of the quest packages that is not in
a snapshot yet; `--base` names an older snapshot that lends the tables the snapshot does not have.
When the registrations are not of the same build as the quests, `Snapshot.borrowed` is true and a
quest that the older build does not have is in the state `unread`.
"""

from __future__ import annotations

import json
import pathlib
from dataclasses import dataclass, field

QUEST_ROOT = "/Game/MMO/Quests/"
START, END, WHEEL_SOLO, WHEEL_PARTY = 1, 2, 10, 11


@dataclass
class Quest:
    key: str
    properties: dict
    registrations: list[dict] = field(default_factory=list)
    unread: bool = False

    @property
    def folder(self) -> str:
        return self.key.rsplit("/", 1)[0]

    @property
    def title(self) -> str:
        return plain(self.properties.get("Name"))

    def number(self, name: str, default: int = 0) -> int:
        value = self.properties.get(name)
        return default if value is None else value

    def flag(self, name: str, default: bool = False) -> bool:
        return self.properties.get(name, default)

    def rows(self, name: str) -> list[dict]:
        return self.properties.get(name) or []

    @property
    def state(self) -> str:
        """`offered`, `off` (only disabled registrations), `unregistered`, or `unread`: its registration is not known."""
        if self.unread:
            return "unread"
        if not self.registrations:
            return "unregistered"
        starts = [r for r in self.registrations if r["Type"] != END and r["Status"] == 1]
        return "offered" if starts else "off"


def plain(text) -> str:
    """The English text of an Unreal text value, on one line."""
    if isinstance(text, dict):
        text = text.get("SourceString") or text.get("CultureInvariantString")
    return " ".join((text or "").split())


def lines(path: pathlib.Path):
    with path.open(encoding="utf-8") as file:
        for line in file:
            if line.strip():
                yield json.loads(line)


def key_of(asset_path: str) -> str:
    """`/Game/MMO/Quests/A/B.B` becomes `A/B`."""
    package, _, name = asset_path.partition(".")
    if not package.startswith(QUEST_ROOT) or package.rsplit("/", 1)[-1] != name:
        raise ValueError(f"not a quest path: {asset_path}")
    return package[len(QUEST_ROOT) :]


QUESTS = "data/quests/pak_quest_assets.jsonl"
# The importer reads `dump_ram_QUEST_MANAGER.jsonl` (tools/ro-import, quest_map input); an older export named the
# same table `live_ram_`. The first of the two that a snapshot has counts.
REGISTRATIONS = "dump_ram_QUEST_MANAGER.jsonl"
OLDER_REGISTRATIONS = "live_ram_QUEST_MANAGER.jsonl"
MONSTERS = "data/database/monster-info.jsonl"
ITEMS = "dump_ram_ITEMEXT_*.jsonl"


def quest_properties(path: pathlib.Path) -> dict[str, dict]:
    """Key -> properties. An export may hold one package twice (base and patch), but only with equal content."""
    quests: dict[str, dict] = {}
    packages: dict[str, dict] = {}
    for record in lines(path):
        package = record["path"]
        if package in packages:
            if packages[package] != record:
                raise ValueError(f"{package} stands twice in {path.name} with different content")
            continue
        packages[package] = record
        for export in record["exports"]:
            if export["Type"] != "Quest":
                continue
            key = key_of(export["Properties"]["AssetPath"])
            if key in quests:
                raise ValueError(f"quest {key} stands twice in the snapshot")
            quests[key] = export["Properties"]
    return quests


class Snapshot:
    def __init__(self, folder: pathlib.Path, quests: pathlib.Path | None = None, base: pathlib.Path | None = None):
        self.folder = folder
        self.base = base
        quest_file = quests or folder / QUESTS
        registrations = self._file(REGISTRATIONS)
        if not registrations.is_file():
            registrations = self._file(OLDER_REGISTRATIONS)
        # Quests and registrations belong together only when both are of one snapshot.
        self.borrowed = quest_file.resolve() != (registrations.parent / QUESTS).resolve()
        self.registrations_of = registrations.parent.name
        self.quests = self._quests(quest_file, registrations)
        self.items = self._items()
        self.npcs = {row["id"]: row["name"] for row in lines(self._file(MONSTERS))}

    def _file(self, name: str) -> pathlib.Path:
        path = self.folder / name
        return self.base / name if self.base and not path.is_file() else path

    def _quests(self, quest_file: pathlib.Path, registrations: pathlib.Path) -> dict[str, Quest]:
        quests = {key: Quest(key, properties) for key, properties in quest_properties(quest_file).items()}
        if self.borrowed:
            known = quest_properties(registrations.parent / QUESTS)
            for key, quest in quests.items():
                quest.unread = key not in known
        for row in lines(registrations):
            quest = quests.get(key_of(row["AssetPath"]))
            if quest is not None:  # one disabled registration names a quest without data
                quest.registrations.append(row)
        return dict(sorted(quests.items(), key=lambda pair: pair[0].encode()))

    def _items(self) -> dict[int, str]:
        paths = sorted(self.folder.glob(ITEMS))
        if not paths and self.base:
            paths = sorted(self.base.glob(ITEMS))
        items: dict[int, str] = {}
        for path in paths:
            for row in lines(path):
                items[row["Num"]] = plain(row["strName"])
        return items


def add_source_arguments(parser, root: pathlib.Path):
    parser.add_argument("--snapshot", type=pathlib.Path, default=root / "data/builds/2026-12-04")
    parser.add_argument("--quests", type=pathlib.Path, help="an export of the quest packages outside a snapshot")
    parser.add_argument("--base", type=pathlib.Path, help="an older snapshot for the tables the snapshot lacks")


def missing_source(options) -> str | None:
    """What stands in the way of reading, as text for the user."""
    if not options.snapshot.is_dir():
        return f"no snapshot at {options.snapshot}; name one with --snapshot"
    if options.quests and not options.quests.is_file():
        return f"no quest export at {options.quests}"
    if options.base and not options.base.is_dir():
        return f"no snapshot at {options.base}; name one with --base"
    return None

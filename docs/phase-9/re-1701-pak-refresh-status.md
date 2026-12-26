# 17.0.1 pak-export / zendecoded refresh — status (2026-12-25)

Refreshing the extracted-content copies for the 2026-12-23 (17.0.1) client with the new
`Ingame_1701.usmap`.

## DataTables / MonsterInfoDb — refreshed in place
`scripts/export_pak_databases.py` re-run with `RO_USMAP=…/RiseOnline-Win64-Shipping-Ingame_1701.usmap`
→ overwrote `data/database/pak_mmo_datatables.jsonl` + `pak_mmo_database.jsonl` and rebuilt
`monster-info.jsonl`. These now reflect 17.0.1 read through the correct 17.0.1 mappings (the
`Ingame_17` usmap mis-decoded `CraftingExchangeAsset` to garbage; the `Ingame_1701` usmap fixes it).
No second copy kept.

## zendecoded mirror — CANNOT be refreshed for 17.0.1 (and is obsolete)
`scripts/mirror_zendecoded.py` cannot run for 17.0.1:
- its inputs are gone — `pakunpack\Content\MMO\Blueprints`, `pakunpack\MMO\Blueprints` and
  `zendecoded_workdir\extracted_all\…` are all **absent** (the old loose `pakunpack` was deleted to
  reclaim disk);
- the legacy pipeline that filled them (`retoc` → split `.uasset`/`.uexp`) **cannot read the 17.0.1
  IoStore container** ("failed to fill whole buffer"), and the CUE4Parse `save` path yields a
  **combined** `.uasset` (no separate `.uexp`), which the legacy mirror/kismet shape needs.

It does not need refreshing: **`cue4parse-export` (`list` / `export` / `kismet`) with
`RO_USMAP=Ingame_1701.usmap` reads the current 17.0.1 PAKs directly** — this is the path used all
session (BP Kismet bytecode, DataTables, level actors). There is no pre-decoded tree to maintain; the
stale 17.0.0 `zendecoded/` is superseded by on-demand cue4parse reads against the live PAKs.

## Net
pak exports (DataTables/MonsterInfoDb) refreshed with the 1701 usmap; zendecoded mirror is
not-applicable for 17.0.1 (inputs deleted + retoc/IoStore incompatible) and replaced in practice by
direct `cue4parse-export` reads. Client closed; disk ~26 GB after the obsolete 6.1 GB RAM dump was
removed.

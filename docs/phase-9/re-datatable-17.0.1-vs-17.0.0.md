# DataTable / derived-table diff — 17.0.1 vs 17.0.0 (2026-12-25)

Same-method diff (both cue4parse `uexport`): the 17.0.0 baseline is the repo snapshot
`data/builds/2026-12-17/data/database/` (`ro-import snapshot`, gamedb 2026-12-17 / uexport
2026-12-17-v7), diffed in place against the refreshed 17.0.1 extracts
(`data/database/pak_mmo_datatables.jsonl`, `monster-info.jsonl`) from the 2026-12-23 exe.
Keyed by DataTable `Rows` row-name (patch `_0_P` override = last-wins). No new export needed.

## Content/MMO DataTables (`pak_mmo_datatables.jsonl`) — 148 tables both sides, 0 added, 0 removed

Totals across the 148 common tables: **+7 rows, −0 rows, ~39 rows changed.** Only 4 tables changed:

| table | Δ | detail |
|---|---|---|
| **DT_ArmorGroupData** | +5 rows | new groups `1518301000, 1518302000, 1518303000, 1518304000, 1518305000` |
| **DT_QuestAssetDB** | +2 rows | `NewRow_797`, `NewRow_798` — the two HolyWeapons quests (Haddar/Haggard `Kesme/HolyWeaponsI`) added in 17.0.1 |
| **DT_MountInfoDB** | ~19 rows | only field `CharacterSocketData` (per-race mount attach/socket positions: AttackLocation / MountLocation / knee locations) — socket-position tweaks, no stat change; rows `800450010…800450250` |
| **DT_TeleportGateInfoDB** | ~20 rows | only field `Name` (gate display name) changed for 20 gates: TarronCamp, ArdenValley, NarunDungeons, DorionCastle, OrcCamp, DeathValley, DorionSwamp, ProteanKingdom, HumanCamp, DarkValleyWAR, HagardGates, LunaskarKingdom, … — consistent with the REMAKE map rename pass |

Every other MMO DataTable (incl. items, magic-related DTs, etc.) is **byte-identical** 17.0.0 → 17.0.1.

## Derived `monster-info.jsonl` — 1100 rows both sides, 0 added, 0 removed, 94 changed

Changed fields (field : #monsters): **`worldMapPlacements` 92**, `ai` 2, `worldMaps` 2,
`isTargetSelectDisabled` 1. The 94-monster delta is almost entirely **`worldMapPlacements`** (a
derived count of where each mob is placed across the world maps) — e.g. mob `40055` 14 → 7. That is
the REMAKE maps re-placing mobs, not a stat/catalog change. (`MonsterInfoDb` catalog stats themselves
did not change — only placement counts and a handful of `ai`/`worldMaps`/target flags.)

## DataAssets (`pak_data_assets`) — added/removed reliable; changed-set needs `ro-uexport`

Diffed the FishAsset + Exchanging + MineObjects DataAssets (cue4parse) vs the 2026-12-17 baseline:
- **FishSystem/FishAsset: +20, 0 removed, 0 changed** — the numbered enhanced rods
  `Enhanced_BigRodLevel3_1..10` and `Enhanced_MiddleRodLevel2_1..10` (the base `Enhanced_*` and the
  `Legendary_Fishing_RodLevel5_*` were already in 17.0.0; only the `_1..10` variants are new). Existing
  fish/rod DataAssets byte-identical.
- **Exchanging + MineObjects: +10, 0 removed** — 10 new level-2 gather objects (`domates2`, `havuc2`,
  `kabak2`, `limon2`, `BOS_ot2`, `sepet_2`, `kum33`, `copper2`, `tas52`, `tas62`).
- **Changed-set is NOT reliable from cue4parse:** it reported ~1560 `CraftingExchangeAsset` rows
  "changed", but a spot-check (`SteelAxe`) showed cue4parse **misreads** that class against the
  Ingame_17 usmap (field misalignment: most properties `None`, `MinCraftLevel` 8448, `SuccesTime`
  12.324463 — garbage), while the baseline (`ro-uexport`) reads it correctly. So the item/skill-DataAsset
  **changed** diff must be run with `ro-uexport` (same tool both sides); added/removed above are reliable.
- **Config DB tables** (ITEMBASE / ITEMEXT_* / drops / RATE_INFO_*): 17.0.0 baseline is a RAM dump
  (`dump_ram_*`), different method than my DB-PAK `sqlite-tables-game`; a clean value diff needs a
  17.0.1-vs-17.0.0 DB-PAK-decrypt pair.

## Fishing (cross-ref)
Fishing per-area drop counts changed only in Death Valley; classic Haddar/Hagard unchanged — full
detail + the deferred REMAKE `L_*New` extraction in `re-fish-drop-17.0.1-vs-17.0.0.md`.

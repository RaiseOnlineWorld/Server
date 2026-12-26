# Fishing drop counts — 17.0.1 client extract + diff vs 17.0.0 (2026-12-25)

Client data, not server config: each fishing area is a world-placed **`FishArea_C`** actor
(class `MMOFishingArea`) carrying four arrays **`Level1Drop..Level4Drop`** of
`FishDropSetting {FishInfo, DropCount}` (`FishInfo` = an `MMOFishEquip`/fish object ref;
`LevelNDrop` = the pool for rod tier N), plus `UseItem` and an `EquipItem` rod list.

**Method:** `cue4parse-export export <level-umap-regex>` on the 17.0.1 paks (2026-12-23 exe),
then `fish_extract.py` pulls every `FishArea_C`'s `UseItem` + `LevelNDrop` (FishInfo, DropCount).
Each 170–280 MB level export was parsed then deleted (shared disk). Method validated: it reproduces
the 17.0.0 Haddar/Hagard numbers (Shrimp 20, Skipjack 5, …) exactly, so the DeathValley delta below
is real.

## Levels & which the client loads

17.0.1 ships BOTH the classic levels and their REMAKE variants:

| zone | classic (0 WP cells) | REMAKE (WP) |
|---|---|---|
| Haddar (21) | `Maps/HaddarLighlands/L_HaddarLighlands` | `Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew` (540 cells) |
| Hagard (22) | `Maps/HagardCastle/L_HagardCastle` | `Maps/REMAKE/HaddarHagard/L_HagardCastleNew` (544 cells) |
| Death Valley | `Maps/DeathValley/L_IsleOfConquest_Revize` (446 cells, WP) | — (this IS the Revize/REMAKE level) |

Which one loads for zone 21/22 is the **server's** choice (the client ships both; see
`re-map-version-serving-gap.md`). The live/official server serves the **REMAKE** (`*New`) maps;
our emulator still serves the classic ones. **Both were extracted (2026-12-25): the REMAKE Haddar/Hagard
FishArea drop tables are byte-identical to the classic ones** — the REMAKE levels just have **2**
fishing areas each (`FishArea_0`, `FishArea_1`) instead of the classic **6**, with the same per-tier
drops. So zone 21/22 fishing drops are the same whichever map the server serves.

## Haddar classic — `L_HaddarLighlands`, 6 areas (FishArea2/3_13/4/5/6/_5), all identical

`UseItem=650004050`
- L1: HorseMackerel 8
- L2: Salmon 14, Perch 14, Bonito 14
- **L3: Shrimp 20, ClownFish 3, Flounder 3, Catfish 6, Skipjack 5, Carp 5, BluefinTuna 5**
- **L4: Squid 6, Cod 4, Stingray 4, Lobster 2**

## Hagard classic — `L_HagardCastle`, 6 areas, all identical — SAME table as Haddar classic

`UseItem=650004050`; L1–L4 byte-identical to Haddar classic above.

## REMAKE Haddar/Hagard — `L_HaddarLighlandsNew` / `L_HagardCastleNew` (the live zone 21/22 maps)

Each REMAKE level has **2** FishArea_C (`FishArea_0`, `FishArea_1`), `UseItem=650004050`, and the
drop tables are **byte-identical to the classic Haddar/Hagard** (Shrimp 20, Skipjack 5, Carp 5,
BluefinTuna 5; Squid 6, Cod 4, Stingray 4, Lobster 2; L1 HorseMackerel 8; L2 Salmon/Perch/Bonito 14).
Only the area **count** dropped 6 → 2; the per-catch drops are unchanged. Each actor verified with 2
internally-consistent occurrences (no extractor collapse).

## Death Valley — `L_IsleOfConquest_Revize`, 3 areas (FishArea5_9/6/7), all identical in 17.0.1

**Confirmed, not a collapse:** re-pulled 2026-12-25 with an occurrence-aware extractor — each of the
three actors has 2 internally-consistent occurrences (`distinct_drop_sets=1`), all three carrying the
identical table below. In 17.0.0 these areas were NOT identical (5_9 already had Shrimp 25; 6 and 7
had Shrimp 14 with Carp 7 / Squid 6 / Bonito 5 / Perch 5 / BluefinTuna 5 / Salmon 5 / LostPearl 5 /
Cod 3 …). **17.0.1 replaces the FishArea6 and FishArea7 tables with the FishArea5_9 table** (Shrimp
14→25, Carp 7→4, Squid 6→3, Salmon/Perch/Bonito 5→2, BluefinTuna 5→4, LostPearl 5→3, Cod 3→2, …),
and moves `MysticLeviathan` from L2 to L4. FishArea5_9 itself is unchanged.

`UseItem=650004160` (note: different UseItem from Haddar/Hagard)
- L1: HorseMackerel 4
- **L2: Salmon 2, Perch 2, Bonito 2, Shrimp 25, Carp 4, BluefinTuna 4, Herring 4, LostPearl 3, NapoleonFish 4, Rockfish 4, Squid 3, Cod 2, Stingray 2, Lobster 3**
- L3: (empty)
- L4: captainsredbox 3, MysticLeviathan 1, Mussels 10, Scallops 10

## Diff vs the 17.0.0 baseline

| area | species | 17.0.0 | 17.0.1 | Δ |
|---|---|---|---|---|
| Haddar/Hagard classic (6 areas) | Shrimp / Skipjack / Carp / BluefinTuna (L3) | 20 / 5 / 5 / 5 | 20 / 5 / 5 / 5 | **unchanged** |
| Haddar/Hagard classic (6 areas) | Squid / Cod / Stingray / Lobster (L4) | 6 / 4 / 4 / 2 | 6 / 4 / 4 / 2 | **unchanged** |
| Haddar/Hagard REMAKE `*New` (2 areas) | all tiers | — | == classic | **same values, 6→2 areas** |
| Death Valley FishArea5_9 | full pool | (= the 25-table) | (= the 25-table) | **unchanged** |
| Death Valley FishArea6 & FishArea7 | Shrimp (L2) | 14 | **25** | **CHANGED — 6/7 replaced by the 5_9 table** |

- **Classic + REMAKE Haddar/Hagard fishing drops did NOT change in 17.0.1**; classic and REMAKE carry
  the same values (REMAKE just has 2 areas, not 6).
- **Death Valley: FishArea6 & FishArea7 were re-pointed to the FishArea5_9 table** (Shrimp 14→25 plus
  the rest of the pool down-shifted). FishArea5_9 unchanged. **Confirmed** by re-pull, not an artifact.
- The official guide (Shrimp 12, Skipjack 4, Carp 4, BluefinTuna 3, Squid 4, Cod 2, Stingray 2,
  Lobster 1; DV Shrimp 15) matches **neither** the classic **nor** the REMAKE client tables — so the
  guide reflects a different balance/source, **not** this 17.0.1 client build.

## New in 17.0.1 — rod tiers on `EquipItem`

Every FishArea's `EquipItem` list now includes the 17.0.1-added rods:
`Enhanced_MiddleRodLevel2`, `Enhanced_BigRodLevel3`, `Enhanced_Unique_RodLevel4`, plus the
`Legendary_Fishing_RodLevel5_0..6` tier (alongside the existing Basic/Middle/Big/Unique L1–L4 rods).

## Status
All three levels + both REMAKE levels extracted and diffed (2026-12-25). DV 14→25 confirmed. Nothing
fishing-side is open. (DataAsset-side rod stats for the new `Enhanced_*`/`Legendary_*` rods are in
`pak_data_assets` — tracked in `re-datatable-17.0.1-vs-17.0.0.md`, not needed for the per-area drops.)

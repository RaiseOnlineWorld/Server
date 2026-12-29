# P9-078 / P9-087 / P9-008 — area-actor placements, CLOSED (asset, 2026-12-26)

All three rows settled from the repo's `data/builds/2026-12-23/data/levels/level-actors.jsonl` (the peer's
`ro-uexport` placed-actor export, one map per line, with full component transforms + spline curves). Table:
`docs/phase-9/p9-area-placements.csv` (616 rows = 203 area actors × their spline points).
Extractor: `scratchpad/scripts/extract_area_from_jsonl.py`.

## Correction — the spline points ARE serialized
An earlier note here said the area splines were "procedural / empty". That was a limitation of my own
bp-dump tool (it did not serialize `SplineComponent.SplineCurves` for these actors). The level-actors.jsonl
DOES carry the points: every one of the 203 area actors has a `SplineCurves.position.Points` list. So the
bounds are fully static: the actor's Root transform (location + rotation + scale) plus the spline's local
control points. World point = Root ∘ (scale · localPoint).

## P9-078 (SpecialSkillArea) — CLOSED
`BP_SpecialSkillArea` exists in exactly one map, **L_CastleDefenceWar** (`BP_SpecialSkillArea_C_1`):
loc (-21170, 17530, 2120), rot 0, scale (500, 517.4, 100); a 2-point spline (0,0,0)→(100,0,0) → a straight
swept box ≈ 500×517 wide. `AreaName` "Castle Defense War Skill Blocked Area"; `BlockedSkillList` Rogue
[30326358, 30325374, 30160094, 30160694] + Mage [30320522, 30154858, 30320529, 30154865]. (G-P3-34 closed.)

## P9-008 (QuestAreaRegion) — CLOSED (all 5 maps)
One region per map, in the CSV:
- L_65LVLMap `QuestAreaRegion_5` — loc (2012, -6823, 78.2), 4-pt spline spanning X -34222 … +33917 (a long
  path region).
- L_DeathValleyClassic `QuestAreaRegion_5` — same shape/loc as 65LVLMap (4-pt, X -34222 … +33917).
- L_IsleOfConquest_Revize `QuestAreaRegion_0` — loc (100664, 87906, -15400), 6-pt spline (X -31811 … +33917).
- L_CastleDefenceWar `QuestAreaRegion_C_0` — loc (-12222, 24259, 1622), scale (300,300,200), 2-pt.
- L_Narungard `QuestAreaRegion_C_2` — loc (-12222, 24259, 1622), scale (300,300,200), 2-pt (same as CDW).

## P9-087 (FishArea) — CLOSED (197 areas across 12 maps)
Every placed `FishArea_C` is in the CSV with its Root transform + 2-point spline. Counts per map:
L_ProteanKingdom 39, L_LunaskarKingdomNew 38, L_DeathValleyClassic 29, L_65LVLMap 23, L_ProteanKingdomNew
21, L_LunaskarKingdom 19, L_Dorion 9, L_HaddarLighlands 6, L_HagardCastle 6, L_IsleOfConquest_Revize 3,
L_HaddarLighlandsNew 2, L_HagardCastleNew 2. (Peer's "(New)" suffix = the `…New` map variants.) Each FishArea
is a 2-point spline (the cast direction) swept into the `FishAreaSplineBox` unit cube and scaled by the Root
`RelativeScale3D` — e.g. Dorion `FishArea30` scale (0.18, 9.54, 20.1), a long thin water strip. The jsonl
also carries each FishArea's content props (AreaTypeIdentity, SegmentLength, MaxPlayerPosses, Level1-6_Fish /
Level1-6Drop tables, EquipItem/UseItem) for Phase 9 if the fishing catch tables are wanted — not part of the
bounds question, but available in the same source and **now emitted** to `docs/phase-9/p9-fish-area-content.csv`
(198 rows: area_type, segment_length, max_players, bait use-item, rod list, and Level1-6 drop tables as
`FishName:DropCount|…`).

All three rows now have importable bounds in the CSV; no live client, Ghidra, or recording needed.

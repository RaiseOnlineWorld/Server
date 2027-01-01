# P9-574 (mage Spray ultimates — hit shape) + P9-575 (Toxic Dagger BuffType 45)

Build 3794. Resolved **offline** from the game item/skill DB (`MAGIC`, `MAGIC_TYPE3`, `MAGIC_TYPE4`,
`MAGIC_TRIGGER`) and the skill Blueprints (CUE4Parse).

## P9-574 — Ice / Scorching / Lightning Spray hit shape

Skill IDs: Ice Spray (30154891, 30320171), Scorching Spray (30162734, 30320206), Lightning Spray
(30154857, 30320521).

**What the data carries.** The geometry lives in `MAGIC_TYPE3` (the sprays are `MAGIC.Type1=3`).
All six rows are identical in shape terms:

| field | value | meaning |
|---|---|---|
| `MAGIC_TYPE3.Radius` | **1200** | the AoE size = **12 m** (1200 cm) — matches the server's current 12 m |
| `MAGIC_TYPE3.DirectType` | 1 | NOT a shape selector (1 is shared with ordinary projectiles e.g. Fire Ball, and with the point-circle meteors) |
| `MAGIC_TYPE3.Angle` | 0 | `Angle` is a 0/1 flag across the whole table (only 27 rows are 1), **not** a cone angle in degrees; 0 here |
| `MAGIC.Etc` | **102** | **spray-exclusive flag** (see below) |
| `MAGIC.Range` | 25 | cast range |
| `MAGIC_TYPE4` | BuffType 40 (Ice→slow) / 47 (Lightning), Radius 1000, Dur 3–20 | the secondary debuff applied in the area |

**There is no cone-angle / box-width / triangle / wave-count / interval field in any data table**
(`MAGIC`, `MAGIC_TYPE3`, `MAGIC_TYPE4`, `MAGIC_TRIGGER` — the sprays have no `MAGIC_TRIGGER` row).
So the "waves in a chosen direction" is **not** expressed as numeric shape params in game data.

**The one decisive signal: `MAGIC.Etc = 102` is exclusive to the six spray rows.** Every other
Radius=1200 mage AoE — Ice Blast, Ice Meteors, Hellfire, Sun Blast, Flame Meteor, Static Cloud,
Stormbringer, Lightning Meteor — has `Etc = 0`. So `Etc=102` is the flag that distinguishes the
directional **spray** behaviour from a plain point-centred 12 m circle. (Confirmed: a scan of
`MAGIC.jsonl` returns exactly the 6 spray rows for `Etc==102`, nothing else.)

**Conclusion / server guidance.** The hit *size* is data-driven (`Radius=1200` = 12 m); the hit
*shape* is **not** a data field — it is selected by `Etc=102` and realised in the skill's native
handler + the directional `TargetEffect` particle (565656 Scorching / 565657 Ice / 565658 Lightning).
The `BP_SpecialSkillArea` actor is a spline level-trigger, not the spray hit volume, so no client BP
carries the dimensions. Actionable: the server should branch on `Etc == 102` to apply the spray as a
**directional swept area from the caster toward the aim** (reach ≈ Radius 1200 / 12 m), distinct from
the `Etc=0`, Radius-1200 meteors/blasts which are the plain 12 m circle at the clicked point. The
exact swept width and any multi-wave count/interval are **not in the client data**; quantifying them
needs the native spray handler (Ghidra / live reflection) — flagged as the residual.

## P9-575 — Toxic Dagger (BuffType 45): dagger defence only

Skill IDs 30160043, 30161027, 30325707, 30326307 — all identical.

- **`MAGIC.Description` (the shipped in-game tooltip text):**
  *"Inflict %100 poison damage and decreases %10 anti **dagger** def for 10 sec"* — it names **dagger
  defence only**, with no mention of bow.
- **`MAGIC_TYPE4`:** `BuffType = 45`, `Duration = 10`, **`SpecialAmount = 10`** (the 10% reduction),
  `Radius = 1`. Every other amount column (`SpecialWarriorAmount`, `SpecialRogueAmount`, …, and the
  per-class/per-stat fields) is 0 — there is a **single** reduction amount, not a dagger+bow pair.

**Answer: Rise applies Toxic Dagger (BuffType 45) to the target's dagger defence only — not dagger
and bow.** Both the authoritative DB tooltip ("anti dagger def") and the single `SpecialAmount=10`
field (no second amount for a bow defence) say dagger-only. The dagger+bow behaviour is HDKO's, not
Rise's. The client's BuffType-45 handling carries one `SpecialAmount` (−10% for 10 s); there is no
data path by which it also reduces bow defence.

## Status

- P9-574: size is `Radius=1200` (12 m); **no cone/box/wave numeric field exists**; `Etc=102` is the
  spray-exclusive shape selector (vs `Etc=0` circle AoEs); concrete swept dimensions are native —
  **done** (data-exhausted; width/wave residual is native-only).
- P9-575: BuffType 45 = **dagger defence only** (−10% / 10 s, `SpecialAmount=10`), per the shipped
  tooltip and the single reduction field — **done**.

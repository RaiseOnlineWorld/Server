# PROVOKE — MAGIC_TYPE18 action 254: a taunt, unassigned in the data (2026-12-27)

**Question (peer):** three new `MAGIC_TYPE18` rows `Provoke` (iNum 30318808–30318810, skillType 254) name
no user in any table, and action 254 isn't in our kinds. Who casts them, and what does type-18 action 254
do in the client? Done offline from `data/builds/2026-12-23` RAM tables (`MAGIC`, `MAGIC_TYPE18`). Skill
ids/names are game data; no player data, no addresses.

## The rows
`MAGIC` master (all three named **"Provoke"**, 3 tiers):
`{iNum 30318808/809/810, MagicIcon 208903/902/901, EnName/KrName/Description "Provoke", TargetEffect
28903/902/901, Moral 26, SkillLevel 0, Skill 0, Msp 0, HP 0, mStamina 0, ItemGroup 9, UseItem 0,
CastTime 15, ReCastTime 25, SuccessRate 100, Type1 18, Type2 0, Range 5}`.
`MAGIC_TYPE18`: `{iNum …, skillID 208903/902/901, skillType 254, lifreTime 0, radious 0}`.

## What action 254 is
- **`skillType 254` is unique to these 3 Provoke rows.** `MAGIC_TYPE18` skillType distribution:
  `1:33, 2:44, 3:39, 4:100, 5:4, 10:1, 254:3, 255:2`. The normal TYPE18 actions are 1–5/10 (area/aura/
  trail/circle/portal/pet effects — e.g. "Freezing Aura", "Healing Circle", "Fire Trail", "Teleporting
  Portal", "Otto" pet — all with lifreTime+radious). The high sentinels are new:
  - **254 = "Provoke"** (this skill) — a **taunt**.
  - **255 = "Mark the Weakling"** (iNum 30161359/30326639, Moral 1). A threat/debuff mark.
  So 254/255 are a new **threat-manipulation** class of TYPE18 action (force-aggro / mark), distinct from
  the area-effect actions 1–10. Provoke's `lifreTime 0, radious 0` confirms it is **not** an area/duration
  effect — it's an instantaneous single-target (Range 5) action.
- This pairs with the 17.0.1 aggro change (`[[re-aggro-77-monsters-idle-withindistance-removed]]`): 77
  monsters were made passive, and a Provoke/taunt is exactly the on-demand threat tool that fits mobs no
  longer attacking on sight. `Moral 26` is a **dedicated discipline used only by Provoke** (no other skill
  has Moral 26).

## Who casts them — nobody, in the shipped data
**No table assigns these skills.** Searched every 12-23 table (RAM DataTables + DB) for the skill ids
(30318808–810), the art ids (208901–903) and the effect ids (28901–3): **zero references outside `MAGIC`
/ `MAGIC_TYPE18`.** `ItemGroup 9` is not a caster hint — it is a generic bucket of 1510 skills (potions,
Sprint, Teleport, Otto…). So the caster is **not statically wired** in the client dump. Options:
- a **new player skill** (a tank/taunt) added in 17.0.1 but **not yet placed in any class skill tree**
  (work-in-progress / upcoming), or
- **granted at runtime** (server-assigned, or a buff/item that confers it dynamically).
The no-cost (Msp/HP/stamina 0), no-requirement (SkillLevel/Skill 0), 100%-success, 3-tier, dedicated-Moral
shape is consistent with either an upcoming player taunt or a server/boss-granted skill.

## What the client does with it
The threat/force-aggro mechanic (making the target attack the caster) is **server-authoritative** —
consistent with combat being server-computed (`[[combat-formulas-re]]`) and aggro living in the shared
monster config. Client-side, the row drives only presentation: the cast (CastTime 15) and the
`TargetEffect` (28901–3) on the target; `lifreTime 0, radious 0` means no client area/duration behavior.
Because `skillType 254` is outside the normal TYPE18 set (1–10), the client's TYPE18 skill-effect
dispatcher either has a dedicated 254 branch or no-ops it visually — pinning the exact branch needs the
client skill dispatcher (Ghidra/BP) and is queued (`[[re-live-reflection-worklist]]`); it does not change
that the taunt effect itself is server-side.

## Summary for the kinds table
Add TYPE18 action **254 = Provoke (taunt / force-aggro, threat-manipulation, instantaneous single-target)**
and **255 = Mark the Weakling (threat mark)** to the kinds. Caster = unassigned in 12-23 data (flag to the
user: a WIP/server-granted taunt, likely tied to the passive-monster aggro change).

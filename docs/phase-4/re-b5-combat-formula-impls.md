# B5 combat formula impls (static decompile, 2026-12-23)

Decompiled off the live-harvested code_addrs (re-native-code-addrs-20261223.md). Each reflected
fn is an exec thunk that direct-calls the real impl; the impls below are on the server-side
combat path in `MMO_Native_Player`. `param_1` = attacker/self, `param_3` = target.

## GetMagicDamage → `FUN_14581c7b0` (skill/magic damage)  [verified mechanism]
Core resistance mitigation of a hit `iVar13` (the skill's per-element damage from MAGIC_TYPE1):
```
dmg = (hit * 230) / (resist + 250)          // 0xE6=230, 0xFA=250
dmg = dmg * 1.15                            // 1.1500001
final += attackerLevelByte(+0x1061) * dmg * 0.0333   // per-level scale
```
* **vs players the resist is capped at 200**: `if (param_3[0x1e2]==0 && resist>200) resist=200`
  — `param_3[0x1e2]==0` means the target is a player. This is B5's "halving/cap against
  players": not a flat halve but a **resistance cap of 200** feeding the mitigation formula.
* `resist` = `iVar9` = sum of the target's per-element resistance (bytes @ param_3+0x2c11..0x2c1c,
  ints @ +0x132c/+0x133c, element stats param_3[0x265]/[0x266]) + `param_3+0x1552`.
* Iterates the element set `{0x06,0x08,0x22,0x15}` × 9 slots. Two modes gated by global
  `_DAT_14c0b73f8` (==1 new scaling, ==0 old short-based scaling with a `/200` reduction).
* **Item DRAIN chances** (cases 5/6/7 — HP leech / MP leech / MP burn, NOT slow/stun/pin):
  a per-slot chance table at `*(param_1+0x1110)` (stride 0x2c) rolled against an LCG RNG
  `x = x*0xBB38435 + 0x3619636B; r = ((float)(x>>9 | 0x3f800000) - 1.0) * 10001` (0..10000);
  a table value of 10000 = guaranteed. **Corrected offset→out-param mapping** (re-read of the
  cases; my first pass swapped the last two — the peer's older-build port is right):
  * chance `+0x00` → `param_5` = **HP leech**
  * chance `+0x04` → `param_6` = **MP leech**
  * chance `+0x08` → `param_7` = **MP burn**
  i.e. sequential +0/+4/+8 → param_5/param_6/param_7, the per-element hit `iVar13` accumulating
  into each when its roll passes. These are the **item/set drain** chances (/10000 basis
  points). **B5's slow/stun/pin proc chance is a SEPARATE, still-open question** — not this
  table; it is applied on the debuff path (MAGIC.SuccessRate and/or the ExecType3/4 buff apply
  into the +0x161a slot array), to be confirmed.
* Tail: `FUN_145856f00(self,target,1,critFlag)` then (if target is player, `param_3[0x1e2]==0`)
  `FUN_145857800(target,self,2,critFlag)` — the **order** is self-side (1) then target-side (2);
  `critFlag` comes from `param_4` only when global `DAT_14c0b76dd != 0`.

## GetACDamage → `FUN_145816dd0` (basic-attack / AC damage bonus)  [captured]
Applies per-element/class **damage bonuses** to the base `param_2`, iterating type set
`{0x06,0x08}`. A `switch((status/10))` (1..5, 7-8, 0x0e, 0x12) adds a percentage of the base
from the attacker's element/class-damage stats (param_3 offsets 0x268-0x273 and 0x1344-0x1394),
using the `*(-0x51eb851f) >> …` = divide-by-100/1000 fixed-point idiom. Two branches: the main
one when `param_1+0xf10`/`+0x150c` flags are clear, and a smaller one gated by `DAT_14c0b75c1`.
Full per-case interpretation pending, but the shape is: `final = base + Σ (classElemBonus% ×
base)`.

## getFinalEarnExpByCrafting → `FUN_14585e290` (C7 craft XP)  [verified formula]
```
final = base
      + serverBonus%        (hash lookup on byte @param_1+0x107e → entry+0x5c ushort %)
      + premiumBonus        (FUN_14585c730(self,7,0x19,base,1))
      + (skillBonus@+0x12ba - 100)%   // ushort; >100 means a bonus
      + runeBonus@+0xb8c %            // int; >0
      + clanBuildingBonus@+0x3b4 %    // via FUN_1427de690(self)->+0x1b0 ... +0x3b4
```
All percentages use the 64-bit `/100` idiom (`SEXT816 * -0x5c28f5c28f5c28f5 … >>6`). The out
params report each component (server/premium/skill/rune/clan) — the same 5-bonus breakdown the
reflection signature named (stcPremiumPercent/stcExternalBonus/stcSkillBonus/stcServerBonus/
stcRuneBonus).

**Craft-XP skill field — CONFIRMED build-17 offset (peer follow-up):** the body reads
`uVar1 = *(ushort*)(param_1 + 0x12BA); if (100 < uVar1) bonus += (uVar1-100)% × base`. So in
build 17 the craft-XP skill-bonus % lives at **+0x12BA** (old build +0x12AA; shifted +0x10).
It is a ushort where 100 = no bonus. The **writers of +0x12BA and +0x3B4 (clan-building %) are
not yet located** — they need a write-xref on `MMO_Native_Player+0x12BA` and on the
clan-building object (`FUN_1427de690(self)->+0x1b0 … +0x3B4`). Queued after the current block
(write-xref requires the analysis to finish defining the setters).

## Still open (deeper / vtable)
* `CanAttack` (SK-3 blind K281) is virtual → needs the MMO_Native_Player vtable (+0xFF0);
  game closed this session, so a Ghidra vtable trace is required. The blind debuff's measurable
  stats are already in re-b5-sk-combat-static-data.md (MAGIC_TYPE4 BuffType 20).
* Full per-offset naming of the resistance/element stat block and the FUN_145856f00/145857800
  application bodies (the exact self-vs-target split).

Evidence: Ghidra decompiles at FUN_14581c7b0 / FUN_145816dd0 / FUN_14585e290 (addresses from the
live code_addr harvest). RVAs/constants are game data; no network addresses / player data / keys.

# Phase-9 P9-048 + P9-030 — damage bodies (MonsterDefBonusPercent, class/element) (2026-12-24)

Focused decompiles of the two damage impls (live code addrs; the local 2026-11-24 Ghidra image maps them
coherently). `param_1` = attacker/self, `param_2` = base damage, `param_3` = target. No player data.

## P9-048 — `MonsterDefBonusPercent` is a `ClanBuffBonuses` field; it enters via the resist, not a direct read
`MonsterDefBonusPercent` is a member of the SDK struct **`ClanBuffBonuses`** (offset 0x34, `int32` percent),
paired with **`MonsterDefBonusValue`** (0x30, flat) — i.e. it is a **clan-buff** bonus to **defense vs
monsters** (same struct as P9-047's `LastUpdateTime`/`NextUpdateTime`; the struct holds every clan-buff pair:
XP, Gold, PhysicalDef, Resist, BattlePoint, MonsterAP, MonsterDef, DEX, STR, MP, MaxMana, MaxHP, …).

It does **not** appear as a direct field-read inside the damage function. The magic-damage body
`GetMagicDamage` (FUN_14581c7b0) reads the **target's per-element resist**:
```
resist = (resistByte[elem] + elementStat[elem]) * pctMultiplier[elem]/100   // per element
resist += *(u8*)(param_3 + 0x1552)                                          // flat resist addend
if (target is a player: (char)param_3[0x1e2] == 0  &&  resist > 200) resist = 200   // player-only cap
dmg = (hit * 230) / (resist + 250);  dmg *= 1.15;  final += attackerLevel(+0x1061)*dmg*0.0333
```
⇒ `MonsterDefBonusPercent` (and `MonsterDefBonusValue`) are **recalc'd into the player's monster-facing
defense/resist** by the clan-buff/gear recalc (the same keep-then-consume pattern as P9-072's GearBonuses);
the damage body then consumes the resulting resist via the `+0x1552` flat addend + the element-resist stats.
So "where it enters the damage body" = **into the target's resist value `iVar9`** (the `+0x1552` addend and
the per-element resist that feed `dmg=(hit*230)/(resist+250)`), applied only when a monster is the attacker
(the clan buff is a def-vs-monster bonus). Monsters as targets have **no 200 resist cap** (cap is
player-only, `param_3[0x1e2]==0`); that is the "vs monster" asymmetry in the body.

## P9-030 — the class/element damage questions (both bodies)
- **`GetMagicDamage`** (FUN_14581c7b0): iterates the element set `{0x06,0x08,0x22,0x15}` × up to 9 slots; two
  global modes (`_DAT_14c0b73f8`: 1 = new int scaling, 0 = old short scaling with a `/200` reduction). Per
  element it mitigates `hit` by the target resist (above). Cases 5/6/7 are the **item DRAIN procs** (HP leech
  → `param_5`, MP burn → `param_7`, MP leech → `param_6`) rolled against a per-slot chance table at
  `*(param_1+0x1110)` (stride 0x2c) with the LCG RNG `x=x*0xBB38435+0x3619636B`, 10000 = guaranteed. Tail:
  `FUN_145856f00(self,target,1,crit)` then, if the target is a player, `FUN_145857800(target,self,2,crit)`.
- **`GetACDamage`** (FUN_145816dd0): applies the attacker's class/element **damage bonus** to `param_2`,
  iterating `{0x06,0x08}`, via a `switch((status/10))` (cases 1,2,3,4/0x12,5,7-8,0xe) that adds a % of the
  base from the stat block at `param_3+0x268..0x273` (element) and `param_3+0x1344..0x1394` (class), using the
  `×(-0x51eb851f)>>…` = divide-by-100 idiom. Two branches on the target flag `param_3[0x1e2]`: the
  **player** branch doubles the bonus (`×2`); the **monster** branch (gated by global `DAT_14c0b75c1`) applies
  it single, element-by-element. So the "16 + 11 class questions" reduce to: the element/class damage bonus is
  `base + Σ(classElemStat% × base)` with the status→stat-case map above, doubled vs players and single vs
  monsters; the proc/drain chances are the `+0x1110` table (basis-points /10000).
⇒ P9-030: the class/element damage mechanism is decoded in both bodies (the per-case stat offsets + the
player-×2 / monster-×1 branch + the drain table). The remaining per-case *semantic naming* of every stat
offset is the SDK stat-block mapping (MMO_Native_Player element/class stat fields), not a new function.

---
Rows ticked: P9-048 (MonsterDefBonusPercent = ClanBuffBonuses@0x34, enters via resist recalc), P9-030 (class/
element damage mechanism from GetMagicDamage/GetACDamage). Evidence: Ghidra decompiles FUN_14581c7b0 /
FUN_145816dd0 + SDK `ClanBuffBonuses`. Binary offsets/constants are game data; no player data, no network
addresses, no keys.

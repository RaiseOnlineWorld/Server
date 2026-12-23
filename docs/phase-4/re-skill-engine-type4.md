# Skill engine + ExecType4Buff (static, 2026-12-23)

Ghidra functions renamed `RO_*` this pass (skill engine + combat + crafting impls): see the
address list at the end. Per-type analysis, priority order from the skill-coverage audit.

## Skill engine core — `RO_SkillEngine_ExecuteSkill_impl` (FUN_145815f80)  [verified]
`ExecuteSkill(self, skillId, bNotify, target, &loc)`:
1. Gate: self not dead/invalid (`*self+0x10b0`), not GM (`self+0xdb5`), global disables
   (DAT_14c66183c / DAT_14c23214a / DAT_14c232144 all 0), target valid.
2. Look up the skill row: `row = table@0x14c553b80 + (skillId & 0xff)*0x50` then resolve by id
   — a **256-bucket skill table, stride 0x50** (the live MAGIC row mirror).
3. If `row+0x54 == 1` the skill is **location-targeted**: it fills `&loc` from the caster
   transform (`self+0x1b8 → +0x210/+0x218/+0x220`).
4. If `bNotify`, broadcast the cast effect (`FUN_1458301b0(self, …, 0x12, 6)` — an effect/anim
   multicast, opcode-ish 0x12/6).
5. **Dual dispatch** — reads **two type slots** and runs each through a 1..5 switch:
   * `row+0x80` = **Type1**, `row+0x84` = **Type2** (the MAGIC.Type1/Type2 columns).
   * 1 → `RO_ExecType1Skill_impl` (FUN_145814e90, direct damage)
   * 2 → `RO_ExecType2Skill_impl` (FUN_1458150b0)
   * 3 → `RO_ExecType3Buff_impl` (FUN_1458152d0, takes &loc — location buff/DoT)
   * 4 → `RO_ExecType4Buff_impl` (FUN_145815650, stat buff/debuff)
   * 5 → `RO_ExecType5Buff_impl` (FUN_145815950, takes &loc — resurrection)
   Type1 runs first, then Type2 (sequential; Type2 uses the same resolved row/target). A row
   with both applies both effects on one cast.
6. Finalize/replicate via the server-object call (`_DAT_14c65dd68+0x248`). Returns 1 on apply.
**No SuccessRate / chance roll here** — so slow/stun/pin chance is NOT at the engine level.

## ExecType4Buff — `RO_ExecType4Buff_impl` (FUN_145815650)  [verified structure]
`ExecType4Buff(self, skillId, target)`:
* Same gates as the engine. Two paths: a **deferred/authority path** (builds a delegate and
  calls `FUN_145739260(ctx, delegate, skillId, target)` — queue the apply on the right context)
  and a **direct path**.
* Direct: `skillData = func@14581d070(skillId)`, `type4row = func@145717aa0(skillId)`, builds a
  buff context, then branches on the **skill category byte `skillData+0x54`**:
  * cases {10,11,12,13, 0x21,0x22,0x23,0x24,0x25} → **transform/location-affecting debuff**
    (stun / sleep / root / knockback): captures the target's transform block (+0x210..+0x220)
    and marks `uStack_114 = -1`.
  * default → plain stat buff/debuff, `uStack_114 = 1`.
* Applies via the buff-context helper (`func@1412b84b0`) which writes into the active-buff slot
  array. **No chance roll in this function.**

### The active-buff slot array (from RO_ExecuteCurse_impl)  [verified]
`self + 0x161a`, **10 slots × 0x40**: byte flag at slot−? (0=empty), **`+0xe` short = remaining
time (<0 = expired)**, **`+0x32` = buff id**, timer handle at +0x26. Duration comes from
**MAGIC_TYPE4.Duration** (DB). The expire tick (RO_ExecuteCurse_impl mode 1) walks all 10 and
removes `remaining<0`. (Stacking/replace-vs-refresh happens in the apply helper — see open.)

## Blind gate (K281/K282)  [located, body pending]
The "a blinded unit cannot cast a skill / cannot basic-attack" gate is **`CanAttack`**
(thunk 0x14555EE00 → **virtual** `vtable+0xFF0`). It's a C++ virtual, so the body needs the
MMO_Native_Player vtable (no live pawn resolvable this session → Ghidra vtable trace). The blind
DEBUFF stats are already in re-b5-sk-combat-static-data.md (MAGIC_TYPE4 BuffType 20: 2s, AoE,
AvoidRate 50).

## ExecType1Skill — `RO_ExecType1Skill_impl` (FUN_145814e90)  [verified structure]
Identical shape to ExecType4: same gates, a deferred/authority path (`FUN_145738e20`), and a
direct path that fetches `skillData = func@14581d070(skillId)` + the **TYPE1 row**
`func@14581c5f0(skillId)`, builds the same buff/effect context, then calls the common apply
helper `func@1412b84b0`. So **ExecType1/3/4/5 all converge on one apply helper**
(`func@1412b84b0`), differing only in the per-type row fetch and the category handling.

## ExecType2 / ExecType3 / ExecType5 — confirmed same pattern  [verified]
All three decompiled and match ExecType1/4 exactly: same gate block, a **deferred/authority
path** that queues on the server-object context, and a **direct path** that fetches the skill
data + its per-type row, builds the context, and calls the common apply helper `func@1412b84b0`.
* `RO_ExecType2Skill_impl` (FUN_1458150b0): row-fetch `func@145717a00`; deferred `FUN_145738f80`.
* `RO_ExecType3Buff_impl` (FUN_1458152d0): row-fetch `func@1456a7800`; takes `&loc` + a
  use-location bool; **has the same transform-debuff category switch** (skillData+0x54 cases
  10-13/0x21-0x25) as ExecType4 → TYPE3 is a location/area buff-or-DoT that can be a
  stun/root/knockback; deferred `FUN_1457390e0`.
* `RO_ExecType5Buff_impl` (FUN_145815950): row-fetch `func@14581c680`; takes `&loc`
  (resurrection point); deferred `FUN_1457393c0`.
Per-type row-fetch map: T1 `func@14581c5f0`, T2 `func@145717a00`, T3 `func@1456a7800`,
T4 `func@145717aa0`, T5 `func@14581c680` (all keyed by skillId; skillData via `func@14581d070`).

## ⚠️ The common apply helper is a client-side stub / unresolved
`func@1412b84b0` disassembles to **`XOR AL,AL ; RET`** (returns false) followed by INT3 padding
— a no-op stub in this **client** build. Two readings: (a) the authoritative effect/buff apply
and the slow/stun/pin CHANCE roll are **server-side** and compiled out of the client (the client
ExecType bodies do the gating, the location capture, the cast broadcast, and the active-buff
slot bookkeeping, but not the authoritative apply); or (b) the decompiler mis-resolved this
indirect call under the still-incomplete analysis. Either way the apply/chance body is NOT
readable from these addresses in the current client image. What IS real and decompiled in the
client: the damage calculators `RO_GetMagicDamage_impl` (resist mitigation + item-drain procs),
`RO_GetACDamage_impl`, `RO_CritMultiplierByGearScore`, and the crafting formulas — those are
genuine client math, not stubs.

**Implication for the server port:** the client confirms the dispatch/category/slot-array
contract (above); the per-type APPLY numbers (how MAGIC_TYPE1 AddDamage/ComboDamage and
MAGIC_TYPE4 stat deltas turn into the final effect, the stun/slow/pin success %) are
server-authored — take them from the DB tables (MAGIC/MAGIC_TYPE1/4, SuccessRate) + the
observed wire, not from a client apply body that isn't there.

## Open (continuing)
* **slow/stun/pin CHANCE source**: not in ExecType4 nor the engine → it is at the **cast path**
  (`OnSocketReceivePlayerAttack` / the skill request handler) or the apply helper; likely
  `MAGIC.SuccessRate` as a percent. To confirm next.
* The apply helper `func@1412b84b0` (slot write, stacking rule) — its exact body is not cleanly
  defined yet (analysis still running; the address didn't resolve to a clean function start).
* The 35 missing BuffTypes (5, 215 Confuse, 220 Warrior's Surge, 233, 236-251 procs, profession
  182-206/209/225): they are MAGIC_TYPE4 rows applied by this same path; values in the DB.

## Ghidra renames applied this pass
RO_SkillEngine_ExecuteSkill_impl 145815f80, RO_ExecType1Skill_impl 145814e90,
RO_ExecType2Skill_impl 1458150b0, RO_ExecType3Buff_impl 1458152d0, RO_ExecType4Buff_impl
145815650, RO_ExecType5Buff_impl 145815950, RO_GetMagicDamage_impl 14581c7b0,
RO_GetACDamage_impl 145816dd0, RO_getFinalEarnExpByCrafting_impl 14585e290,
RO_CritMultiplierByGearScore 1457d9d60, RO_ExecuteCurse_impl 145815bc0,
RO_ExecuteItemSkillTrigger_impl 145815e10.

Evidence: Ghidra decompiles at the listed RO_* addresses. RVAs/offsets are game data; no network
addresses / player data / keys.

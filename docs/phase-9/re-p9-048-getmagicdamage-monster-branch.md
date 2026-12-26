# Ghidra 3b / P9-048 — attack-damage apply + the monster branch (2026-12-23 build) (2026-12-26)

Re-located in the current Ghidra program `RiseOnline-Win64-Shipping-2026-12-23_notrunnable.exe`
(image base 0x140000000). All addresses are image-relative.

## Re-location (the 2026-12-17 combat addresses do NOT carry over)
The phase-3 formulas doc's addresses are from an earlier build; they are shifted here (e.g. the old
`RecalcDerivedStats_body @0x1457C1070` is an unrelated refcount cleanup in this build). Re-anchor on a
**build-stable constant sequence** instead: the combat tuning block holds the f32 spread factors 0.2 then
0.15 adjacently (`CD CC 4C 3E 9A 99 19 3E`). That byte pattern occurs once, at **0x14c0d3b88** (old
0x14BEEB5A4 → data shift ≈ +0x1E85E4). Its three READ xrefs are all in one function, **0x14584b740**
(renamed `MMONativePlayer_AttackDamageApply_2026_12_23`) — the attack-damage-apply routine
(attacker = param_1, target = param_2, optional skill = param_3).

## Formula confirmed
Core damage is `(iVar18 * 2) / (iVar6 + 0xf0)` = **(atk × 2) / (def + 240)** (two sites), matching the
prior RE. Class category is `catTable[(u8)classId % 100]` with `classId` at `self+0x12A6` and the table
relocated to `&UNK_149ff5547` (old 0x149E9AE27).

## The monster branch (P9-048): `if ((char)param_2[0x1e2] != 0)`
`param_2[0x1e2]` (byte at target+0xF10) is zero for a player target (the big class-category/spread path)
and **non-zero for a non-player target → the monster/NPC branch**:
1. target defence = `(def × target[+0x152C]) / 100 + target[+0x2A2]`.
2. attacker AP = `(u8 self[+0x1518]) × (i32 self[+0x1514])`.
3. **target-type switch on `target[+0xF24]`**: kinds **197–202 (0xC5–0xCA) break → no damage** (those
   special NPC types are exempt); any other kind falls to `default`.
4. default: if `kind ∈ [10, 250)`, apply the **per-target-type attack bonus %** = byte table at
   `self+0x2A8A` indexed by the kind: `AP = ((table[kind] + 100) × AP)/100`.
5. **monster bonus**: if the target is flagged special (`(u8)(cVar3-1) < 2` and `target[+0x1E5] == 0xFF`)
   use **"Attack Special Monster Bonus"** `self+0x2B87`; else **"Attack All Monster Bonus"** `self+0x2B86`
   (plus a rune/proc add via `FUN_14586d7a0(self, …, 0x1E, dmg)`).
6. final pre-mitigation = `((self[+0x1F34] + 100) × dmg)/100 + self[+0x1F30]`, then the core
   `(dmg × 2)/(def + 240)` at `LAB_14584bce0`.

(These are the relocations of the doc's "+0x29B2+t attack-bonus-by-target-type" table and the
`BONUS_MAXLIMIT` 43/44 "Attack All/Special Monster Bonus" fields; offsets shifted to +0x2A8A / +0x2B86 /
+0x2B87 in this build.)

## Status
P9-048 resolved for 2026-12-23: the monster branch is the `target+0xF10 != 0` path of
`MMONativePlayer_AttackDamageApply` (0x14584b740); exempt NPC kinds 197–202; all/special-monster bonus
at self+0x2B86/+0x2B87; same `(atk×2)/(def+240)` core. The re-anchor method (constant sequence → xref)
is how the rest of Ghidra 3b (P9-083 type-4 buff writers, P9-114 GetLifetimeReplicatedProps) will be
re-located. GetACDamage (weapon Kind/10 mitigation) is a sibling dispatch reached from the same cluster.

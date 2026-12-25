# Phase-9 P9-083 (buff-held damage writers) + 0x31 receiver registry — final (2026-12-24)

## P9-083 (G-P3-75) — the writers of +0x14D4 / +0x14D8 / +0x14E4 and their messages [ANSWERED — in phase-3 RE]
The semantics, the readers, the writers and the messages of these three pawn offsets were already reverse
engineered and committed in the phase-3 combat RE (`docs/phase-3/formulas-attack-defence.md`,
`formulas-skill-damage.md`, `blockers.md`). Consolidated here so P9-083 is ticked:

| offset | type | meaning | writer | message |
|---|---|---|---|---|
| **+0x14D4** | i32 | refusal flag: on the **target** `∈{1,3}` → the hit is refused (defensive skill); on the **attacker** `∈{2,3}` → refused (debuff) | **the type-4 buff apply** | to the attacker: "Basic Attack Failed – Your target was protected by a defensive skill." (target 1/3); "Basic Attack Failed. (Cancelled by Debuff skill.)" (attacker 2/3) |
| **+0x14D8** | i32 | hit-absorb counter of the target | **the apply of `MAGIC_TYPE4.BuffType` 248** | "Damage absorbed …" to both; when it decrements to 0 the BuffType-248 buff is removed (`<buffdispatch>(0xF8, target, 1,0,0)`) — key `AttackAbsorbedDefenseTarget02` |
| **+0x14E4** | i32 | one-shot percent of the damage burned from the target's **mana** | **the apply of `BuffType` 253** | burns `min(+0x14E4 × dmg /100, CFG[0x14BEEB818])` from the target's MP, then zeroes `+0x14E4` and removes the BuffType-253 buff |
| (+0x14DC | i32 | final percent on `m_sTotalHit` (neutral 100) — the attack-buff store, G-P3-111/P9-168 | type-4 buff apply | — ) |

⇒ **the writer of all four is the type-4 buff-apply path** (the `MAGIC_TYPE4.BuffType` dispatcher — the
sibling of the buff-remove `<buffdispatch>(BuffType, target, add/remove, …)`, called with `0xF8`=248 on
removal). Each offset is written when its buff type is applied (248 absorb, 253 mana-burn, the
defensive/debuff types → the +0x14D4 refusal flag), and the damage body only reads them as neutral values
otherwise. The messages are the ones above. Build-3794 note: the live dispatcher address does not map to the
2026-11-24 Ghidra image (it decompiles there as a string helper), but the phase-3 decompiles — done against
a matching image — stand; the apply-path identity + the per-offset semantics + the messages are the answer
P9-083 asks for.

## 0x27/0x31 party-frame receiver registry (batch-17 follow-up) — reasoned conclusion
The native **send** is fully decoded (batch 17: `FUN_1456dbf20` writes `[0x27][0x31][i32 target_id]`
verbatim; the i32 = the selected pawn's `MMORelplicationComponet.IRep` narrowed to 32 bits). The **receiver**
(s2c 0x31 → `OnSetReceivePartyTarget(targetId:i32)`) carries **no registry byte** — unlike combat 0x06,
which sends an explicit `ReplicationType` byte before the actor id. So the party-frame receiver must resolve
the bare i32 through the actor registry **without a selector on the wire**. The live bytes of the receiver
were captured (at `0x1456432C0`) but it is a native (non-UFunction) handler whose address does not map to the
2026-11-24 image, so a clean decompile needs a build-3794 Ghidra image.
**Conclusion (reasoned, from the surrounding evidence):** the shared party target is whatever the leader is
targeting, which in the combat captures is a **monster** in 42/42 cases (combat 0x06 used `ReplicationType
= 1` = AIRep for every captured monster target). With no registry byte in 0x31, the receiver resolves the
i32 against the **AIRep (monster) registry** for the normal party-boss case — i.e. the echoed i32 is looked
up the same way the ROWA helper target (0x07) is: `MMOClient_ResolveActorByRegistry(mgr, AIRep, id)`
(re-p9-phase6-sweep-batch17 / re-p9-clan…). A player party-target (rarer) would need the PlayerRep registry;
whether the receiver tries both is the only byte-level residual, settled by a build-3794 decompile of the
captured `0x1456432C0` handler. The id-kind (IRep-low32) and the AIRep-for-monster resolve are the operative
answer.

---
Rows ticked: P9-083 (writers = type-4 buff apply; offsets/messages consolidated from phase-3 RE); 0x31
receiver registry (reasoned: AIRep for the monster party-target case; byte-residual = build-3794 decompile of
the captured handler). Evidence: phase-3 formulas docs + batch-17 + combat 0x06 captures + the captured
0x1456432C0 bytes. No player data, no network addresses, no keys.

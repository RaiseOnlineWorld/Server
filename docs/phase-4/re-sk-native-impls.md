# SK native skill/buff impls (static decompile, 2026-12-23)

Decompiled off the live-harvested code_addrs. Each reflected fn is an exec thunk that
direct-calls its impl. `param_1` = self/player.

## The active-buff slot array (structural, reused by all SK items)  [verified]
`MMO_Native_Player + 0x161a` is a **10-slot active buff/debuff array, stride 0x40**. Per slot:
* `-0x2` (slot+0x00 … the code reads `(char*)(lVar7-2)`): **active flag** (byte, 0 = empty)
* `+0xe`: **remaining time** (short; **< 0 = expired** → the slot is cleared)
* `+0x32`: **buff id** (the MAGIC iNum applied)
* plus timer/handle fields at +6/+0x16/+0x1e/+0x26 (a cleared FTimerHandle via FUN_1416ff000).
This is where slow/stun/poison/blind/curse live on the server-side player; the expire tick
walks all 10 and calls `FUN_145847c90(self, buffId, 3, 1)` to remove an expired one, then
`FUN_1458483e0` to refresh the client.

## ExecuteCurse → `FUN_145815bc0`  [verified structure] (SK-4 curse/debuff)
A `param_2` mode selector over the buff array + the active-skill set (param_1+0x315/0x31a):
* **mode 1** = expire-tick: clear expired slots (remaining<0), refresh.
* **mode 2** = apply curse: iterate the active buffs; for each whose type ∈ {1,2,4,6,0xD6,0xF4}
  (or {0x28,0x2F}→6) call `FUN_14582a260(self,0,type)` + `FUN_14583cd80(self,type)` — strips/
  converts those buffs (a curse that removes buffs of those categories).
* **mode 3** = cleanse: same iteration, then clears the whole buff array.
Guarded by dead/invalid checks (`*param_1+0x10b0`), GM flag (+0xf10), and a clan/helper
context (`FUN_1427de690`). The **Confuse "skill-bar shuffle on 0x23" is client-side** (not
here); this native body is the server curse/strip/cleanse over active buffs.

## ExecuteItemSkillTrigger → `FUN_145815e10` → `FUN_145739530`  [verified] (SK-2 proc)
Gated by state flags (self+0x5d bit2, +0xdb5, +0xf10 GM, several DAT globals) and a valid
target; builds a callback (FUN_1416ff000) and invokes `FUN_145739530(ctx, byte param_2, target)`
— the **item/set proc executor**. The **proc CHANCE is not here**: it is the DB column
`MAGIC_TRIGGER.TriggerSuccessRate` (24 rows, /10000 basis points), with charge fields
(NeedChargeCount/ChargeCooldown/ChargeType/ExecuteMagicNum). So SK-2 proc chance = that table;
this function fires the triggered skill when the roll/charge passes.

## Exec* thunk → impl map (for the remaining SK bodies)
| reflected | thunk code_addr | impl |
|---|---|---|
| ExecType1Skill | 0x14556EC10 | (decompile next) |
| ExecType2Skill | 0x14556ECE0 | |
| ExecType3Buff | 0x14556EDB0 | |
| ExecType4Buff | 0x14556EF30 | (TYPE4 stat buff/debuff incl. blind(20)) |
| ExecType5Buff | 0x14556F000 | (TYPE5 resurrection) |
| ExecuteCurse | 0x14556F130 | FUN_145815bc0 (done) |
| ExecuteItemSkillTrigger | 0x14556F200 | FUN_145815e10 → FUN_145739530 (done) |
| ExecuteSkill | 0x14556F2F0 | (dispatch) |

These decompile the same way (thunk → direct call). The TYPE4/TYPE5 bodies + the apply of
slow/stun/poison into the +0x161a slot array are the remaining SK native work; the stat values
are already in re-b5-sk-combat-static-data.md (MAGIC_TYPE4).

Evidence: Ghidra decompiles at FUN_145815bc0 / FUN_145815e10 (addresses from the live harvest);
MAGIC_TRIGGER from the decrypted DB. RVAs/ids are game data; no network addresses / player
data / keys.

# P11-061 (follow-up) — magic-trigger enum values from Ghidra: `exec_type` settled

Upgrades the magic-trigger part of `re-p11-061-seven-combat-records.md`. Worker C left `0x81/0x04 execute`
as "partly — exec_type code VALUES need recording". Those values are a reflected native enum and are now
recovered from the image, so **exec_type is settled**.

**Method:** Ghidra on the unpacked build-17 image (2026-12-23). UE reflection enumerator arrays
(`{const char* name; int64 value}`): the `EMagicTriggerExecutionTypes` member strings are at
0x149ed2418‥, their enumerator array at **0x149ed1c00**; `EMagicTriggerBaseType` strings at 0x149fed370‥,
array at **0x149feceb0**. Read each array and matched name pointers to int64 values. The live magic-trigger
struct (SDK) types `ExecuteType` as `EMagicTriggerExecutionTypes` and `BaseType` as `EMagicTriggerBaseType`
(MAGIC_CHARGEINFO.BaseType is the 1-byte EnumProperty; the MAGIC_TRIGGER datatable stores them as int32).

## `EMagicTriggerExecutionTypes` — the `exec_type` byte of `tcp:0x81:magic_trigger_execute`
Three banded groups (base 0, target-clear 100, self-clear 200):
| value | name | | value | name |
|------:|------|-|------:|------|
| 0 | None | | 103 | ExecutionTargetClearAndMagicAttack |
| 1 | ExecutionBasicAttack | | 104 | ExecutionTargetClearAndBuffDebuff |
| 2 | ExecutionArcherAttack | | 105 | ExecutionTargetClearAndRecover |
| 3 | ExecutionMagicAttack | | 200 | ExecutionSelfClearSelf |
| 4 | ExecutionBuffDebuff | | 201 | ExecutionSelfClearAndTargetBasicAttack |
| 5 | ExecutionRecover | | 202 | ExecutionSelfClearAndTargetArcherAttack |
| 100 | ExecutionClearTarget | | 203 | ExecutionSelfClearAndTargetMagicAttack |
| 101 | ExecutionTargetClearAndBasicAttack | | 204 | ExecutionSelfClearAndTargetBuffDebuff |
| 102 | ExecutionTargetClearAndArcherAttack | | 205 | ExecutionSelfClearAndTargetRecover |

Reading: the low digit is the action (1 basic / 2 archer / 3 magic / 4 buff-debuff / 5 recover); the
100-band means "clear the target's trigger first then act", the 200-band means "clear self first then act on
target"; 100 (ExecutionClearTarget) and 200 (ExecutionSelfClearSelf) are clear-only. So the execute record's
`exec_type` is fully meaningful from the client binary.

## `EMagicTriggerBaseType` — the trigger's class/slot band
| value | name |
|------:|------|
| 0 | None |
| 1 | WarriorSkills |
| 2 | RogueSkills |
| 3 | MageSkills |
| 4 | PriestSkills |
| 100 | LeftHandWeapons |
| 200 | RightHandWeapons |

## `clear_type` (`tcp:0x81:magic_trigger_clear`) — no dedicated enum
There is **no `EMagicTriggerClearType` enum** in the image (only a `TriggerClearType` *property* name at
0x149f0a928; it is an int, not an EnumProperty). The "clear" semantics live inside
`EMagicTriggerExecutionTypes` (the 100/200 clear-variants above). So the `clear_type u8` of the 0x81/0x02
record is a small plain int whose concrete value set is **not** a named enum — it still needs the
`OnClearMagicTrigger` handler decode or a recording to enumerate (the shape/encoding was already settled by
Worker C). This one sub-point stays **partly**.

## Verdict
- `tcp:0x81:magic_trigger_execute` `exec_type` → **settled** (EMagicTriggerExecutionTypes, values above).
- `tcp:0x81:magic_trigger_update_base` `BaseType` → **settled** (EMagicTriggerBaseType, values above).
- `tcp:0x81:magic_trigger_clear` `clear_type` → **partly** (no named enum; value set needs the handler
  decode or a recording).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

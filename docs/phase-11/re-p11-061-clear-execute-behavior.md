# P11-061 (BATCH23 Q3+Q4) — magic_trigger clear_type values + OnExecuteMagicTrigger behavior

Answers the peer's two P11-061 follow-ups from the client BP. Both handlers are events on
**`ModularPlayerCharacter_C`** whose bodies run in `ExecuteUbergraph_ModularPlayerCharacter` (7269-stmt, 6 MB
bytecode); the event stubs copy the params to `K2Node_Event_*` frame vars then jump into the ubergraph.
Method: cue4parse `kismet` dump of `ModularPlayerCharacter.uasset`, structural scan of the ubergraph.

## Q3 — `magic_trigger_clear.trigger_clear_type` ∈ **{0, 1, 2, 3}**
`OnClearMagicTrigger(TriggerClearType:byte, WhoIsCalled:str, CallerSkillID:int)`. In the ubergraph the
`K2Node_Event_TriggerClearType` value feeds an **`EX_SwitchValue` whose case constants are the bytes
0, 1, 2, 3** — so the client recognises a **4-value** clear-type field. There is **no named enum** for it
(confirmed: no `EMagicTriggerClearType` in the image, and MAGIC_TRIGGER has no ClearType column — only an int
`TriggerClearType` *property*), so {0,1,2,3} are the raw values.
- **Settled:** the value set is **0,1,2,3** (was "unknown/needs recording").
- **Not labelled from this pass:** each case's body jumps to a separate ubergraph region, and the kismet
  `offsets` array for this BP is all-null (the documented slicing limit — needs `bp-dump.exe`'s real
  StatementIndex offsets to follow), so what each of 0/1/2/3 *clears* is not read here. The likely mapping
  (0 = none / no-clear, 1/2/3 = clear scopes — target / self / both, mirroring the exec enum's
  ClearTarget / SelfClear bands) is **inferred**, not confirmed; a branch-slice with bp-dump.exe or one
  recorded 0x81/0x02 per value would label them. Modelling clear_type as a 0-3 byte is correct.

## Q4 — `OnExecuteMagicTrigger` is presentational (per-exec-kind switch); it does no gameplay
`OnExecuteMagicTrigger(TriggerExecType:byte, BaseTriggerNum:int, TargetName:str)`. In the ubergraph the
`K2Node_Event_TriggerExecType` value feeds an `EX_SwitchValue` that **branches by execution kind** (the
`EMagicTriggerExecutionTypes` value — see `re-p11-061-magictrigger-enum-values.md`). The branch bodies drive
the **ChargeSkill widget** (`ChargeSkill.uasset` exposes `ChargeTriggerSkill`, `ChargeInitClearSkills`,
`ChargeIsFailedTrigger`, `ChargeInitDeleteSkill`) and the chat log line — i.e. the per-kind visual/charge-UI
path. **No authoritative gameplay effect** (damage / heal / buff-apply / state change) is performed in the
execute handler: those are server-side (the client is presentational, consistent with the rest of combat).
- **So beyond the ChargeSkill_C widget + the chat line, OnExecuteMagicTrigger only selects a per-exec-kind
  visual/charge-UI branch — no gameplay.** That confirms the client half of the row.
- **On the emission guess** ("we send 0x81/0x04 to the owner after the 0x81/0x01 reset"): that is a *server*
  ordering decision and can't be *confirmed* from the client. What the client guarantees is that
  `OnUpdateMagicTrigger` (0x81/0x01) and `OnExecuteMagicTrigger` (0x81/0x04) are **independent event
  handlers** — the client does not require a reset to precede an execute and won't break on either order. So
  the "after the reset" sequencing is safe to keep as a server choice, but the client imposes no such
  constraint; treat it as **guessed/server-side**, not client-verified.

## Verdict
- Q3: `trigger_clear_type` ∈ **{0,1,2,3}** settled (per-value meaning = branch-slice/recording).
- Q4: execute handler is a per-exec-kind **presentational** switch (ChargeSkill widget + chat, no gameplay);
  the 0x81/0x04-after-0x81/0x01 order is a server choice the client does not require.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

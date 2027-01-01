# AGGRO — 77 monsters lost the Idle within-distance trigger in 17.0.1: a REAL data change (2026-12-27)

**Question (peer):** 77 monsters (BaseNum 40001–40061 and 70001–70036) have no Idle "within distance"
trigger (the attack-on-sight trigger) in the 12-23 AI profile; they had one in 12-04, so the server now
treats them as passive. Is this a real official change, or did 17.0.1 move/rename the trigger so our
extractor misses it? **Answer: it is a REAL, targeted official data change. The trigger was not moved or
renamed — the extractor reads the same field correctly; it is genuinely emptied for exactly these 77.**
Done offline from `data/builds/{2026-12-04,2026-12-23}/data/database/monster-info.jsonl`. Monster ids are
game data; no player data, no addresses.

## The field and what it means
Monster AI lives in `monster-info` under `ai`, with one behavior config per state
(`IdleSetting`, `AttackSetting.Melee/Ranged`, `DefendSetting`, `FleeSetting`, `FollowSetting`,
`HitSetting`, `PatrolSetting`, `SeekSetting`, `Investigate`). Each config has six trigger lists —
`WithinDistanceTriggers`, `BeyondDistanceTriggers`, `OnSightTriggers`, `LoseSightTriggers`,
`HealthTriggers`, `MessageTriggers` — plus a `DelayTrigger`. A trigger is
`{ActorTag, BehaviorTo (Enum_BehaviorType), Distance, LineOfSight, ScanType}`.

The **attack-on-sight / aggro** trigger is `IdleSetting.IdleBehaviorConfig.WithinDistanceTriggers`: while
Idle, if an actor of `ActorTag` comes within `Distance`, switch `BehaviorTo` the attack behavior.
- **Beast 40021, 12-04:** `Idle.WithinDistanceTriggers = [{Player, BehaviorTo=Enum_BehaviorType::
  NewEnumerator4 (=the melee attack state), Distance=500.0, LineOfSight=false}]` → aggros a player within 500.
- **Beast 40021, 12-23:** `Idle.WithinDistanceTriggers = []` (empty). Everything else is byte-for-byte the
  same: `AgrryMode=false`, `AgrryAnim=null`, `AgreeDelayTime/MaxhpPercent/MaxHpDamege=0`,
  `InitialBehavior=NewEnumerator0 (Idle)`, `Tag="Monster"`, `BehaviorTree=null`, `Idle.OnSightTriggers=[]`,
  `AttackSetting.Melee` triggers unchanged (BeyondDistance 5000, WithinDistance 1000). Same 17 `ai` keys.

## Why it's a real change, not an extractor miss
Scanned every monster in both builds for a non-empty `Idle.IdleBehaviorConfig.WithinDistanceTriggers`:
- **12-04:** 744 monsters have it. **12-23:** 667 have it — so the extractor reads it fine in 12-23.
- **665 monsters still KEEP it in 12-23** (not a global regression), **0 monsters gained it**, and exactly
  **77 lost it** (had in 12-04, empty in 12-23).
- **All 77 that lost it are precisely in the peer's ranges 40001–40061 / 70001–70036; 0 outside.**

So the trigger did **not** move or get renamed: the same field (`IdleSetting.IdleBehaviorConfig.
WithinDistanceTriggers`), same schema, is read in both builds and is non-empty for 665 other monsters. And
nothing replaced it for the 77 — no scalar aggro flag (`AgrryMode` still false), no `InitialBehavior`
change (still Idle), no `BehaviorTree` (null), no `OnSightTriggers`, and no new field/trigger type (the 17
`ai` keys and the 6 trigger-list kinds are identical between builds). It is a **deliberate per-monster
data edit in 17.0.1** that removed proximity-aggro from exactly these 77 monsters.

## Verdict → goes to the user
The extractor mapping is **correct**; there is no field to re-map. Within the shared `monster-info` config
these 77 monsters genuinely no longer attack on sight. So this is an official content change to **decide**:
is making 40001–40061 / 70001–70036 passive (attack-only-when-hit) the intended 17.0.1 behavior, or should
the server restore their old within-500 aggro? That is a design call for the user.

Caveat on authority: this is the client-shipped monster AI config, which the client's generic data-driven
monster-AI consumer reads (the 665-vs-77 targeted split proves these triggers *are* the aggro mechanism —
the official devs edited exactly these per-monster entries). Whether the **official server** re-aggros
these mobs via independent server-side logic cannot be determined from the client dump; but in the config
both client and server share, the aggro trigger for these 77 is gone.

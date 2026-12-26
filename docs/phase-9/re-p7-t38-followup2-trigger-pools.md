# Phase 7 T38 follow-up #2 — trigger pools + the remaining gaps (2026-12-26)

Answers to the second T38 batch + the K357/T22/T23a data-availability facts, from the decrypted DB,
the DataTable exports, and the spawn CSVs.

## DT_TriggerSkillPoolWithItem (RESOLVED): pool id → weighted-random skill list
PAK export `...Skill__DT_TriggerSkillPoolWithItem` (row struct `TriggerSkillWithItem`, 13 rows). Each row:
`TriggerPool { TriggerID, TriggerSkillData[] }` where `TriggerSkillData` = a **weighted-random pool** of
`{ iSkillNum, TriggerRate }`, the rates summing to ~10000 (/10000). When the trigger fires it picks ONE
skill by TriggerRate. The 13 pools (all Red-Dragon-family skills 30028709–30028741), e.g.:
- pool 1 → 30028741 / 30028734 / 30028740 (3333/3333/3334 = ~⅓ each)
- pool 4 → 30028714 / 30028726 (5000/5000 = 50/50); pool 8 → 30028710 / 30028709 (50/50)
So "pool ids below 1,000,000 map to skills" = these TriggerID pools → their weighted skill list.

**TriggerExtrasID ↔ pool:** the 34 non-zero `SET_ITEM.TriggerExtrasID` values are **1001–1041**. This DT's
own keys are 1–13, so 1001–1041 are a separate (item-trigger, >1000) namespace that references the pool
system; the exact 1001–1041 → pool-id link is not in this DT (a `TriggerExtras` lookup / the >1000
convention — open, needs that table or the proc code).

## Remaining T38 gaps
- **ChargeType 1/2/4 of the charge procs:** `MAGIC_TRIGGER.ChargeType` governs charge accumulation, but its
  1/2/4 enum is not in the reflection dump (only `EMagicTriggerBaseType` is). Which value = on-attack vs
  on-skill-hit vs on-damage-received needs the client proc code (Ghidra) — note the *direct* damage procs
  don't use ChargeType (they are the SET_ITEM Receive/Cause columns, T38 #1 already resolved).
- **UseSkillHP10 / UseSkillHP20 target:** these are low-HP survival procs (fire at the wearer's HP 10 %/20 %);
  by the mechanic they self-cast on the wearer. The magic's own target type confirms it (the UseSkillHP*
  magic iNum's target = self); flagged to confirm against that magic row.

## K357 level row — NOT in client data (confirmed)
Monster level is not carried anywhere client-side: not in MonsterInfoDb (family/AI/visual only), not
replicated on NPC_C (hp/MaxHp/SpawnSSid only), not in InitNpcClinet (town NPCs only — all level 70), and
not in the spawn CSVs (`monster_spawn_slots.csv` = monster_id + position + count, `npc_spawns.csv` =
mob_id + position; no level column). So the K357 CSV's `level` row cannot be filled from the capture for
combat monsters — level must come from the server `content.npc_stat` (which the fit side has). A monster
truly new to that data has no client-side level source.

## T22 / T23a HP values — NOT in the decrypted DB (server-side)
No Castle/Sevenfold/Crystal/Monument/DefenseWar table exists in the decrypted game-config DB (only
`RATE_INFO_MONSTER_POOL` etc.). So the monument/gate/crystal/door HP values are server-side or BP-defaults
(the BPs' construction scripts set them, or the server). A capture of a Sevenfold/Castle session, or the
BP default-object values, settles the concrete HP; the wire form (class net handles, OnRep_HP) is in the
T22/T23a kismet doc (2dbf9b4d1).

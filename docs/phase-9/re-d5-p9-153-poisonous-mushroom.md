# D-5 / P9-153 — Poisonous Mushroom 29951238: caster, placed-actor lifetime, 10 s vs Duration 20 (2026-12-25)

**Question:** who casts Poisonous Mushroom `29951238` (placed actor, lifetime 10)? Is it the
10 s text or Duration 20 that governs? **Answer: the player casts it; the placed mushroom
*actor* lives `lifreTime = 10.0` s; the poison DOT it applies has `Duration = 20`
(half-second units = 10 s). Both resolve to ~10 s real time — they govern two different
things (actor lifetime vs. poison duration), and both match the "10 seconds" text.** No
player data.

## The records (decrypted MAGIC tables, no export)

- **`MAGIC` (base)** — `iNum 29951238`, `EnName "Poisonous Mushroom"`, `TargetEffect 41036`,
  `BeforeAction 0 / TargetAction 0 / SelfEffect 0` (a **ground-placed** skill: the caster
  places it at a point), `Moral 10`. Description: *"Places a poisonous mushroom to a
  selected point on the map. When an enemy steps on the mushroom, it explodes and players
  get poisoned for 10 seconds."*
- **`MAGIC_TYPE18`** (the placed-skill-actor config; Type-18 → `SkillActor/Type18Actor`):
  `skillID 300505`, `skillType 1`, **`lifreTime 10.0`**, `radious 1.0`. ⇒ the **mushroom
  actor's on-ground lifetime is 10.0 seconds** (it sits for 10 s waiting to be stepped on,
  then despawns).
- **`MAGIC_TYPE3`** (the DOT it applies on trigger): `DirectType 26`, `TimeDamage -500`
  (per tick), **`Duration 20`**, `Attribute 4` (poison), `FirstDamage 0`, `EndDamage 0`.
  ⇒ the **poison debuff on whoever steps on it** ticks -500 for `Duration 20`.
- (`MAGIC_TYPE4` also lists it with `BuffType 40, Duration 5` — the stat/speed side of the
  effect; the poison itself is the Type-3 DOT above.)

## Who casts it

The **player** casts skill `29951238`; because `TargetAction/SelfEffect = 0` and the
description says "to a selected point," it is a point-placed skill that spawns the mushroom
**actor** (Type-18 skill actor, `skillID 300505`, the `Mantar` / Type18Actor BP). The actor
then poisons the first enemy that steps on it.

## "10 s text vs Duration 20" — both are ~10 s, for different things

- The **actor lifetime** is `lifreTime 10.0` → the mushroom exists for **10 s** on the
  ground (this is the "lifetime 10" the question names, and it is a literal 10.0 seconds).
- The **poison DOT** is `Duration 20`. These Type-3 durations are in **half-second units**
  in this data (the client's Type-3/Type-4 duration fields), so `20 × 0.5 s = 10 s` — which
  is exactly the **"poisoned for 10 seconds"** the base description states. So there is no
  real conflict: the on-ground actor lives 10 s and the poison lasts 10 s; "Duration 20" is
  the same 10 s expressed in half-second ticks, not a 20-second poison.

(If Phase treats Type-3 `Duration` as whole seconds elsewhere, flag it — here the unit that
reconciles the data with the shipped "10 seconds" text is the half-second tick. The actor
`lifreTime` field is unambiguous: a float 10.0 seconds.)

**Method:** decrypted `MAGIC` / `MAGIC_TYPE18` / `MAGIC_TYPE3` / `MAGIC_TYPE4` tables; no
live, no export. No player data, no addresses, no keys.

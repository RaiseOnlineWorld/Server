# P11-047 (P9-173, G-P3-135): a placed skill actor is a server-spawned UDP actor

Sweep C, 2026-12-29. Source: the official recordings of 2026-12-22 (`official-drop-all-20261222`, both parts),
2026-12-25 (`official-20261225-180854`) and 2026-12-26 (`official-session-20261226-021003`), read with the readers of
`tools/monster-stats` and `tools/drop-tables` (`zone_udp.walk`: every actor channel open, property block and close)
through `.superpowers/scripts/capture-lock.sh`. Only times, sizes, class names and skill numbers are kept.

## The question

The 33 placed skills (`magic_type_18`, `action_type` 1) are refused at gate 0 (`Unbuilt::PlacedActor`) because the
record that shows a placed actor to the clients is unknown. SK-1b (`docs/phase-4/re-sk1b-skill-actor-defaults.md`)
inferred that the client spawns the Blueprint of `DT_SkillActorInfo` itself from the skill id; W2-RE6
(`docs/phase-9/re-w2-p9-173-shocking-footsteps-spawn.md`) inferred a TCP 0x03 actor spawn. No capture had a placed skill.

## What the recordings show

Of the 33 placed skills, one was cast in view in the three recordings: **Whirlwind** (magic 30324274, Warrior skill 2065,
type-18 row: actor 206573 = `DonerekVurma`, lifetime 2, radius 1), by another player in Dorion on 2026-12-25:

| s after the TCP login | What |
|---|---|
| 289.266 | s2c 0x18 `skill_cast_phase_broadcast` with skill 30324274 (the caster's cast) |
| 289.284 | UDP: an actor channel opens, archetype `Default__DonerekVurma_C`, a dynamic actor (not static) with a spawn location; its first property block, 167 bits, is the actor's own |
| 290.233 | UDP: one more property block of the actor, 31 bits |
| 291.326 | UDP: the channel closes, reason `Destroyed` |

No TCP 0x03 spawn entry and no other TCP record names the actor. The actor lives 2.04 s, the row's `lifreTime` 2 (the
skill text says 1.5 s). No other class of `DT_SkillActorInfo` (`AlanDispel_C`, `AlanICE_C`, `AuraHP_C`, `Aura_C`,
`FireTrap_C`, `GateSkill_C`, `HealShield_C`, `LunaskarShield_C`, `MageIceTrap_C`, `MageLR_C`, `MagicAura_C`, `Mantar_C`,
`Posion_C`, `ProteanGate_C`, `Shield_FX_BP_C`, `ZAr_C`) opened in any of the 13 zone sessions, and no other placed skill
was cast (no cast or effect record named one of the 33 numbers).

## Result

Partly answered: the spawn path is settled for one placed skill. The official server spawns the actor of the skill's
`DT_SkillActorInfo` class as a **replicated dynamic actor**: it opens on a UDP actor channel to every client in view about
20 ms after the cast's 0x18, sends its own property blocks, and is destroyed when its lifetime ends (a close with reason
`Destroyed`). The client does not spawn it from the skill id alone (SK-1b's inference is corrected for this actor), and
there is no TCP 0x03 record for it (W2-RE6's inference is not confirmed).

`Unbuilt::PlacedActor` stays (R-PROTO-1): the properties of the 167-bit open block (owner, instigator, movement or the
skill's own fields) are unknown, because `DonerekVurma_C` and the other 16 skill actor classes have no class in the
catalog (no net field table, no handle table) and the actor channel of a server-spawned dynamic actor of our own server
needs them. Next steps, in order:

1. RE (client group): the replicated properties and the net field count of the 17 `DT_SkillActorInfo` classes from the
   build layer (`tools/build-layer/make_cache.py` on the object dump of build 2026-12-23), then the catalog classes
   (`catalog/udp/classes/`), the handle tables and the build layer entries.
2. Decode the recorded block (167 bits at the open, 31 bits at 290.233) against them: a golden of the open.
3. Code: the placement spawns the actor on the UDP channel of every viewer (an id of the K148 range, given back at the
   despawn, as G-P3-135 plans), with the lifetime of the row, and closes it with `Destroyed`.

A capture of a trap or aura skill (`Shocking Footsteps`, `Healing Circle`, a Paladin `Aura`) would show whether the
`ActorType` 0 classes take the same path; until then it is assumed (`guessed`).

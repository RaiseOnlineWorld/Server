# RE: W2-RE6 / P9-173 — Aura / Shocking Footsteps spawn transport

Offline: MAGIC table (decrypted) + UDP-RPC tally + zone-TCP decode of the three official captures.
Derived numbers only.

## MAGIC structure (offline)

"Shocking Footsteps" exists in two MAGIC forms sharing `Skill=2097, SkillLevel=62, MagicIcon=110761,
TargetEffect=10232`, desc "Leaves shocking trap balls behind, if an enemy touches them gets stunned
for 3 sec. CD: 90":
- **Player skill**: `Moral = 1` (e.g. iNum 30319550 / 30161950 / 30154870 / 30320534 — the class
  variants). This is the cast skill.
- **"Actor Shocking Footsteps"**: `Moral = 7` (iNum 29979086 / 29923582 / 29924566 / 29926342 …) —
  the **spawned trap-entity** variant. `Moral = 7` is the actor/summon realm (vs Moral 1 = player
  skill), i.e. the trap ball is a spawned **actor entity**, not a pure projectile.

So the trap balls are actor entities keyed by the "Actor Shocking Footsteps" magic number. ("Aura":
no distinct "Aura" MAGIC row was found; the Aura effect is likely a TargetEffect/buff visual, not a
spawned actor — to confirm with its skill id when the peer supplies it.)

## Transport — not capture-confirmed (skill not cast in any capture)

Searched the decoded zone-TCP streams of all three official captures (2026-12-22/-25/-26) for the
Shocking Footsteps skill ids (LE) — **0 hits**: the skill was **never cast** in these captures, so
its spawn transport cannot be observed here.

**Inference (offline, to confirm):** because the trap ball is an *actor entity* (the Moral-7 "Actor
Shocking Footsteps" variant), it spawns through the normal **TCP 0x03 `actor_spawn`** path like any
NPC/summon — a new zone actor whose spawn carries the entity's **actor/npc number** (the Actor magic
id), not the caster's cast skill id separately. The caster's cast would be the usual skill-cast
record (c2s 0x19 / s2c 0x18/0x23) carrying the player-skill magic number; the resulting trap entity
then appears via 0x03. There is no evidence of a dedicated UDP skill-spawn RPC for it. The 0x26
ai_play_montage has a `has_skill_location=1` form that carries `skill_id + Location`, but all 543
captured 0x26 were the melee has_skill_location=0 form (`[[re-w2-p9-176-ranged-montage-tally]]`), so
that path wasn't exercised either.

**To settle definitively:** a capture with Shocking Footsteps / Aura actually cast (then read the
0x03 spawn + the cast record), or the skill-effect spawn BP/native. CLIENT/CAPTURE-group item; the
MAGIC structure above is the offline part.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

# P11-047 — Placed actors refused at gate 0 until their record exists (client registration/gate expectation)

**Row (was P9-173, G-P3-135):** Placed actors are refused at gate 0 until their record exists
(Task 31 fix round 2, review m-3, controller ruling `Unbuilt::PlacedActor`). Settle the
client's placed-actor registration/gate expectation.

**Build:** 2026-12-23/17.0.1. **Method:** static — TCP opcode catalog (`actor.toml`), SDK
(`DT_SkillActorInfo`), prior RE (`re-p9-068-actor-setup-complete.md`, `re-p9-068-CORRECTION.md`,
`re-p11-dt-skillactorinfo-netfields.md`, gap-list G-P3-135). Game data only; image-relative
addresses only.

## What "gate 0" is, and why a placed actor is refused there

"Gate 0" is the first (type-independent) gate of our magic/skill pipeline — the point before
any cost is charged. A **type-18 placed actor** (33 rows: traps, shields, auras, portals) is
refused there with nothing charged (`Unbuilt::PlacedActor`) because the client would see
**nothing**: charging for an effect the client never renders is worse than refusing. The row
is the server's decision not to emit a half-built actor; it is **not** a client gate.

## The client's placed-actor expectation (what a correct build must satisfy)

A placed skill actor is just another world actor on the **0x03 ActorSpawn channel** — the
client has no separate "placed-actor" protocol:

1. **Spawn stream is 0x03.** Opcode `0x03 = ActorSpawn/ActorList` (handler
   `MMOClient_Read0x03ActorSpawn`; body readers `Read0x03FullCharStruct` and
   `Read0x03CompactSpawn`). The client learns of any new actor — player, NPC, or a skill-placed
   trap/aura/portal — by an **s2c 0x03 ActorSpawn** record, and removes it on the matching
   despawn. The client's own readiness trigger is c2s `0x03/0x0A actor_self_setup_complete`
   ("I'm set up — stream me nearby actors"); the server answers with the in-range 0x03 set and
   keeps streaming spawn/despawn on relevancy (`re-p9-068`).
2. **A placed actor needs a wire id (the missing record).** The gap's I-1 note: our spawned
   NPCs' allocator never reuses an id, so a per-placement id would spend the monster range K148
   gives. The client, though, requires every spawned actor to carry a **network id** so it can
   track/despawn it — so to show a placed actor the server must give it an id of the actor
   range at placement and **return it at despawn**. Until then there is **no record** carrying
   the placement, hence the refusal.
3. **The record's class + actor-kind are not catalogued (R-PROTO-1).** For a skill actor the
   0x03 `ActorSpawn` must carry the actor's **class (from `DT_SkillActorInfo`)** and its actor
   kind; those fields are not yet in the catalog, and `DT_SkillActorInfo`'s net fields
   (`re-p11-dt-skillactorinfo-netfields`) are the client-side source for the class. The
   placement keeps its deadline and owner-side under an internal key with **no wire id** today.
4. **What it does (heal/stun/portal) is `content.skill_actor`** — also not built.

So the client's expectation is minimal and already-known: **an s2c 0x03 ActorSpawn with a
valid net id + the skill-actor class (`DT_SkillActorInfo`) + actor kind, then a 0x03 despawn
returning the id.** The refusal at gate 0 is the server declining to charge a cost for an
actor it cannot yet put on the 0x03 channel.

## Verdict

**partly.** **Settled (client side):** the client registers a placed actor through the **s2c
0x03 ActorSpawn** channel exactly like any actor (`FullCharStruct`/`CompactSpawn`, net id
required, despawn on relevancy; trigger c2s `0x03/0x0A`); there is **no dedicated placed-actor
protocol or client gate** — the gate-0 refusal is a server stop-gap (`Unbuilt::PlacedActor`),
not a client requirement. **needs recording / native:** the exact 0x03 `ActorSpawn` **field
layout for a skill actor** — the actor-kind byte and the class encoding from `DT_SkillActorInfo`
(R-PROTO-1, never captured) — which an official capture of a placed skill (`Aura`, `Shocking
Footsteps`) settles; and the id-allocator contract (lease an actor-range id at placement,
return at despawn) is a server build decision, not a client-readable fact.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

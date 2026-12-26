# P9-068 — c2s actor_self_setup_complete (0x03/0x0A): the server's answer (2026-12-25)

G-P1-31. The c2s `actor_self_setup_complete` (TCP 0x03 / sub 0x0A) "has no known answer" — Phase 1 logs it and
sends nothing. Resolved from the 17.0.0 TCP opcode catalog (`tcp/opcodes/actor.toml`) + the native handler/
sender names. No player data.

## 0x03 is the actor-spawn / actor-list channel
Opcode **0x03 = ActorSpawn / ActorList** (handler `MMOClient_Read0x03ActorSpawn`; body readers
`…Read0x03FullCharStruct` and `…Read0x03CompactSpawn`). Its **c2s senders** are
`FMMOClinetSocket_Send0x03ActorList` and **`FMMOClinetSocket_Send0x03ActorEvent`** — i.e. the client sends a 0x03
*actor event* (the `actor_self_setup_complete` sub-id 0x0A is one such event: "my own actor finished spawning/
setup, I'm ready to see the world").

## The answer = the server pushes the nearby actors on s2c 0x03
Because 0x03 is the actor-spawn channel, the correct server response to `actor_self_setup_complete` is to **send
the client the actors in its range as s2c 0x03 ActorSpawn** — one spawn per nearby player/NPC, using the full
`FullCharStruct` for a complete entity and the `CompactSpawn` for a lighter one (the two body readers the client
already has). So the trigger is the actor-side analogue of `ClinetGameEventEnter` (U5) for zone events: *"my
actor is set up — stream me who is around"*, and the server answers with the **0x03 ActorSpawn** list (and
keeps streaming 0x03 spawns/despawns as actors enter/leave relevancy). ⇒ Phase 1 should stop sending nothing:
on receiving c2s 0x03/0x0A it should emit the in-range **s2c 0x03 ActorSpawn** set (FullCharStruct /
CompactSpawn per actor). The exact body layout is the 0x03 field matrix (`tcp/opcodes/actor.toml`); the reader
functions above confirm the client expects to parse them right after it signals setup-complete.

---
Row: P9-068 — c2s 0x03/0x0A actor_self_setup_complete is the "I'm ready, stream me nearby actors" trigger; the
server answers with **s2c 0x03 ActorSpawn** (FullCharStruct / CompactSpawn per in-range actor), then continues
streaming 0x03 spawn/despawn on relevancy. Not "no answer" — it's the actor-spawn channel's request side.
Evidence: tcp/opcodes/actor.toml (0x03 handler MMOClient_Read0x03ActorSpawn, readers FullCharStruct/CompactSpawn,
c2s Send0x03ActorEvent). Game data only; no player data, no network addresses, no keys.

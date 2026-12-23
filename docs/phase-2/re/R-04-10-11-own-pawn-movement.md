# R-04 + R-10 + R-11 — Own-pawn movement, walk/run, 0x24 speed cap

Evidence: poc emulator RE (`opcode-fields-ghidra-summary.md`,
`field-taxonomy-matrix.md`, `zone-tcp-server.js`, `c2s-rpc-registry.md`) + peer
RE (`peer-re-movement-skillbar.md`, live NativeCharacterMovementComponent reads)
+ Ghidra. Static + live; no session keys.

## R-11 — s2c 0x24 ACTOR_MAX_WALK_SPEED_SET layout (VERIFIED)
```
[0]    u8   opcode 0x24
[1..8] u64  actorId  (LE)
[9..12] f32 maxWalkSpeed        (little-endian float)   → 13 bytes total
```
- Handler: inline in the zone dispatcher `MMOClient_ZoneDispatcher` @0x14563E780
  (case for 0x24). It writes the f32 to the target pawn's
  `NativeCharacterMovementComponent.MaxWalkSpeed` (**+0x288 = offset 648**) and
  **resets `SpeedPercend` (+0x101C = offset 4124) to 1.0f**. (poc
  `opcode-fields-ghidra-summary.md:32` "Write actor field +0x288, +0x101C=1.0f";
  peer-re-movement-skillbar.md.) status: **verified** (handler semantics).
- Note: the poc's older label "0x24 = ACTOR_VISIBLE / unfade (state_flag u32
  alpha)" (`field-taxonomy-matrix.md:323`) is **superseded** — the handler writes
  MaxWalkSpeed, not an alpha; the u32 is the f32 speed. Flag this when cataloging.
- When sent (observed, not in our capture): on zone entry to set the run cap, and
  whenever the effective run cap changes (mount, later speed buffs). status:
  **verified layout / observed trigger** (the peer notes it was never in a plain
  capture, but the handler is unambiguous).

## R-10 — walk/run + whether the client sends UDP ServerMove*
- **Walk vs run is a NATIVE MaxWalkSpeed swap**, not a wire flag.
  `NativeCharacterMovementComponent`: `MaxWalkSpeed` @648 = RUN cap (player 450),
  `MaxPlayerWalkSpeed` @4120 = WALK cap (player 150), `SpeedPercend` @4124 = ×mult.
  `MaxPlayerWalkSpeed` has ZERO Blueprint xrefs → nothing on the wire toggles it;
  it's flipped in native code. (peer-re-movement-skillbar.md, live reads.)
  status: **verified**.
- **Is a custom `CompressedMoveFlags` bit the run flag?** UNKNOWN — no evidence a
  custom bit encodes run; UE standard flags are jump/crouch + 4 custom, none tied
  to run in what we can read. status: **unknown** (needs native CMC decode).
- **Does the Rise client send UDP `ServerMove*` RPCs at all?** The `ServerMove`
  family (c2s RPC 36-42, Unreliable — full UE CharacterMovement signatures incl.
  `ClientLoc`, `CompressedMoveFlags`, `ClientMovementMode`) exists in the client's
  RPC table. BUT the game's actual movement carrier is the custom **TCP 0x02
  SmoothSync** (c2s), and the pawn replicates via `MMORelplicationComponet`
  (SmoothSync), not stock CMC replication. So the client most likely does NOT send
  ServerMove* over UDP (movement is the TCP 0x02 path). status: **observed
  (TCP 0x02 is the carrier) / open (whether ServerMove UDP bunches are ever sent —
  check the UDP netconn in a move capture, or client logs)**. For the server:
  treat c2s TCP 0x02 as the authoritative input; decode-or-ignore ServerMove*.

## R-04 — which s2c message moves the own pawn, and is it honoured?
- **Placement / teleport / init**: s2c **0x05/0x03 self actor-init transform**
  (`MMOClient_Handle_0x05_ActorInitTransform` @0x145646CC0): `[op 0x05][sub 0x03]
  [u64 actorId][f64 X][f64 Y][f64 Z][4×f64 quat][3×f64 scale]`. This is what
  places the own pawn on login/zone-entry/teleport (R-05). status: **verified**.
  - `actor_kind` 1 vs 3 (G-P1-32): the 0x05 has a kind/sub discriminator; the
    self path uses sub 0x03. Which `actor_kind` the client treats as "my pawn,
    hard-set" vs "an actor init" is **open** (G-P1-32) — needs the handler's
    kind-branch decode or a live move/teleport check.
- **Facing / small teleport**: s2c **0x02/0x01** (guessed, `movement.toml:175-177`,
  never captured) — candidate for a facing-only or short snap. status: **guessed**.
- **Correction (the Phase-2 crux, G-P2-11/K108)**: candidates are (a) s2c 0x05/0x03
  self-transform (snap to last-accepted), (b) s2c 0x02/0x01, (c) UDP engine
  `ClientAdjustPosition` (`modular_player_character_c.toml:646`). 
- **Does SmoothSync owner authority IGNORE server corrections?** This is the open
  risk: the own pawn is **AutonomousProxy** and its position is driven by the
  client's own SmoothSync (client-authoritative feel). A server 0x05/0x02 write to
  the own actor MAY be ignored by the client's SmoothSync for the local pawn
  (SmoothSync owner authority), in which case only the engine CMC
  `ClientAdjustPosition` path forces a snap. Phase 1 never sent a correction, so
  this is **unverified**. status: **open — the single most important live test**:
  with a bot/2nd client, have the server send each candidate (0x05/0x03, 0x02/0x01,
  ClientAdjustPosition) and observe which one actually snaps the owning client's
  pawn back. I can watch the pawn's position live while the Rust server sends a
  candidate.

## For the Rust server (actionable)
- 0x24: send `[0x24][u64 actorId][f32 runCap]` on entry and on every run-cap
  change; the client sets MaxWalkSpeed and resets SpeedPercend to 1.0 — so re-apply
  any percent modifier AFTER a 0x24 (K94 P7 speed anchor). 13 bytes.
- Walk/run: don't expect a wire toggle; cap against the run value and derive
  walk from reported velocity (peer-mv). ServerMove*: accept TCP 0x02 as input.
- Correction: implement a candidate (start with s2c 0x05/0x03 self-transform to
  the last-accepted position + re-anchor speed) behind the R-04 live test; if the
  owning SmoothSync ignores it, fall back to `ClientAdjustPosition`.

## Open points → questions (live, with a bot/2nd client)
1. Which correction message the owning client actually honours (0x05/0x03 vs
   0x02/0x01 vs ClientAdjustPosition) — does SmoothSync owner authority ignore it?
2. 0x05 `actor_kind` 1 vs 3 meaning (hard-set vs init).
3. Whether the client ever emits UDP ServerMove* (decode-or-ignore decision).
4. The CompressedMoveFlags run bit (if any) — native CMC decode.

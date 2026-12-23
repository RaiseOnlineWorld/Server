# R-02 + R-03 — Remote players on zone TCP + 0x02/0x02 movement broadcast

Evidence: poc emulator RE (`server/components/zone-tcp-server.js`,
`docs/field-taxonomy-matrix.md`, `PROTOCOL-SPEC.md`, `opcode-fields-ghidra-summary.md`)
+ pcap (poc single-session + the crowded proxy captures 22000/26000, read for
behaviour only). No session keys, no other-player bytes.

## R-02 — remote players on TCP
### s2c 0x03/0x06 — remote/other-player spawn (VERIFIED record, behaviour observed)
- Handler `MMOClient_Handle_0x03_ActorSpawn` @0x1456410F0 (sub-switched: 0x01
  self, 0x05/0x06 list forms). 0x03/0x06 carries a compact remote actor with its
  **name FString** (poc `build0x03RemoteSpawn`; pcap frames 3419/3910/6765 show
  three distinct named actors). PROTOCOL-SPEC:488: list form = `u32 entry_count`
  then per-entry `u8 zone + u64 id` + inner sub (`0x01` u32+u8, `0x03` FString
  name). status: **verified** (record + name carrier). Since remote
  MMOPlayerState_C is owner-only (R-15), **0x03/0x06 is how the client learns a
  remote player's name** (and the UDP pawn open gives appearance/equipment).
- **Push vs request (R-02 core question): OBSERVED as push.** In the captures the
  0x03/0x06 frames arrive as remote actors come into range (spread across the
  session, e.g. +17 s, +20 s, +44 s after self-spawn), not bunched right after a
  single c2s request → the server PUSHES the remote spawn when the actor enters
  the viewer's AOI. c2s **0x03/0x05** (actor-list request) exists but the emulator
  only debug-logs it; whether the official server also answers 0x03/0x05 with a
  list, or relies purely on push, is **not settled by the captures** (we see
  pushes; a request→reply pair was not isolated). status: **observed (push) /
  open (whether 0x03/05 request is also answered)**.
- **Removal**: no dedicated "actor remove" TCP opcode is confirmed in the
  captures. UE closes the remote pawn's UDP actor channel on exit (AOI); a TCP
  removal message is **not found** — status: **open** (likely UDP channel close,
  NMT DestructionInfo, not a TCP opcode).
- **0x29/0x02 EQUIP_ITEM_VISUAL_MULTICAST** (poc zone-tcp-server.js:1145, ITER-60;
  handler 0x29 TIME_EVENT family): the server multicasts a player's equipment
  visual change to observers. c2s 0x29/01 SendEquipItem, 0x29/00 SendUnequip
  drive it. status: **verified** (record), behaviour **observed**.
- **0x09 ACTOR_STATE_DELTA** to observers (handler 0x145646700,
  `[op][u64 actorId][u8 zone][u8 stateByte][u32 value]` → BP event 0x145634060):
  carries per-actor state flips incl. the **blink/spawn-protection** (stateByte=3,
  value 4=on / 1=off; see R-blink/peer-re-blink.md). So observers get blink
  set/clear for other actors via 0x09. status: **verified**.

## R-03 — s2c 0x02/0x02 movement broadcast
### Layout (VERIFIED)
`MMOClient_Handle_0x02_PositionBroadcast` @0x145649A50, s2c frame (type=1, ~46 B):
```
[0]   u8  opcode 0x02
[1]   u8  blobLen
[2]   u8  actorKind     (passed to actor lookup FUN_14565FE00; 0 = player)
[3..] SmoothSync blob:
      u8  syncFlags  (pos 0x01|rot 0x02|scale 0x04|vel 0x08|angVel 0x10|movementMode 0x20|atPosRest 0x40|atRotRest 0x80)
      f64 ownerTimestamp     (sender UWorld::RealTimeSeconds; receiver orders by it)
      f64 worldTimeSeconds   (sender UWorld::TimeSeconds)
      [u8 movementMode] if 0x20   [f32 x,y,z] if 0x01   [u8 yaw] if 0x02 (b*1.40625°)
      [u8 vx,vy,vz] if 0x08 (v=(b-128)*19.68504)   [f32 angVel] if 0x10
```
(poc decodeSmoothSyncState / build0x02SmoothSyncState; movement.toml:203-211.)
status: **verified** (layout + the SmoothSync codec, byte-exact against pcap).
- **actor_kind values**: 0 = player (verified). Other kinds (NPC/mob) select a
  different actor-lookup path in FUN_14565FE00 — specific non-zero values **open**
  (only player, kind 0, is exercised in our capture).

### Behaviour (OBSERVED / OPEN)
- **Cadence**: the broadcast follows the moving entity's SmoothSync send rate
  (on-change, bounded by the pawn's NetUpdateFrequency 5 Hz, R-01) — the crowded
  captures carry thousands of 0x02 frames (2363 / 2739). status: **observed**;
  exact per-observer cadence vs per-sender not isolated → **open**.
- **Self-echo**: the own pawn is AutonomousProxy (client-authoritative SmoothSync),
  so the server is **not expected** to echo the player's own 0x02 back to itself;
  our single-client capture shows the own 0x02 as c2s only, no s2c self-echo.
  status: **observed (no self-echo)** — confirm with a 2-client capture/live.
- **Timestamp re-basing**: the blob's `ownerTimestamp` is the SENDER's world
  clock; the receiver orders states by it. Whether the official server forwards
  the sender's timestamp verbatim or re-bases it to server time on fan-out is
  **not decidable from a single sender** → **open** (needs a 2-client capture:
  compare the ts a viewer receives vs the mover's send ts). The poc currently
  stamps with its own `smoothSyncClock()`.
- **Written from server state, not forwarded (R-ARCH-6 / R-PROTO-9)**: the
  broadcast must be rebuilt by the server from the validated `Unit` state, never
  a forwarded client blob. The layout above is the field-level writer for that.

## For the Rust server (actionable)
- Push s2c 0x03/0x06 (name) when a remote player enters the viewer's 80 m AOI;
  open its UDP pawn (SimulatedProxy) for appearance/equipment; do NOT replicate
  its PlayerState (R-15). Multicast 0x29/0x02 on its equipment change and 0x09 on
  its state flips (blink) to observers.
- Broadcast 0x02/0x02 from the mover's server-validated SmoothSync state to each
  observer in AOI, actorKind 0 for players; cap at the pawn's update frequency;
  do not echo the owner its own movement.

## Open points → questions
1. Does the official server answer c2s 0x03/0x05 with a player list, or is remote
   discovery purely push via 0x03/0x06? (crowded-capture request/reply isolation,
   or 2-client live.)
2. The remote-actor removal message (TCP opcode vs UDP channel close / DestructionInfo).
3. 0x02 `actor_kind` non-zero values (NPC/mob/pet).
4. 0x02 timestamp re-basing on fan-out (verbatim vs server clock) and per-observer
   cadence — needs a 2-client capture.

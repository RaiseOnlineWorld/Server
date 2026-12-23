# R-05 + R-12 — Zone change (gate) + same-zone teleport / town return

Evidence: poc emulator RE (`server/components/zone-tcp-server.js`,
`docs/field-taxonomy-matrix.md`, `client-login-response-shape.md`,
`c2s-rpc-registry.md`, `PROTOCOL-SPEC.md`) + 4 captured teleport requests
(decrypted proxy captures, poc). Static + capture; no session keys.

## R-05 — c2s 0x05/0x03 TELEPORT_REQUEST layout (VERIFIED)
Decrypted from two zones' c2s captures (proxy 22000 + 26000), 4 requests total:
```
[0]   u8   opcode  = 0x05
[1]   u8   sub     = 0x03            (0x01 = s2c actor-init transform; see below)
[2]   u8   strFlag = 0x02            (short-string kind flag)
[3..4] u16 LE len  = 35
[5..]  len bytes   ASCII GATE GUID   "XXXXXXXX-XXXXXXXX-XXXXXXXX-XXXXXXXX"
```
- **The 35-byte string is a STATIC GATE GUID, NOT a per-session teleport token.**
  Evidence: across the 4 captured requests only 2 distinct strings appear — one per
  level the requests were sent from (each request carries the clicked gate of the
  player's current level); a repeated request from the same gate carries the same
  string; neither equals any `TeleportHash` in any s2c 0x01 LOGIN. The GUID is
  the `GateGUID` of the gate the player clicked in the level the player is in
  (corrected 2026-12-10, Phase 2 Task 9, K122: the Lunaskar request carries
  `GateActor_Child3_2` of `L_LunaskarKingdom`, the Death Valley request
  `GateActor_Child2` of `L_IsleOfConquest_Revize`; it is not baked into the
  destination level). The server looks the gate up by (level, GUID). It is UE's FGuid
  text form, which earlier made it look like a login TeleportHash — it is not.
  status: **verified**. (So the server maps gate-GUID → `map_gate` →
  `map_gate_destination`, not a token lookup.)

## R-05 — the handoff after the request
- **Cross-zone**: the client reconnects to the destination zone's port and logs
  in again with **0x01 LoginType 2** carrying `TeleportHash` (the login string is
  `?LoginType=2?MyUserId=…?SessionKey=…?TeleportHash=%s?MyHash=…?MySecondaryHash=…?MyClanId=…`,
  `client-login-response-shape.md:11`). Zone port = destination zone number; TCP
  cipher stream = zone-port + 20000 (poc zone-tcp-port-transform). status:
  **verified** (login shape) / **observed** (reconnect in the captures).
- **Same-zone** (gate destination in the same zone / LevelNumber 0): the
  connection is KEPT; the new world transform rides the normal s2c **0x05/0x03
  self actor-init** + 0x02 position the server already emits for the own pawn
  (poc zone-tcp-server.js:303-306). status: **verified**.
- **s2c 0x05/0x03 self-transform layout** (handler `MMOClient_Handle_0x05_ActorInitTransform`
  @0x145646CC0): `[op 0x05][sub 0x03][u64 actorId][f64 X][f64 Y][f64 Z][4×f64 quat][3×f64 scale]`
  (field-taxonomy-matrix 0x05/0x03). This is the message that places the own pawn
  — the prime candidate for the teleport arrival AND the correction (see R-04).
  status: **verified**.

## R-05 — BeaconTeleportUser / the s2c completion RPCs (OBSERVED / OPEN)
- `BeaconTeleportUser` is a server↔server beacon struct (`cat/udp/structs.toml`);
  the client-facing part is the reconnection (LoginType 2 + TeleportHash). The
  individual beacon fields (`TeleportError`, `PlayerSesIdx`, `ZoneKanalID`,
  `ZoneAdress`, `ZonePort`) are NOT seen client-side in our captures (beacon =
  world↔zone). `ZoneKanalID` is the channel target (see R-06/07). status:
  **open** — meanings must come from the SDK struct / Rust server's own portal
  code, not the client.
- Completion UI hooks (client): `MMOGameInstance_C.OnTeleportSuccess` /
  `OnTeleportWait` / `OnTeleportError(FString where)` (`bp-zone-entry-requirements.md:25`)
  — the client shows "Teleport Wait" while the old instance still holds the
  player (`facts.toml` teleport-wait). The server-side order
  (`TeleportUserSucces` / `ReloadZoneClinet` / `SetZoneName` / UDP close) is the
  world/portal sequence; our captures show the request + the reconnect, not the
  beacon messages. status: **open** — list as a live/sequence gap; replay the 4
  captured changes as an ordered sequence to pin the client-visible order.

## R-12 — same-zone teleport + town return
- **TownForce** = c2s RPC **7** (`c2s-rpc-registry.md:16`; `CharacterHelperComponent_C.TownForce`).
  Emulator records it as a stub. status: **observed** (RPC id) — the server-side
  checks + which start point are not decoded.
- **0x38 refusal**: handler `MMOClient_Handle_0x38` @0x1456420F0 (6-byte, the poc
  calls it `U8_U32_EVENT` / `OP_38_UNKNOWN_HINT`). The peer's guess is
  `town_teleport_reject` with reason codes; the 6-byte shape fits `[op][u8 reason]
  [u32]` but the reason enum is NOT decoded and 0x38 is **never captured**. status:
  **guessed** — reason codes need a live trigger or the client handler decode.
- Start point on arrival: `map_start_point` + `IsAlwaysSpawnTown` / `IsResetPosition`
  (`map_level_setting`) + RandomRadius (K98 O-3). status: **table-level** (data,
  not wire) — the chosen point is server logic; the wire just carries the final
  transform in 0x05/0x03.

## For the Rust server (actionable now)
- Accept c2s 0x05/0x03 exactly as above; resolve the 35-byte gate GUID via
  `map_gate` by (current level, GUID) (static per gate; repeated only between two
  versions of one map, map_gate.md decision 3). Enforce level range + gold cost (`teleport_gate`) and the click
  distance (K75) server-side; `Client_GateTeleportCostError` is the client's own
  cost-error path.
- Same-zone destination: keep the connection, emit s2c 0x05/0x03 self-transform
  (+0x02) with the new transform (RandomRadius around the start point), re-seed
  the speed anchor (K94 P7), refresh AOI.
- Cross-zone: final-save the old instance, then let the client reconnect to the
  destination zone with 0x01 LoginType 2 + a fresh TeleportHash; hold "Teleport
  Wait" until the old instance releases the player.

## Open points → questions
1. Client-visible order of the completion messages (TeleportUserSucces /
   ReloadZoneClinet / SetZoneName / UDP close) — replay the 4 captured changes as
   a sequence, or a live gate use through our server.
2. 0x38 refusal reason enum (never captured) — client-handler decode or a live
   refusal (e.g. town return where not allowed).
3. `BeaconTeleportUser` field meanings — SDK/portal-side, not client-visible.
4. `ClinetTravelZone` / `TeleportFinishServer` / `ClientCancelPendingMapChange`
   usage in the sequence (candidate RPCs, not yet tied to a captured frame).

## UPDATE 2026-12-10 (static) — 0x38 = TownTeleportReject (VERIFIED name + layout)
Decompiled the handler @0x1456420F0: **`MMOClient_Handle_0x38_TownTeleportReject`**
(the peer's guess was right). Wire: `[0]u8 0x38 [1]u8 flag (==0x01 to process)
[2]u8 reason [3..6]u32 value` → 6 bytes; when flag==1 the `{reason:u8, value:u32}`
pair is posted to a BP event (fn 0x145633f30) that shows the refusal. status:
**verified** (name + 6-byte layout + flag gate). The reason→string mapping is in
that BP/UI (not a native enum here); the `reason` byte is the selector and `value`
a threshold/param. OPEN: the reason-code values (BP/UI string table).

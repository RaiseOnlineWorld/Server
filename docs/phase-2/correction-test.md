# Correction candidates — live test (R-04, plan Phase 2 Task 37)

Which server message moves the owning client's own pawn? Task 22's correction and the teleport selector of Tasks 25/27 use the verdict recorded here.

Evidence before the test (`docs/phase-2/re/R-04-10-11-own-pawn-movement.md`; peer RE, `phase2-tasks-3-8.md` "Task 7"):
- The own pawn is AutonomousProxy with a client-authoritative SmoothSync, so it may ignore a server write.
- s2c 0x05 is what places the pawn at login, zone entry and teleport. Its handler calls `SetActorTransform`, plays `OnTpPlayerFx` for selectors 2 and 3, then teleports the owner's SmoothSync.

## The development command

`POST /cmd/dev_send_position` with `{"args":["<character>","<candidate>","<x>","<y>","<z>","<selector>"]}` (`crates/ro-server/src/dev_commands.rs`):

- **Where it runs.** Development mode with a loopback admin API only. It does not exist in production, and its handler refuses there at call time too. A loopback request needs no token.
- **Who it applies to.** It works on any account; GM mode plays no part (K131: a full GM's moves, authority 0, are logged, never corrected, GM mode on or off).
- **Audit.** Every call writes one `admin:` audit line.
- **Candidates:**

| Candidate | Offered | Message | Notes |
|---|---|---|---|
| `transform_0x05` | yes | s2c 0x05 `actor_init_transform` | target location; the player's current facing as a quaternion; scale 1; the given selector byte. The server also places the unit at the target with `server_set_position` (K94 P7, Task 22), as a real correction or teleport would: the speed anchor and the move history restart there and the motion baseline resets, so the client's next moves are measured from the target. Coordinates must be within ±1 048 576 cm (guessed world bound; every world-map point is within ±868 909 cm). A character without a zone TCP connection is refused: nothing is sent and its server position is unchanged. |
| `facing_0x02_01` | no | s2c 0x02/0x01 `position_set_facing_yaw` | its fields resolve, but the catalog has no frame kind for it yet (Task 15); not coded until then |
| `client_adjust_position` | no | UDP `ModularPlayerCharacter_C.ClientAdjustPosition` (engine) | its 8 parameters have meanings since Task 16b (from the UE 5.8.2 `ACharacter::ClientAdjustPosition` source; index 27 in the build layer). Not offered yet: the pawn channel does not send it, and Task 37 Step 3 decides whether it is the correction carrier |
| `multicast_reset_location` | no | UDP `ModularPlayerCharacter_C.MulticastResetLocation` (pawn multicast, index 216; `SetLocation: struct:Transform`) | Task 16b gave `SetLocation` and `Transform` meanings, but the meaning comes from the RPC's name only and the index 216 is `guessed` (registered). Not offered until the index is confirmed (net-cache dump or Task 37 steps E–G) |
| `client_set_location` | no | UDP `MMOPlayerController_C.ClientSetLocation` (engine client RPC, index 12, reliable; `NewLocation: vector`, `NewRotation: rotator`) | Task 16b gave both parameters meanings (engine `APlayerController::ClientSetLocation`), but the index 12 is `guessed` (registered). Not offered until the index is confirmed (net-cache dump or Task 37 steps E–G) |

- **Answer:** `{"sent", "character_id", "actor_id", "selector", "target", "server_position_set"}`.
- **What records the test.** The development wire log records the s2c message and the client's following c2s 0x02 moves (K120).

## Script (user session, peer watching the pawn)

**Roles:**
- **User:** plays the client on a normal account (not GM).
- **Controller:** sends the commands and reads the server log and the wire log.
- **Peer:** reads the pawn read-only with UE5CEDumper: `read_pose` / `read_movement` on the local pawn (the `ModularPlayerCharacter_C` location), and `NativeCharacterMovementComponent` if needed. The peer never writes.

1. **Start.**
   - Start the server: `scripts\start.bat development`. The wire log is always on in development (cd1d2ef, K120).
   - The user logs in, enters Dorion, and stands still on open flat ground away from NPCs.
2. **Character id.** `Invoke-RestMethod http://127.0.0.1:9130/sessions`, then take `character_id` of the user's session. (`GET /sessions` is the admin view `View::Sessions`, registered by `register_admin` in `crates/ro-server/src/wiring.rs`.)
3. **Baseline.**
   - The peer reads the pawn location `P0 = (x0, y0, z0)` and the yaw.
   - The controller notes the last c2s 0x02 position in the wire log. With the user standing still it equals `P0` to within 1 cm (the client sends f32 positions; `P0` is read from the same pawn). If the user moved after the last state, the gap is at most one move: about 90 cm, the run cap of 450 cm/s (R-10) times the 0.2 s between states at the 5 Hz update rate (R-01).
4. **Step A, 0x05 selector 1**, 5 m along +X:
   ```powershell
   $admin = 'http://127.0.0.1:9130'
   $body = @{ args = @('<character>','transform_0x05',"$($x0+500)","$y0","$z0",'1') } | ConvertTo-Json
   Invoke-RestMethod -Method Post "$admin/cmd/dev_send_position" -ContentType application/json -Body $body
   ```
   - **Peer:** reads the pawn location right after, and again after 2 s. Did it jump to the target and stay, snap back, or not move at all?
   - **User:** reports what the screen shows: a jump, a smooth slide, nothing, or the teleport effect. The user does not move during this.
   - **User then walks** forward for 3 s and stops.
   - **Controller:** reads the wire log. Do the next c2s 0x02 positions start at the target or at `P0`? In the server log, are there `move refused` lines? A client that kept `P0` is refused as too fast, because the server's unit is now at the target.
5. **Re-align if needed.** If step A did not move the pawn, the server and client disagree now.
   - The user logs out and back in. The final save holds the target, so the login places the pawn there.
   - Re-read `P0`.
6. **Step B, 0x05 selector 3**, 5 m along +Y from the current position. Same command with `"$x0","$($y0+500)","$z0",'3'`, and the same observations as step A. The teleport FX (`OnTpPlayerFx`) is expected to play for selectors 2 and 3.
7. **Step C (optional), 0x05 selector 2**, 5 m along −X. Same command with selector 2, same observations.
8. **Step D, the same selector as the one that moved the pawn**, 30 m away. Does a longer jump behave the same way, and does the client stay there?
9. **Record** each step in the verdict table below:
   - the time;
   - the peer's position reads (before, right after, after 2 s);
   - the user's screen report;
   - the wire-log line numbers of the client's next moves;
   - any `move refused` lines.

   No session key or ticket goes into the record (R-SEC-1).

**Not tested yet:** `facing_0x02_01`, `client_adjust_position`, `multicast_reset_location` and `client_set_location`. They are not offered until the catalog resolves them (Tasks 15/16).

**Later steps E–H, once offered.** The same observations as step A, 5 m from the current position each time, re-aligning by relog after a candidate that did not move the pawn:

| Step | Candidate | Selector argument |
|---|---|---|
| E | `client_set_location` | its meaning comes with the catalog |
| F | `multicast_reset_location` | its meaning comes with the catalog |
| G | `client_adjust_position` | its meaning comes with the catalog |
| H | `facing_0x02_01` | 0 (a turn without a move: does the pawn turn and stay?) |

The engine RPCs work on the CharacterMovement and controller side, so they may move the pawn even if the SmoothSync owner ignores 0x05. They are the fallback if no 0x05 selector moves it.

## Verdict

*(Pending: filled in from the live session.)*

| Step | Candidate | Selector | Pawn moved (peer) | Stayed after 2 s | FX (user) | Client's next moves from | Refused moves |
|---|---|---|---|---|---|---|---|
| A | transform_0x05 | 1 | | | | | |
| B | transform_0x05 | 3 | | | | | |
| C | transform_0x05 | 2 | | | | | |
| D | (moving one) | | | | | | |
| E | client_set_location | | | | | | |
| F | multicast_reset_location | | | | | | |
| G | client_adjust_position | | | | | | |
| H | facing_0x02_01 | 0 | | | | | |

**Decision for Task 22 / Tasks 25–27:** *(pending)*

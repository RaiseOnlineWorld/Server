# Phase 2 E2E-C: thirty minutes, live correction, social reconnect, skill bar (Task 32)

> **Accepted by the user on 2026-12-11 (K135):** E2E-C counts as completed. The user tested most steps in the E2E-A rounds and in their own play and accepts the open steps below without a separate session; the connection-loss tests stay deferred to the final phase.

Status: **not run**. The user deferred the connection tests to the final phase (E2E-A round 3,
items 14 and 15: network drop and restart with clients in game). Steps 1, 2 and 4 can join the final
session of E2E-B (`docs/phase-2/e2e-b.md`).

Brief: Task 32 (spec section 17, Phase 2 criteria 2 and 5–7, K108, K113 Q8). Evidence as counts only
(R-SEC-1, K125). Check log rotation and free disk before and after the run (T32-1).

## Already covered (indirect evidence only)

- No full 30 minute run exists. The four E2E-A rounds were short sessions (round 1: 7 minutes).
- Normal play in rounds 3 and 4 gave no `SpeedExceeded` refusal for non-GM movement after the Task 22
  fixes (90 m walk-away and walk-back OK, no pullback while walking). That is not the 30 minute pass
  criterion.
- A full GM is never corrected (K131, round 4 OK).
- The live correction is covered by code and tests only (Task 37 development correction candidates,
  Task 22 correction carrier s2c 0x05 selector 1; R-04 live test pending).
- The skill-bar save (RPC 304, Task 11, merged 854382f6) has database and unit tests; no live check.
- The social reconnect fix (lenient request target, Task 30, G-P2-14) is unconfirmed: it needs a
  restart with clients in game.

## Open checklist

1. **Thirty minutes** with both clients: walk, run, gates, town return, channel change. Pass: zero
   `SpeedExceeded` refusals and zero corrections for normal play, no kick, no `NMT_Failure` or close
   reason except the users' own. Use a non-GM character (a GM is exempt, K131), or count only the
   non-GM one.
2. **Live correction:** the admin sets `speed_limit_override` for PC A's (non-GM) character below its
   run speed (development only); PC A runs; the server refuses and corrects; the user reports the snap
   back; the override is removed; the log shows the violations and corrections and no kick.
3. **Social reconnect** (final phase): with both clients in game restart the server; both chat sockets
   reconnect without `invalid URI` (or as the documented client behaviour); chat works again after
   re-entry. Closes G-P2-14.
4. **Skill bar:** edit the bar, log out and in, restart the server, log in: the edited bar is back.

## Result

Not yet run. The final session fills this section.

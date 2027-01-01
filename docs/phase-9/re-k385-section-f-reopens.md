# K385 section F — never_sent/refused rows that ARE on the wire (2026-12-27)

Ran `compare_catalog.py` (phase-9-ahead catalog, G13's section F = `reopened`) over all official
sessions, build-matched (drop-all-MERGED=12-17; session/drops/backup 12-25&12-26=12-23). Section F
flags a catalog row marked `never_sent` or a `refusal` that nonetheless appears in a recording **in
the record's own direction** → the recording reopens the row (K370(1)). **4 distinct rows reopened.**
Values are masked (counts/sizes/times only, R-SEC-1); no player data, no addresses.

## The 4 reopened rows
1. **`rpc:MMOPlayerController_C.ClientFlushLevelStreaming`** — marked **never_sent (K320)**, seen **s2c**
   in **every** recent session (drop-all-MERGED 3×, session-1226 5×, backup-1226 5×, session-1225 4×,
   drops-1225 1×; size 0). Stock UE level-streaming control: the **server does send it**.
2. **`rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus`** — marked **never_sent
   (K320)**, seen **s2c** in every recent session (same counts; size 1). Stock UE level-streaming
   status push — **server sends it** (paired with #1, during zone/sublevel transitions).
3. **`rpc:MMOPlayerController_C.ServerSetSpectatorLocation`** — marked **refusal (K363)**, seen **c2s**
   once per 12-25/12-26 session (size 213, early — at 18:12:31 / 19:04:32 / 02:17:36, i.e. the
   loading/spectator phase). Stock UE spectator RPC: the **client does send it** once at session start.
4. **`rpc:CharacterHelperComponent_C.TownForce`** — marked **refusal (K219)**, seen **c2s** once in
   drop-all-MERGED (21:37:04, size 0). A town-recall request the **client does emit**.

## What this means
- **K320 "never_sent" is wrong** for the two level-streaming RPCs (#1, #2): the official server sends
  stock-UE level-streaming control to the client in every session. A functional server is expected to
  (zone/sublevel streaming). → reopen both as **s2c, server-sent** (stock engine; size 0 flush + size-1
  status).
- **K363 refusal** on `ServerSetSpectatorLocation` (#3) and **K219 refusal** on `TownForce` (#4): the
  client **does** send these c2s, so the "refused / not offered" verdict was premature for the *send*
  side. The server may still ignore/authorize them, but the rows are live on the wire → reopen as
  **c2s, client-emitted** (spectator-location once at load; TownForce = town recall). Semantics of the
  server's handling stay open (server-authoritative), but the row is no longer "never".

## Tooling note (flag to G13, not fixed here)
The **phase3-1212** session (build layer **2026-12-04**) could not be tallied — the reader throws
`KeyError: 'handle'` in the layout decode for that build (12-04 layout schema lacks the `handle` key
the reader now expects). So the 12-12 phase-3 official capture is **not** covered by this run. Not my
tool to patch (capture-inventory/drop-tables = G13); flagged. The five 12-22/25/26 sessions
(builds 12-17 / 12-23) tallied clean and are the basis above.

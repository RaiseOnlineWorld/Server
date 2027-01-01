# K385 section F — phase3-1212 session (tool fixed): no NEW reopen (2026-12-27)

Re-ran section A–F on the **phase3-1212** official session (12-12, build layer 2026-12-04) now that
the `KeyError: 'handle'` reader bug is fixed on phase-9-ahead (a0484fd1c — fields with no handle are
counted, not fatal). The session tallied clean. Supplements `[[re-k385-section-f-reopens]]`. Masked
values only; no player data.

## Result
- Section counts: A=0, B=2, C=2, D=7, E=312, **F=1**.
- **Section F (1), not a new row:** `rpc:MMOPlayerController_C.ServerSetSpectatorLocation`
  (refusal K363, c2s) — **6 times, size 197..213, 17:36:11 to 18:07:31**. This is the **same** row
  already reopened from the 12-25/12-26 sessions in `[[re-k385-section-f-reopens]]`.
- So phase3 adds **no new reopen** — but it **reinforces** `ServerSetSpectatorLocation`: the client
  sends it c2s on the **old 12-04 build too** (6× here vs 1× per recent session), so it's a long-standing
  client behavior, not a recent artifact. Still **reopen** (don't refuse under K363).
- The two level-streaming reopens (`ClientFlushLevelStreaming` / `ClientUpdateMultipleLevelsStreamingStatus`,
  K320) did **not** appear in phase3 F — expected, the 12-04 build layer's class indices differ and the
  12-12 session may predate that server behavior; they remain reopened on the strength of the five
  12-22/25/26 sessions.

(The combined background job was memory-reaped by the harness *after* this tally + the compare wrote
out, so the result is complete; no rerun needed.)

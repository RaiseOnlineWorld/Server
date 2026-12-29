# NMT CloseReason + the NMT control set seen on the wire (2026-12-27)

Source: `capture_tally` over `official-drop-all-MERGED.pcapng` (12-22, build-layer 2026-12-17), run through
capture-lock; the tally keeps only kinds/counts/sizes/times (values masked, R-SEC-1/K125), so exact strings
are not quoted. Catalog NMT map from `catalog/udp/nmt.toml`.

## NMT CloseReason (id 23)
- **NMT id 23 = `CloseReason`** (UE `NMT_CloseReason`), carries a single field **`Reason`**.
- In the 12-22 recording: **s2c, count 3** (once per zone session across the 3 sessions), **fixed 200-bit
  payload** (~25 bytes), sent **at each session's end** (timestamps late in each session: 21:07:55 … up to
  21:56:13). `layout: reads` — the catalog layout fully consumes it.
- **Meaning / when:** the server sends `CloseReason` to the client **just before it closes the
  net connection**, carrying the UE close-reason chain (the `ENetCloseResult`/FString reason list). In
  RiseOnline the graceful closes are the connection teardowns at **zone/channel transition and logout** — the
  3 fires = the 3 session ends in this recording. It is the stock UE `NMT_CloseReason`, not a RiseOnline
  custom record; the `Reason` payload is the engine FString reason, whose literal text is **recording-only**
  (the tally masks values), but it is the standard close-reason chain, not a game enum.
- **Phase 9:** emit `NMT_CloseReason` (id 23) s2c carrying the `Reason` FString immediately before closing
  the connection on zone/channel change and logout.

## Which NMTs the official server actually sends (bonus for the G12 NMT row)
NMT control messages present in the 12-22 session (each 3×, once per session):
`Hello(0, c2s)`, `Welcome(1, s2c)`, `Challenge(3, s2c)`, `Netspeed(4, c2s)`, `Login(5, c2s)`, `Join(9, c2s)`,
`CloseReason(23, s2c)`. (id 5 Login shows `type not resolved` — its UniqueId/URL payload isn't in the
catalog layout; expected for the login handshake.)

NMTs **NOT** seen in this normal play session: **`Failure(6)`, `NetGUIDAssign(18)`, `SecurityViolation(19)`,
`GameSpecific(20)`, `DestructionInfo(22)`.** So in a clean session the server sends none of these —
`Failure`/`SecurityViolation` are error/kick paths, `NetGUIDAssign`/`DestructionInfo` are
replication-edge cases, `GameSpecific` is unused here. Confirming *when* each of those fires needs a capture
that triggers them (error/kick/edge) — **recording**-gated for the G12 row.

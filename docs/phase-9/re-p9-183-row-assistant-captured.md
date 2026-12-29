# RE: P9-183 (G-P4-130) — the ROW Assistant IS captured (2026-12-22), 0x83 decoded

Offline capture decode of the official 2026-12-22 session (zone-TCP stream on port 27000,
decoded with the solved zone cipher). Only derived numbers here — no capture bytes, no keys.

## Finding

The original row said "A running ROW Assistant was never captured: all four official starts were
refused (no premium)." That is **out of date**. The 2026-12-22 official session **does** contain a
running assistant: the s2c zone-TCP record **0x83 `player_helper` (ChangePlayerHelper)** appears
**42 times** in the session.

Decoded 0x83 form (16-byte header + strings; 85 bytes observed):
- `op = 0x83`
- `flag : u8` — **alternates: 21 frames flag=1, 21 frames flag=0** across the session (the assistant
  state toggling on/off, i.e. paired start/stop or an on/off heartbeat pair).
- a **time string** (length-prefixed, 19 chars) carrying the helper's time — its value is the
  capture-day timestamp form `YYYY.MM.DD-HH.MM.SS` (the 2026-12-22 session time). (This is the
  "12m left"/helper-time field; see `[[re-speed-blink-rowa-skillbar]]` which earlier read the
  helper design placeholder — here the official server actually sends 0x83 with a real time.)

## Resolution

P9-183 is settled from the capture: the ROW Assistant **was** observed running on the official
server (2026-12-22), carried by s2c 0x83 `player_helper`, 42 frames, with an on/off flag (21/21)
and the helper time string. This matches the 2026-12-28 sweep note ("the 2026-12-22 recording
holds a running assistant, 0x83 and ChangePlayerHelper, K368(4)"). The earlier "never captured /
all starts refused" premise no longer holds. The exact 0x83 field map (the two id fields in the
header before the time string, and whether flag=1 is start vs a running tick) is a refinement for
the RE peer's 0x83 decode; the running-assistant question itself is answered: **yes, captured**.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

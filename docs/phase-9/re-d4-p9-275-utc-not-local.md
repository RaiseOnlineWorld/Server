# D-4 / P9-275 — does the client convert PunishmentEndAt / sign-in times from UTC to local? (2026-12-25)

**Answer: No. The client renders these times in UTC; it has no unix→local-time
conversion.** No player data.

## Evidence — only UTC converters exist

The client's complete set of unix-timestamp → datetime helpers (live object scan):

- `MMOGetUnixTimeStamp` — current unix time (no conversion).
- **`MMOGetUTCFromUnixTimeStamp`** — unix → **UTC** datetime.
- `GetUnixTimeStamp` / **`GetUTCFromUnixTimeStamp`** (sibling on another class) — same, UTC.
- Engine `FromUnixTimestamp` / `ToUnixTimestamp` (`DateTime` library) — these are UTC-based
  and carry no timezone offset.

There is **no `…LocalFromUnixTimeStamp` / `…ToLocalTime` variant** anywhere in the client,
and no timezone-offset arithmetic around these calls — so a unix timestamp from the server
is only ever turned into a **UTC** datetime for display.

## Where it bites

- **PunishmentEndAt**: `ModularPlayerCharacter_C.GetPunishmentMessage` converts
  `PunishmentEndAt` (unix) via `MMOGetUTCFromUnixTimeStamp` when it is > 0, so a ban's end
  time is shown in **UTC**, not the player's local time (see
  `re-p9-140-verifyrank-punishment.md`). When `PunishmentEndAt == 0` no time is shown
  (permanent).
- **Sign-in / other server times**: the same UTC helper is the only unix→datetime path, so
  daily-sign-in and other server timestamps the client formats are likewise **UTC** — there
  is no local-time code path for them to use.

## Conclusion

The client does **not** localise `PunishmentEndAt` or sign-in times; it displays them in
UTC. If local-time display is desired it is not implemented client-side (would need a new
converter). This matches the absence of any local-time helper in the binary.

**Method:** live object scan of the client's time-conversion functions; cue4parse Kismet of
`GetPunishmentMessage` for the call site. No player data, no addresses, no keys.

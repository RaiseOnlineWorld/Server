# K359 — lucky-draw capture sweep + U10 reconciliation (2026-12-26)

Searched **every** capture and the proxy lucky-draw logs for the lucky-draw transaction (details, ticket
purchase, prizes) the user described as varying per event ("her girdiğimde farklı biletler satılıyordu").

## Method
`ro-pcap walk-zone` over all 26 pcaps in `captures/` — 12-06 (full-proxy, proxy), 12-10 (proxy), 12-12
(phase3-official, phase3-anvil), 12-22 (official-drop* all variants: drop, drop-all×2, drop-backup,
drop-udp, drop-udpmine, MERGED), 12-25 (official 18:08, drops 18:51, 19:20), 12-26 (session, backup,
session-cont), and session1/2/3-game — grepping for any `*LuckyDraw*` RPC and any
Participate/BuyTicket/JoinLucky/EnterLucky RPC. Both ro-pcap builds (p5-1701 and b1701-test2g) carry
`GetLuckyDrawDetails` in their catalog, so a hit would surface.

## Result: zero lucky-draw RPCs on the zone UDP, in any capture
**No `LuckyDraw` RPC and no ticket-purchase RPC appears in any of the 26 captures.** The 18:08 session
(`official-20261225-180854`, which spans 18:08→18:50 and so covers the ~18:24 lucky draws and the ~18:29
bingo) has the bingo RPCs (`Client_GetBingoTicketData`, `Server_GetBingoTicketInformation`) but **no
lucky-draw RPC at all**. The proxy `logs/pcap/luckydraw-*.jsonl` files (16 of them) are all **0 bytes**.

## Conclusion — the lucky-draw transaction is socket.io/TLS, not zone UDP
The lucky-draw details fetch, ticket purchase and prize payout ride **socket.io over TLS**, not the zone
UDP stream (consistent with re-p9-lucky-bingo-rpc.md's own note that "the join action (buy/enter) is
likely socket.io/TLS"). So the per-event price / entry item / prizes / limits / times the user saw are
**not recoverable from the held captures** (the zone pcaps don't carry them, and the socket.io logs that
would are empty). U10 (price & prizes) stays open pending a socket.io/TLS decode of a live purchase.

## Reconciliation of the two docs
- `9536cc823` ("the lucky-draw calls are not in the official capture") is **correct**.
- `re-p9-lucky-bingo-rpc.md`'s "6× GetLuckyDrawDetails on the zone UDP" **does not reproduce** against any
  held capture with either build. The likely source of the 6 is `CharacterHelperComponent_C.ClinetGetStatus`,
  which fired exactly 6× (s2c) in that same 18:08 session — a get-status/get-details mis-attribution. The
  errType refusals it cites (`Client_ObjectEventLogMessage`) are real and do ride the zone UDP; the
  lucky-draw details themselves do not. (That doc corrected below.)

## Known shape (SDK, not values)
`LuckyDrawSettings` (0x68) is the details payload the socket.io call would carry: `MaxParticipants`,
`ActiveParticipants`, `PerPlayerMaxTicket`, `MaxWinnerCount`, `EventStartTime`/`EventEndTime` (Unix UTC s),
`DurationTime` (s), `Participants[]`, `RequiredItems` (the ticket cost = entry item/count),
`WinnerRewardsArray[]` (the prizes), `EventSerial`. The per-event values populate these fields; capturing
them needs the socket.io/TLS path decoded (the empty `luckydraw-*.jsonl` must actually record a session).

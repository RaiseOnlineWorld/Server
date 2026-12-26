# Batch 1c/1d — Lucky draw (P9-131) + Bingo (P9-128) RPCs (official 17.0.1) (2026-12-25)

From the official 17.0.1 session (user opened lucky draws ~18:24 and bingo ~18:29). SocialSystemComponent_C
over the zone UDP; signatures from the Ingame_1701 dump. No ids/names/IPs.

## 1c — Lucky draw (P9-131)
- **`GetLuckyDrawDetails(IsRefresh : bool)`** — fetches/refreshes the draw details (6× in the session as
  the user opened several draws; IsRefresh toggles the refresh).
- **Join refusals ride `Client_ObjectEventLogMessage(errType : enum u8)`** (s2c) — the shared event-log
  refusal carrier. 8 ObjectEventLogMessage were captured across fishing/lucky/bingo with **≥3 distinct
  errType values** (the "required materials missing", per-draw different reasons the user saw). The exact
  errType code per draw is the p5-1701 catalog decode (errType enum is not named in the Ingame_1701 SDK
  dump; raw-bunch hand-decode of the 1-byte enum is unreliable because of the FieldNetIndex header
  packing). The join action itself (buy/enter) is likely socket.io/TLS; the zone-observable parts are the
  details fetch + the errType refusals.

## 1d — Bingo (P9-128)
- **`Client_GetBingoTicketData(BingoResultInfo : struct BingoEventTicketGenerateResultInfo[112 B])`**
  (s2c) — the bingo ticket/board status (2× in the session; a 112-byte struct = the generated ticket
  result / board state).
- **Join refusal** also rides `Client_ObjectEventLogMessage(errType)` (the user "opened the bingo screen
  but could not join" → an errType refusal).

## Net
Both lucky draw and bingo are UE-RPC flows on SocialSystemComponent_C over the zone stream (not
socket.io). The shared refusal mechanism is `Client_ObjectEventLogMessage(errType : enum u8)` — the same
carrier as the fishing "Equipment Error"/"Bait not found." (those are the FText `Client_PossesFishMessage`,
distinct; the enum errType is the compact code path). Exact errType codes = catalog decode; I can extend
the dumper to print decoded params if the per-code values are needed.

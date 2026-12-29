# G4 — GiftWidget: when it is sent (2026-12-27)

Follow-up to [[re-g3-g4-luckydraw-spinboard-gifts]] (which gave the record shape). Decoded the single live
`MMOPlayerState_C.GiftWidget` from the capture inventory + a walk-zone timeline pass (output kept local;
texts/names are tool-masked by R-SEC-1 and redacted here).

## Where / when
- The record is in **`official-session-20261226-021003`** at **02:27:20** (NOT `official-20261225-180854`;
  the "lucky draw ~18:24" guess was a different session). One `s2c` call, **775 B**.
- walk-zone timeline of that session: the player traveled Dorion 4 → Dorion 1 → **`LandOfDespair-15000`**
  (zone 15000, `ZoneKanalID 5` — an **event zone**, entered ~152 s) and was teleported back out to Dorion 1
  at **766 s**. 02:27:20 ≈ ~740 s into the session — i.e. **GiftWidget fires at the end of the
  LandOfDespair event, just before the teleport out.**
- So GiftWidget is the **event-room result gift window**, consistent with its own fields (a winner + a reward
  list). It is NOT the lucky-draw payout.

## Record (shape from the bp-dump, [[re-g3-g4-luckydraw-spinboard-gifts]])
`MMOPlayerState_C.GiftWidget` (`FUNC_NetClient | NetReliable`, s2c):
`WinnerText`(FString) · `Description`(FString) · `Gift` = `TArray<EventGift>` · `RoomType` = enum `RoomType`.
`EventGift` = `{int32 ItemId; FString ItemName; int32 Count; int32 Duration; int32 ExpirationTime; uint8 bFlag}`.

So at an event room's conclusion the server sends the client: the **winner's name** (`WinnerText`), a
**description** line, the **reward gift list** (`Gift[]` of `EventGift` — item id/name/count/duration/
expiry/flag per gift), and the **`RoomType`** (which event-room type) to drive the result window.

## Values — tool-masked / recording
The sanitizing capture tools emit text only as length (R-SEC-1) and `WinnerText` is a player name (PII), so
the literal `WinnerText`/`Description` are not extracted here. `RoomType`'s enum value and the `Gift[]` item
ids would come from a catalog-resolved decode (my ro-pcap build's layout showed "type not resolved" — it
predates the EventGift catalog fill) or from live reflection; mark those exact values **recording/live**. The
"when" (event-room result in LandOfDespair-15000) and the record semantics are settled.

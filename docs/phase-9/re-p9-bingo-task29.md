# Phase-9 / Phase-7 Task 29 — Bingo card (B1–B7), from the live in-world client (2026-12-24)

Peer rows B1–B7 (the bingo the user pressed in game). Live reads on our dev server (client 17.0.0, DLL
build 3794, in-world) + the decrypted item table. `Client_GetBingoTicketData`/`OnGetBingoTicketData` is
on `SocialSystemNativeComponet`; the card it carries is the struct **`BingoEventTicketGenerateResultInfo`**
(the "ticket generate result"), decoded here. No writes, no player/character data.

## The card struct (live `read_class`)
```
BingoEventTicketGenerateResultInfo (112B):
  BingoEventRowData Row1 @0, Row2 @24, Row3 @48      // three rows
  SpecificColorInfo TicketBGColor @72                // {float R,G,B}
  bool  Status  @84
  uint8 RetCode @85                                  // EBingoRetCodeFromNodeServer
  TArray<ExchangeRewardItemInfo> rewards @88         // the reward items
  int32 DrawTicket @104
BingoEventRowData (24B):
  TArray<BingoEventRowNumberInfo> Numbers @0
  int32 RewardTime @16
BingoEventRowNumberInfo (8B):
  int32 Number @0
  int32 RegisterTime @4
SpecificColorInfo (12B): float R@0, G@4, B@8
EBingoRetCodeFromNodeServer: RET_FETCH_DATA_SUCCESS 0, RET_INVALID_FETCH_DATA 1, RET_FETCH_DATA_ERROR 2,
  RET_BINGONUM_SET_SUCCESS 3, RET_BINGONUM_SET_FAILED 4, RET_REGNUM_REGISTER_ERRORED 5,
  RET_REGNUM_FETCH_FAILED 6, RET_INVALID_ACCOUNT_ID 7, RET_REGNUM_REGINSERT_ERRORED 8, RET_INSERT_FAILED 10,
  RET_SUCCESS_AND_GIVE_REWARD_ROW1 11, ROW2 12, ROW3 13, RET_BUY_DRAW_TICKET_STATUS_ERRORED 14,
  _FAILED 15, _SUCCESS 16, _NOT_COMPLETED_ROW 17, _ALREADY_BUYED 18,
  RET_DEFAULT_STRUCT_VALUE 100, RET_DEFAULT_VALUE 101, RET_MAX 102
```

## Answers

**B1 — `TicketBGColor` (SpecificColorInfo).** It is **`{float R, G, B}`** and a **card-level** field (offset
72 of the card result; one per card, NOT inside `BingoEventRowData`, so not per-row and not per-number).
The server fills it when it generates the card. So at the struct level the colour **depends on the card**,
not the row or the player; it is almost certainly a **per-card-theme/season** value (the 17.0.0 bingo art is
themed per card: `Xmas2026/T_Xmas26_CardAyazAta`, `CardBounty`, `CardSnowman`). The client struct cannot
prove season-vs-random; the official 2026-12-22 card's captured `R,G,B` identify which themed colour it was
(a fixed theme colour, not a per-player value).

**B2 — `DrawTicket` (i32).** Card-level i32 @104 tied to the **buy-draw-ticket-after-bingo** flow
(`Server_BuyDrawTicketAfterBingo`, ret codes `RET_BUY_DRAW_TICKET_*` 14–18). It is a **count/availability of
draw tickets** the player earns by completing bingo rows — **not** a unique per-card ticket id. The widget's
"Ticket Number: {TicketID}" text, if bound to this field, is therefore showing the **draw-ticket count**, not
an identifier. (The card struct has no separate unique-id int; `DrawTicket` is the only candidate.) The
official card's value is the count it carried at capture time.

**B3 — `RegisterTime` and `RewardTime`.** Both are **i32**. `RegisterTime` is **per number**
(`BingoEventRowNumberInfo.RegisterTime` @4) — set when that number was marked/registered; `RewardTime` is
**per row** (`BingoEventRowData.RewardTime` @16) — set when that row's reward was granted. Non-zero = set, as
the peer noted; the value itself is a **timestamp in an i32** — i.e. **seconds** (an i32 holds Unix epoch
seconds through 2038). If the official 2026-12-22 card carried a value near 1.7×10⁹ it is **Unix epoch
seconds (server time)**; a small value instead would mean a relative/day offset. The struct alone fixes the
unit (seconds, i32) and role (per-number register time / per-row reward time); the epoch is read off the
peer's captured value.

**B4 — does row n give reward n?** **Yes.** The card has `Row1/Row2/Row3` and a card-level `rewards` array
(`ExchangeRewardItemInfo`), and the server's success codes are **`RET_SUCCESS_AND_GIVE_REWARD_ROW1` (11),
`ROW2` (12), `ROW3` (13)** — one completion code per row, each granting that row's reward. So completing row
n grants reward n (rewards[n-1]).

**B5 — how a player's card is made.** **Per account**, not per character: the server keys bingo by account
(`RET_INVALID_ACCOUNT_ID` 7 is a defined failure), and `Server_GetBingoTicketInformation` /
`Server_RegisterBingoNumberCoupon` are account-scoped. The card is **server-generated** (the struct is a
"TicketGenerateResult"), with the numbers chosen server-side, and it is **per season** (the "2027" tag /
Xmas2026 assets). **Whether the card exists before the first `Server_GetBingoTicketInformation` is
server-only — the client cannot tell** (it only ever sees the card the server returns to the fetch). So that
sub-question is official/server-side; stated as such.

**B6 — no event running.** The answer struct carries **`RetCode = RET_DEFAULT_STRUCT_VALUE (100)` or
`RET_DEFAULT_VALUE (101)`** (the uninitialised/default codes) with **`Status = false`**; a real fetch failure
instead yields `RET_INVALID_FETCH_DATA (1)` / `RET_FETCH_DATA_ERROR (2)`. The widget shows the card only on a
success/reward code (0, 11–13); on a default/non-success code it renders no active card (nothing to show).
So "no New Year event" → default code 100/101 + Status false → empty/closed bingo.

**B7 — is a number coupon's number the item's `Duration`?** **No.** In the decrypted item table, item
**800655000 = "Bingo Chips (2027)", Kind 225, Duration = 100**, and the whole chip family
**800651000–800655000 all have Duration 100** (a uniform constant). So the item's `Duration` is **not** the
bingo number (it is not 86 and it does not vary per number). The registered number lives in
**`BingoEventRowNumberInfo.Number` (i32)**, not in the item. If the official card showed `Duration 86` on an
item *instance*, that is an instance-level remaining-uses/charge value of the chip stack, not the registered
number — the number is `Number` in the card struct. (Worth the peer re-checking the "86": the static base
Duration is 100.)

---
Rows ticked: B1, B2, B3 (unit/role fixed; epoch from the capture), B4, B5 (client-answerable part; pre-fetch
existence = server-only), B6, B7. Evidence: live `read_class`/`read_list_enums`/`read_function_props` on pid
22396 (build 3794) + `ITEMEXT_22.jsonl`. No network addresses, no player/character data, no keys.

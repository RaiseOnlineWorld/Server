# P6 clan — structs, rights, grade (reflection-answerable parts, 2026-12-23)

The reflection/enum half of the P6 clan items (P6-R4/R6/R7). The Socket.IO JSON keys and
server result codes (P6-R2/R3, R5 codes) are the social-capture domain — noted at the end.

## Clan structs (SDK header)  [verified]
**`ClansDataStruct`** (the clan object the client holds):
`Name`:FString@0x08, `MOTD`:FString@0x18, `Leader`:int32@0x28, `ViceChief_1`@0x2C,
`ViceChief_2`@0x30, `ViceChief_3`@0x34 (the three assistant slots, char ids),
`Ranking`:int32@0x38, `Points`:int32@0x3C, `ClanPointFund`:int32@0x40, `CapeIconLen`@0x58,
`AllianceID`:int32@0x68, `PremiumType`:int32@0x6C.
**`ClansInfoStruct`**: `ID`@0x00, `Flag`:uint8@0x04 (= EClanTypeFlag, the clan grade),
`Name`@0x08, `MOTD`@0x18, `Leader`@0x28, `ViceChief_1/2/3`@0x2C/0x30/0x34, …

## P6-R6 — ClinetGetGuildMemberInfo Points / ClanPointFund / Flag  [verified]
* `Points` = clan points (int32 @0x3C of ClansDataStruct).
* `ClanPointFund` = the clan's point fund/bank (int32 @0x40) — a separate pool from Points.
* `Flag` = the clan **grade** `EClanTypeFlag`: None 0, Training 1, Promoted 2, Accredited5..1 =
  3..7, Royal5..1 = 8..12 (13 values). i.e. the clan's tier shown in the window.

## P6-R7 — assistant rights  [verified]
Clan rights are the enum **`ECLANYETKI`** (YETKI = "authority"): **Leader 0, Assistant 1,
Member 2, NONE 3**. The three `ViceChief_1/2/3` ids in the clan struct are the **assistants**
(up to 3). So the client shows a member as Leader / Assistant / Member by this rank; an
**Assistant** (rank 1, a ViceChief slot) sits between Leader and Member — it gets the
leader-delegated rights the window enables for rank ≤ Assistant (invite/kick/notice etc. gated
`YETKI <= Assistant`; the exact per-button gating is in the clan-window Blueprint, memory-blocked
this pass). For the port: store each member's ECLANYETKI and the clan's ViceChief_1/2/3; the
client enables assistant actions for ranks 0-1.

## P6-R4 — clan object keys (partial map)
Of the asked keys: `ranking`→Ranking@0x38, `points`→Points@0x3C, (+ `ClanPointFund`@0x40),
`status`→Flag/EClanTypeFlag grade, `member_slot`/`requirements`/`attack`/`shield`/`total_price`
are **Socket.IO JSON keys from the clan socket** (clan-war/building economy) — not fields of
these client structs; they live in the social-capture records (peer domain), not the binary.

## Still socket-capture / behavior (peer domain, not reflection)
* P6-R2 (which keys ClanCreate/Donate/RequestList/Overview/Info/Rankings read; get-clan/
  get-clans/get-requests/clan-logs/update-clan/invite events) — Socket.IO, from the captures.
* P6-R3 (after join/leave/found: new handshake_login vs TCP 0x27/0x17 refresh) — wire behavior.
* P6-R5 result codes for Server_ClanNameChangeRequest / Client_UpdateClanNoticeError.errCode —
  no dedicated EClanNoticeError enum in reflection (errCode is a plain int code set server-side);
  the code meanings come from the wire/server, not the client binary.

Evidence: SDK header (ClansDataStruct/ClansInfoStruct), live enums.jsonl (ECLANYETKI,
EClanTypeFlag). Field/enum names are game data; no network addresses / player data / keys.

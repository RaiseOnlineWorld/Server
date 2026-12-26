# C-2 / P9-128 — the s2c answer to Server_RegisterBingoNumberCoupon + its result codes (2026-12-25)

**Question:** which s2c answers `Server_RegisterBingoNumberCoupon`, and which result
codes does its handler branch on? No player data.

## The request and its answer

- c2s **`Server_RegisterBingoNumberCoupon`** — `MMOPlayerController_C`
  (PlayerControllerNative), NetServer. (Dialog `EDialogType::RegisterBingoNumberCoupon` =
  18 opens the confirm.)
- s2c answer = **`Client_GetBingoTicketData(BingoResultInfo:
  BingoEventTicketGenerateResultInfo)`** — `SocialSystemComponent_C`
  (SocialSystemNativeComponet), NetReliable|NetClient (catalog `status = verified`;
  recorded once in the official 2026-12-22 build-17 capture, 3550 bits). The same reply
  serves the other bingo c2s calls (`Server_GetBingoTicketInformation`,
  `Server_BuyDrawTicketAfterBingo`) — they all come back as one `Client_GetBingoTicketData`
  carrying the full ticket state plus a result code.

## The reply payload — BingoEventTicketGenerateResultInfo (SDK, size 0x70)

| field | off | type | meaning |
|---|---|---|---|
| `Row1`/`Row2`/`Row3` | 0x00/0x18/0x30 | `BingoEventRowData` | the three bingo rows: `Numbers[]` (`BingoEventRowNumberInfo`) + `RewardTime` |
| `TicketBGColor` | 0x48 | SpecificColorInfo | ticket background colour |
| `Status` | 0x54 | bool | overall success flag |
| **`RetCode`** | **0x55** | **uint8 = `EBingoRetCodeFromNodeServer`** | **the result code the handler branches on** |
| `rewards` | 0x58 | `TArray<ExchangeRewardItemInfo>` | items granted (when a reward code) |
| `DrawTicket` | 0x68 | i32 | draw-ticket count/status |

## Result codes — EBingoRetCodeFromNodeServer (live + catalog, full)

| v | name | relevance to register-coupon |
|--:|------|------|
| 0 | RET_FETCH_DATA_SUCCESS | fetch (GetBingoTicketInformation) |
| 1 | RET_INVALID_FETCH_DATA | fetch |
| 2 | RET_FETCH_DATA_ERROR | fetch |
| 3 | RET_BINGONUM_SET_SUCCESS | **register OK** — number set |
| 4 | RET_BINGONUM_SET_FAILED | **register error** |
| 5 | RET_REGNUM_REGISTER_ERRORED | **register error** |
| 6 | RET_REGNUM_FETCH_FAILED | **register error** |
| 7 | RET_INVALID_ACCOUNT_ID | **register error** |
| 8 | RET_REGNUM_REGINSERT_ERRORED | **register error** |
| 10 | RET_INSERT_FAILED | **register error** |
| 11/12/13 | RET_SUCCESS_AND_GIVE_REWARD_ROW1/2/3 | **register OK + completed Row1/2/3 → `rewards[]` granted** |
| 14/15/16 | RET_BUY_DRAW_TICKET_STATUS_ERRORED/FAILED/SUCCESS | buy-draw-ticket flow |
| 17/18 | RET_BUY_DRAW_TICKET_NOT_COMPLETED_ROW / ALREADY_BUYED | buy-draw-ticket flow |
| 100/101/102 | RET_DEFAULT_STRUCT_VALUE / RET_DEFAULT_VALUE / RET_MAX | sentinels |

So a coupon registration returns `RetCode` ∈ {3 (set OK), 11/12/13 (OK + reward for a
completed row), 4/5/6/7/8/10 (errors)}.

## Where the branch lives

The **native** handler **`OnGetBingoTicketData`** (SocialSystemComponent_C) consumes
`BingoResultInfo.RetCode` and dispatches. The Blueprint side,
**`BingoInitBingoTicketInfo`** (present on the dialog / bingo WBPs), takes the
`BingoEventTicketGenerateResultInfo` struct but does **not** reference
`EBingoRetCodeFromNodeServer` or switch on any of its values — it renders `Row1/2/3`,
`rewards`, `DrawTicket` and `Status` into the ticket UI. So the code-branch is native
(exact switch body deferred — Ghidra bridge busy this session); the enum + struct above
fully define the wire contract and the set of codes the register path can return.

**Method:** live enum/struct read + ref scan; catalog `udp/rpcs` for the RPC sides and
reliability; SDK for the struct layout; cue4parse Kismet of the bingo WBPs
(`BingoInitBingoTicketInfo`) to show the BP does not branch on the code. No player data,
no addresses, no keys.

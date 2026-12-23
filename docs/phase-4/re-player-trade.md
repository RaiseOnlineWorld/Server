# Task 10 — Player trade ("Exchange")

Static read from the POC UFunction map + `rpc-param-types-live.json` + prior enum work. Rise calls player trade **"Exchange"**. Ghidra MCP was down this session, so the per-record *field byte layout* (item slot/amount in the item offer, gold amount width) is flagged for a Ghidra/capture pass; the **flow, record names, addresses and enums below are from the map and the live param types**. No PII, no PAK key.

## State & checks
- Gate: **`IsTradeSystemDisabled`** @0x1455471B0 (`SetIsTradeSystemDisabled` @0x14556CBB0) — trade globally disabled check. Pre-trade validity: **`CheckExchange`** @0x14550E3E0.
- Session state on the pawn: `GetTradeTarget`/`SetTradeTarget` (@0x14553A8F0 / 0x1455726D0), `GetTradeStatus`/`SetTradeStatus` (@0x14553A8D0 / 0x145572640), and the predicates `isTradingTrade` @0x145586C70, `isTradingTradeWait` @0x145586CD0, `isTradingTradeAgreeWait` @0x145586CA0.
- All the `*ClinetSend` c2s records carry **`TradeType: ETradeType`** (enum, max 5) as a discriminator.

## Flow (c2s → s2c), in order
1. **Begin / request**: `ExchangeBegin` @0x14551E650 opens the session against the target.
2. **Agree (accept the request)**: c2s **`ExchangeAgreeTradeClinetSend(TradeType: ETradeType)`** @0x14551E430 (local `ExchangeAgree` @0x14551E3B0); s2c BP event `OnExchangeAgreeTradeClinetSend`. The PvP/command-mode agree path mirrors via `ClinetCommandModeIsAgree`/`ServerCommandModeIsAgree` + `ClinetCommandModePvpTradeOkey`/`ServerCommandModePvpTradeOkey`.
3. **Offer an item**: c2s **`ServerTradeItem`** @0x145566A30 (BP wrapper `ServerTradeItemBluePrint` @0x145566B30). Success writeback to both sides: s2c **`ClinetTradeItemSuccesOwner`** @0x14551A280 and **`ClinetTradeItemSuccesTarget`** @0x14551A530 (BP events `OnClinetTradeItemSuccesOwner/Target`). Failure: s2c **`ServerTradeItemFailedClinet`** @0x145566C00 (`OnServerTradeItemFailedClinet`).
4. **Offer gold**: c2s **`ServerTradeGold`** @0x145566820 (BP wrapper `ServerTradeGoldBluePrint` @0x1455668E0). Helpers: `GetExchangeTargetGold` @0x145528950, `ReSetExchangeGold` @0x145558740, `ReSetExchangeTargetGold` @0x145558770. Success writeback: s2c **`TradeRecvGoldChangeSuccesClinet`** @0x145576360 (`OnTradeRecvGoldChangeSuccesClinet`).
5. **Lock / ready**: c2s **`ReadyActivateClinetSend(TradeType)`** @0x1455587A0 and **`ReadyDecideClinetSend(TradeType)`** @0x145558820 (local `TradeReady`/`ExchangeDecidePvP` @0x14551E850); s2c `OnReadyActivateClinetSend` / `OnReadyDecideClinetSend`. This is the "lock my side / both-ready" handshake.
6. **Confirm / execute**: c2s **`ExchangeDecideClinetSend(TradeType)`** @0x14551E780; s2c `OnExchangeDecideClinetSend`. The swap runs in `ExchangeDecide`/`ExecuteExchange` @0x145508FA0 → `ExchangeFinish` @0x14551E8D0 (`ExchangeGiveItemsFinisCallback` @0x143121AD0).
7. **Cancel**: c2s **`ExchangeCancelClinetSend`** @0x14551E700 (local `ExchangeCancel` @0x14551E670, `ExchangeWaitCancel` @0x14551E910); s2c `OnExchangeCancelClinetSend`. On cancel the offered items are returned: `ExchangeGiveItemsBack` @0x14551E8F0 / `ExchangeGiveItemsBackCallback` @0x143126850.
- Logging: `OnGiveItemTradeLog`; serial tracking `GenerateSerialTradeString` @0x145522BF0.

## Records summary
| Dir | Record | Addr | Key fields (from param types) |
|---|---|---|---|
| c2s | `ExchangeAgreeTradeClinetSend` | 0x14551E430 | `TradeType: ETradeType` |
| c2s | `ServerTradeItem` | 0x145566A30 | item slot + amount (byte layout TBD) |
| c2s | `ServerTradeGold` | 0x145566820 | gold amount (width TBD) |
| c2s | `ReadyActivateClinetSend` / `ReadyDecideClinetSend` | 0x1455587A0 / 0x145558820 | `TradeType` |
| c2s | `ExchangeDecideClinetSend` | 0x14551E780 | `TradeType` |
| c2s | `ExchangeCancelClinetSend` | 0x14551E700 | — |
| s2c | `ClinetTradeItemSuccesOwner` / `...Target` | 0x14551A280 / 0x14551A530 | the offered `InventorySlotInfo` per side |
| s2c | `TradeRecvGoldChangeSuccesClinet` | 0x145576360 | new gold on offer |
| s2c | `ServerTradeItemFailedClinet` | 0x145566C00 | failure |
| s2c | `OnReady*` / `OnExchangeDecide*` / `OnExchangeCancel*` | BP | ready/confirm/cancel echoes |

## Needs Ghidra / a capture (flag)
- Exact wire of `ServerTradeItem` (which bag/slot + amount) and `ServerTradeGold` (gold width, 64-bit?).
- The `InventorySlotInfo` layout in `ClinetTradeItemSuccesOwner/Target` (assumed the same 104-byte struct as inventory, to verify).
- `ETradeType` value meanings (5 values — likely {normal, pvp-command, …}); whether lock must precede confirm server-side.

## Ghidra close (2026-12-19) — offer wire
From the exec-thunk bodies (Validate/Impl server RPCs):
- **`ServerTradeItem(i32, i32)`** @0x145566A30 — two `IntProperty` args (the item's source inventory slot and the trade-window slot/amount; both plain i32). Validate at vtable+0xBE0, Impl at +0xBE8. Success → `ClinetTradeItemSuccesOwner/Target` writebacks.
- **`ServerTradeGold(i64)`** @0x145566820 — a single **64-bit** gold amount (`Int64Property`). Validate +0xC28, Impl +0xC30. Success → `TradeRecvGoldChangeSuccesClinet`.
- **Ready / decide** records (`ReadyActivateClinetSend`, `ReadyDecideClinetSend`, `ExchangeDecideClinetSend`, `ExchangeAgreeTradeClinetSend`) each carry a single **`TradeType: u8`** (`ETradeType`, 5 values) and no other field — they are pure state transitions (agree → ready/lock → decide/confirm). The item/gold contents live in the pawn trade-slots set by steps 3–4, not re-sent on confirm.

## P4-RE-1 — `TradeType` enum resolved (Ghidra, 2026-12-19)
`TradeType` on all trade RPCs (the 5 BP ones + native twins) = **`ETradeType`**, enumMax 5 (3 bits): **`0 Normal, 1 PvP, 2 Clan, 3 Party, 4 Dungeon`**. So a non-Normal trade (PvP/Clan/Party/Dungeon) is distinguished by this byte; the server must accept/echo it on agree/ready/decide.

## T10-Q10-1 — the client's button and window order (cooked Blueprint bytecode, 2026-12-19)
Source: `C:\riseonlinepoc\zendecoded\Content\MMO`, read with a fixed scratch copy of the prototype disassembler (worktree `tmp/scripts/`, git-ignored; on disk an `FName` is 8 bytes and a property path is `i32 count + count x FName + i32 owner`). Offsets are `disk 0x…` = absolute `.uexp` file offset and `mem 0x…` = in-memory script offset; jump targets and ubergraph entries are memory offsets. Every script of the packages read here decodes to exactly its stored size and its `BytecodeBufferSize` (with a 12-byte in-memory `FScriptName`), and every jump target lands on a statement. This section covers `TradeType` 0 (Normal); PvP, Clan and Party go to other widgets (`PvpTrade_C`, `ClanPVP_C`, `PartyVsTrade_C`).

**Correction to "Flow" step 5 above.** `ReadyActivateClinetSend` / `ReadyDecideClinetSend` are not part of a Normal trade. The Normal window (`UserInterface/Trade/Trade`, `Trade_C`) never calls `ServerTradeReady` (only `PvpTrade`, `ClanPVP`, `PartyVsTrade` and `ClanDungeon` import it), and `MMOPlayerCharacter_C`'s handlers of `OnReadyActivateClinetSend` (entry 65462) and `OnReadyDecideClinetSend` (entry 65457) branch on `TradeType` 1, 2 and 3 only: with `TradeType` 0 they do nothing. There is no separate Lock button and Confirm button. The Normal window has one button per side: `PlayerTradeOkeyButton` (own side) and `TargetOkeyButton` (the partner's side, display only), both `hoveredButton2_C`.

**The order, as the client's handlers dictate it:**

| step | who | client trigger → record | evidence |
|---|---|---|---|
| 1 request | requester | UI entries (`SagMenu`, `TradeBarButton`, `CommandListUI`, `MainMenuGlobal`) call `WaitTradeMessage(target, 0)`: if neither side has a `ComBatPlayer`, neither is dead and the target is valid, it shows "`<name> to accept trade`" (`UITradeMessageShow(false, …)`) and, if that succeeded, calls the Server RPC `SendServerTradeTarget(target, 0)` | `MMOPlayerCharacter_C` ubergraph entry 66731: disk 0x2cdab / mem 0xe86f .. `SendServerTradeTarget` at disk 0x2d6d5 / mem 0xee61 |
| 2 server check | server BP | `SendServerTradeTarget`: refuses (no reply) when the target is invalid, either side is trading or has a `ComBatPlayer`, distance ≥ 1000.0, the requester or the target is dead, they are hostile; replies `ClinetWriteLogFromServer(16, "Trade request has been blocked.")` when the target's `PlayerTradeRequestHasBlocked`, and "`You or your target are already registered to event, solo or group dungeon maps.`" when either is registered to PvP or an event. Otherwise `m_sExchangeUser` both ways, `m_TradeStatus` = 1 (requester) and 2 (target), then the Client RPC `TradeKabulPencere(requester, 0)` on the target | entry 68018: disk 0x2fdaa / mem 0x109b2 → mem 0xe2b0 .. 0xe7e6 (`Less_DoubleDouble(…, 1000.0)` at disk 0x2c75d / mem 0xe411) |
| 3 accept dialog | target | `TradeKabulPencere` shows "`Do you accept trading with <name>`" (`UITradeMessageShow(true, …)`); its buttons: `dialog_C.TradeAcceptButton` → `ServerTradeAgree(0)`, `TradeCanceltButton` → `ServerTradeCancelWait()` | entry 66736: disk 0x2f5e4 / mem 0x104b0; `dialog.uexp` disk 0x3b15b (`ServerTradeAgree(0)`), disk 0x3b2da (`ServerTradeCancelWait()`) |
| 4 server agree | server BP | `ServerTradeAgree(TradeType)`: dead → `ExchangeWaitCancel()`; `TradeType` 0 → native `ExchangeAgree(0)` only when `GetExchangeTargetGold`'s `ExchangeGoldText` is not empty, else nothing; other types → `ExchangeAgree` | entry 66711: disk 0x2f0e7 / mem 0x100e7; `IsEmpty` test disk 0x2e5cf / mem 0xf923, `ExchangeAgree` disk 0x2e5e6 / mem 0xf932 |
| 5 window opens | both | s2c `OnExchangeAgreeTradeClinetSend(TargetTrader, TradeType, TargetEmptyInventorySlot, TargetWeight, TargetMaxWeight, SelfVerifyRank, TargetVerifyRank)`: hides the wait message (`UITradeMessageVisible(1, TradeType)`), creates `Trade_C` and calls `TradeUIShowTrade` → `TR_CloseInventory()` + `ShowTrade(…)`. `ShowTrade` resets both buttons: `SetChecked(false)`, caption "Trade", `isTradeReady = false`, `isTargetTradeReady = false` | entry 66716: disk 0x2f4d0 / mem 0x103e0, `TradeUIShowTrade` disk 0x2b2df / mem 0xd4bf; `Trade.uexp` `ShowTrade` disk 0x2b40d .. 0x2b51c / mem 0xf83 .. 0x107a |
| 6 item offer | owner | drop on the trade grid → `SlotDragOparation`: a stackable item opens the count dialog (OK → `SendTradeItem(slot, count)`), any other item sends count 1 → `ServerTradeItemBluePrint(slotIndex, count)`. Not gated by `isTradeReady` | `Trade.uexp` `SlotDragOparation` disk 0x2ca01; `SendTradeItem` disk 0x270a9; dialog OK entry 4738 (disk 0x14a0e / mem 0x1282) |
| 6 item reply | both | s2c `OnClinetTradeItemSuccesOwner(invItem, TradeItem)` → `TradeUITradeItemAddSlot(true, TradeItem)` + `InventoryYenile()`; `OnClinetTradeItemSuccesTarget(TradeItem)` → `TradeUITradeItemAddSlot(false, TradeItem)`; `TradeItemAddSlot` writes `NewItem` into `OwnerTradeInventory` / `TargetTradeInventory` at `NewItem.SlotNumber`. `OnServerTradeItemFailedClinet` → combat log status 7 "Trade item failed" | entries 65951 / 65961 / 65956: `TradeUITradeItemAddSlot` at disk 0x27f17 / mem 0xae5f and disk 0x28033 / mem 0xaf2f; failure log disk 0x27806 / mem 0xa8be |
| 7 gold offer | owner | `TradeGoldChangeButton` → only while `PlayerTradeOkeyButton.GetIsEnabled()` → gold dialog (default `GoldText`) → OK → `SendTradeGold(text)` → `ServerTradeGoldBluePrint(NewGold)` | `Trade.uexp` entry 2070: disk 0x13d16 / mem 0x816; OK entry 4993: disk 0x14b45 / mem 0x1381 |
| 7 gold reply | both | the two gold labels are bindings that re-read `GetExchangeTargetGold` every frame (`Get_PlayerTradeGoldLabel_Text_0` / `Get_TargetTradeGoldLabel_Text_0`); s2c `OnTradeRecvGoldChangeSuccesClinet(Type)` only logs, and only when `Type == 0`: status 4 "You don't have enough gold" | `Trade.uexp` disk 0x17e16, 0x18dd4; `MMOPlayerCharacter` entry 65905: disk 0x2f185 / mem 0x10171, log disk 0x27686 / mem 0xa77e |
| 8 confirm | owner | `PlayerTradeOkeyButton` click: `isTradeReady` true → nothing; else the confirm dialog "Trade"; its OK (`BaseDialogOkClicked_1`) → `ServerTradeDecide(0, 0)`; its Cancel (`BaseDialogCancelClicked_1`) → `PlayerTradeOkeyButton.SetIsEnabled(true)` | `Trade.uexp` entry 3395: disk 0x14383 / mem 0xd43; OK entry 4873 → `ServerTradeDecide(0, 0)` disk 0x14055 / mem 0xa91; Cancel entry 4868: disk 0x14492 / mem 0xe1e |
| 8 server decide | server BP | `ServerTradeDecide(TradeType, PlayersCount)`: `TradeType` 0 → native `ExchangeDecide()` | entry 66220: disk 0x2f310 / mem 0x102ac → `ExchangeDecide` disk 0x2f309 / mem 0x102a1 |
| 9 confirm echo | both | s2c `OnExchangeDecideClinetSend(Type, TradeType 0)` → `TradeUITradeDecideUI(Type)` → `TradeDecideUI(Type)`: **`Type == 1`** → own button `SetChecked(true)`, caption "Ready", `isTradeReady = true`; **any other `Type`** → partner button `SetChecked(true)`, caption "Ready", `isTargetTradeReady = true` | `MMOPlayerCharacter` entry 66204, `TradeUITradeDecideUI` disk 0x2a720 / mem 0xcc58; `Trade.uexp` `TradeDecideUI` disk 0x2e503 (`EqualEqual_ByteByte(Type, 1)`) .. 0x2e658 |
| 10 completion | both | Client RPC `ClinetTradeItemlerVerildi(IsBack, NewInv)`: `PlayerInventoryClear()`, `MMOMakeInverntoryPlayer(NewInv)`, `InventoryYenile()`, `TradeUIKapat(IsBack ? 1 : 5)`, then `ReSetExchangeGold()` and `ReSetExchangeTargetGold()` | entry 66199: disk 0x2f2d5 / mem 0x1026d, `TradeUIKapat` select disk 0x2f271 / mem 0x10225 |
| cancel | either | window close (`TradeClose`) → `TradeCancel()` → `ServerTradeCancel()` (server BP: `ExchangeCancel(false)`); s2c `OnExchangeCancelClinetSend(Type)` → `TradeUIKapat(1)`; `ClinetTradeBaslatilmadi` → `TradeUIKapat(1)` | `Trade.uexp` entry 2753: disk 0x13f69; `MMOPlayerCharacter` entries 65872 (disk 0x2f164), 66721 (disk 0x2f178), 66007 (disk 0x2f1d6) |

`TradeUIKapat(Type)` logs `GameLogsLogPlayerTrade(Type)`, hides the trade message, collapses `Trade_C` and the layout's `TradeOverlay` (`SetVisibility(1)`) and calls `PvPUiKapat`, `PartyUiKapat`, `ClanUiKapat` (entry 65983: disk 0x27832 / mem 0xa8e6). The combat-log texts of `GameLogsLogPlayerTrade(Status)` (`ChatWidget_C.LogPlayerTrade`, disk 0x31ad1 .. 0x31dd0): 0 "Trade accepted", 1 "Operation canceled", 2 "Your Item has been added to trade", 3 "Item has been added to trade", 4 "You don't have enough gold", 5 "Operation succeeded", 6 "Gold trade completed", 7 "Trade item failed".

**Which event enables which button:**
- No script in `Trade_C` disables a button: the only `SetIsEnabled` call is `PlayerTradeOkeyButton.SetIsEnabled(true)` on the confirm-dialog Cancel, and `hoveredButton2_C` has no enable logic of its own. The buttons are never greyed out by a record; their state is the checked look and the `isTradeReady` / `isTargetTradeReady` flags.
- `OnExchangeAgreeTradeClinetSend` opens the window with both buttons unchecked ("Trade").
- After the own confirm, `OnExchangeDecideClinetSend` with `Type == 1` checks the own button ("Ready"). From then on a click does nothing. The partner's confirm reaches the client as `OnExchangeDecideClinetSend` with a `Type` other than 1, which checks the partner's button.
- Items and gold can still be offered after a confirm: `SlotDragOparation` and the gold button do not read `isTradeReady`. The gold button reads only `PlayerTradeOkeyButton.GetIsEnabled()`, which stays true.

**Server rule from this read:** on a Normal trade the server answers `ServerTradeDecide(0, _)` with `OnExchangeDecideClinetSend(Type = 1, 0)` to the confirming player and with `Type ≠ 1` to the partner. It completes the trade with `ClinetTradeItemlerVerildi(IsBack = false, NewInv)` to both. A returned trade uses `IsBack = true`, which logs "Operation canceled". `OnReadyActivate*` / `OnReadyDecide*` are not used for `TradeType` 0.

**Not settled by the bytecode:** the exact `Type` value the official server puts in the partner's `OnExchangeDecideClinetSend`. The client accepts any value other than 1. Whether the native `ExchangeDecide` waits for both confirms before it sends `ClinetTradeItemlerVerildi` is also open. The native `ExchangeAgree` / `ExchangeDecide` bodies are not BP. A capture of one Normal trade between two characters (T18) would settle both.

## The native bodies (Ghidra, 2026-12-20, Phase 4 Tasks 9 and 10)

The client binary holds most server bodies of the trade. The vtable of `MMO_Native_Player` starts at `0x149E99BE0` (the slot `+0xA38` is the bank's body). Struct offsets of `InventorySlotInfo`: `Amount` 0x04, `SlotNumber` 0x08, `RemainingRentalTime` 0x10, `ExpirationTime` 0x14, `bFlag` 0x60. Player members: partner 0x1CE0, own gold offer 0x1CE8, the partner's gold 0x1CF0, status 0x1CF8 (`TradeStatus`), offered items 0x1D00, trade serial 0x1D10.

| Body | Address | What it does |
|---|---|---|
| `ExchangeAgree(TradeType)` | `0x1457831A0` | refuses: an event registration (kinds 6, 7) of either, own status not 2 (`AGREEWAIT`), no partner, `0x2D8A` ("Your trading feature is currently disabled. You cannot use this feature.", key `TradeDisabledPlayer`), the server switch of the type, `0xF41` of either. Otherwise `ExchangeBegin` for both, status 3 (`TRADE`) for both, one trade serial, and `ExchangeAgreeTradeClinetSend` to both |
| `ExchangeBegin` | `0x145783700` | **12 offer slots**, both gold offers 0, a copy of the inventory and of the gold is kept |
| `ServerTradeItem_Impl(slot, Count)` | `0x1457B9E70` (`+0xBE8`) | below |
| `ServerTradeItemBluePrint` (the client's side) | `0x1457B9C90` | the same item checks before it sends; a refused item shows the failure at once |
| `ServerTradeGold_Impl(newExchangeGold)` | `0x1457B9B70` (`+0xC30`) | status 3 and a partner, else `TradeRecvGoldChangeSuccesClinet(0, 0)`. **The amount is added to the offer**; then `(2, total)` to the partner and `(1, total)` to the player |
| `ServerTradeGoldBluePrint(text)` (the client's side) | `0x1457B9AF0` | sends only an amount of 1 up to the gold the player carries |
| `TradeRecvGoldChangeSuccesClinet_Impl` | `0x1457C3090` | `Type` 1 sets the own offer to the value, 2 the partner's, anything else changes nothing; then the Blueprint event (0 logs "You don't have enough gold") |
| `ExchangeCancel(force)` | `0x145783850` | with a partner and not dead (or `force`): an open trade gives both their items back (`ExchangeGiveItemsBack` `0x145783AC0`) and ends for both; otherwise the partner gets `ExchangeCancelClinetSend(2)`. Without a partner the player itself gets `ExchangeCancelClinetSend(1)` |
| `ExchangeWaitCancel` | `0x145783ED0` | status 1 or 2: both get `ExchangeCancelClinetSend(3)` and are reset |
| the reset at a death | `0x1457AE8C0`, called from the HP change `0x1457A61B0` | the same as a cancel; it also closes a stall |
| `ExchangeDecide`, `ExecuteExchange` | `0x145508FA0` | **not in the client**: one shared empty thunk stands for both |

**`ServerTradeItem_Impl`, in order.** `ServerTradeItemFailedClinet` answers every refusal:
1. The slot is one of the inventory's, there is a partner, the own status is 3, `Count` is at least 1, no stall, `0xF41` not set. So only the inventory offers items: nothing worn, in a bag or in the bank. After the own confirm (status 4, `OKEY`) an own offer is refused.
2. An item is there, it is known, and `Count` is at most its pieces.
3. The flag is none of: 6, 10, 16, 21, 22 (mask `0x610440`); **18**; 3; 1, 2, 5, 14, 17 (mask `0x24026`); 100 and above (every protected and sealed form). Flag 12 is refused only with a rental time.
4. `ExpirationTime` is 0: no timed item. `Count` is below 10000. The items 810410700 and 810410800 are refused by number.
5. A single item takes the first empty offer slot. A stack is refused when the partner's pieces of the item, those offered already and `Count` pass 9999; it joins an offer of the same item and flag, or takes the first empty slot. With all 12 slots taken nothing happens and nothing is answered.
6. `ClinetTradeItemSuccesOwner(the inventory slot now, the offer slot)` to the player, `ClinetTradeItemSuccesTarget(the offer slot)` to the partner. The item is copied with the flag it has.

**What follows from it.**
- **Flag 18 (G-P3-29).** The trade refuses an item with it and never sets it: it is not sent.
- **An offer only grows.** No request takes an item or gold back out. The only way back is the cancel.
- **The `Type` bytes** of `ExchangeCancelClinetSend`, `ExchangeDecideClinetSend` and `TradeRecvGoldChangeSuccesClinet`, and the two rank bytes: their parameter records (`0x149DEFA70`, `0x149DF3260`, `0x149DBBC20`, `0x149DE67E0`, `0x149DE6F50`) name no enum, so each is a full byte (P4-RE-3).
- **The partner's `Type` at the decide** stays open: `ExchangeDecide` has no body here. Both sibling records name the receiver's own side 1 and the partner's 2, and the window takes every value but 1 as the partner's. The server sends 2 (registered as `guessed`).

**`ExchangeAgreeTradeClinetSend`** is called as `(partner, TradeType, free inventory slots of the partner, its carried weight, its maximum weight, own VerifyRank, the partner's VerifyRank)`. `VerifyRank` comes from the PlayerState (`0x3C4`); the window only draws a badge from it (`Set Verify Image`), it refuses nothing (P4-RE-4).

**`ShowTrade` of the window** (bytecode, script at disk `0x29BEA`): clears both offer grids (`ClearSlot`), reads the inventory again, unchecks both buttons and resets `isTradeReady` and `isTargetTradeReady`. It is the only script that sets them back, and `ExchangeAgreeTradeClinetSend` the only record that runs it. A server that takes a confirmation back must therefore send it again, and both offers after it.

## What the server builds (Phase 4 Task 10)

Code: `ro_game::trade` (requests, offers, records), `ro_game::instance::trade` (stages, checks, ends, the
Exchange), `ro_game::item::trade_side` (the plan of one side), `ro_db::repo::trade` (one database
transaction for both sides), the writer's queues (`persist::queue`: a trade runs once it is the oldest job
of both characters). Guessed values: `docs/phase-3/guessed-values.md`, rows "P4 T10".

- **Request.** `SendServerTradeTarget(pawn, Normal)`: refused (answered `ClinetTradeBaslatilmadi`) for
  another kind than Normal, an asker or a player asked who is dead, busy (a service, a pending exchange, a
  stall (merchant state), a gathering, a transfer, a leave), trading or asked already, hidden from the asker, 1000 cm away or
  more, of a zone where the two may attack each other, or whose option refuses requests (then also "Trade
  request has been blocked."). One request per player per 2 s. A request back to the asker is its answer.
  The player asked gets `TradeKabulPencere(asker's pawn, Normal)`; a question nobody answers ends after
  30 s, and either side's `ServerTradeCancelWait` ends it: both get `ExchangeCancelClinetSend(3)`.
- **Window.** `ServerTradeAgree(Normal)` by the player asked opens both windows:
  `ExchangeAgreeTradeClinetSend(partner, Normal, the partner's free inventory slots, its weight, its
  maximum weight, own VerifyRank, the partner's)` (the rank bytes only draw a badge). From then on both are busy.
- **Offers** (in memory only; nothing is written before the Exchange). `ServerTradeItem(slot, Count)`
  follows `ServerTradeItem_Impl` (the flags, timed items, the two numbers, the 12 slots, the 9999 stack
  rule, an own offer refused after the own confirmation) and the task's rulings: soulbound (12, which the client refuses only
  with a rental time) and soulbound-lock (13) are refused always, and items of the test shop (K59); a rental
  time alone refuses nothing, as in the client. The slot is held: no move, wear, sale, use,
  bank, upgrade, protection or second offer touches it. `ServerTradeGold(amount)` adds to the offer, never
  beyond the gold carried. A change after a confirmation takes both back: both windows are shown again
  (`ExchangeAgreeTradeClinetSend`) with both offers.
- **What the windows are told** (ours, Phase 4 Task 20; `instance::trade::unshown`). The records of a change
  leave at the end of the tick: one per changed offer slot and one of the gold, with the values as they are
  then. While a client has not acknowledged the records before, the next ones wait and the last value wins,
  so a partner that changes its offer without end cannot fill the reliable buffer of a slow client. A window
  that is shown again also tells a confirmation given meanwhile.
- **Confirmation.** `ServerTradeDecide(Normal)`, read only while no change waits to be told to the player and
  once its client has acknowledged every trade record sent to it (the UDP session's last reliable trade bunch, `UeConnection::is_delivered`), so a
  confirmation names what the window showed. `ExchangeDecideClinetSend(1, Normal)` to the player, `(2,
  Normal)` to the partner.
- **Exchange.** With both confirmations both sides are planned against the inventories as they are, each
  with what it gives taken into account (room, stacks, weight, gold and its cap); one that does not fit
  ends the trade with nothing changed. Then the offers' holds become the two transactions' locks, an item
  handed over whole keeps its serial and its uses kept in memory and its wear go with it, and one job
  writes both sides (`TradeRecord`: both characters' rows locked in id order, then everything, or nothing).
  The answer is carried out for both in one apply pass; a refusal gives both everything back
  (`ClinetTradeItemlerVerildi(true)`), an unknown outcome disconnects both (K145).
- **Ends.** Either side's `ServerTradeCancel`, a death, a leave or disconnect, a zone or channel change,
  a stall or another exchange, or 1000 cm apart: both get their items back (`ClinetTradeItemlerVerildi`
  with `IsBack`). An Exchange that waits for its commit does not end; a side that left meanwhile loads the
  stored state at its next entry.

## B3 (2026-12-20) — non-offerable flags + native-body status
- **Client drag-to-trade path has NO item-flag gate.** `Trade_C.SlotDragOparation` (disk 0x2ca01): `IsValid` → `isStackable` ? count dialog → `SendTradeItem(DropTargetSlot, count)` : `SendTradeItem(DropTargetSlot, 1)` → `ServerTradeItemBluePrint(slot, count)`. There is **no `ItemFlag` / bound / sealed / quest check before the send** in `SlotDragOparation`. So "flags that may not be offered" are **enforced server-side** in `ServerTradeItem` impl (vtable+0xBE8), not by the trade window. (A `CheckTradeBlock` flag and an `isDragDropBound`-parametrised `DialogShowMessage` exist in `Trade_C`, i.e. the client *can* show a "bound item" refusal message, but it is not gated in the drag-offer path read here — the authoritative refusal is the server's.)
- **Native `ExchangeAgree` (0x14551E3B0) / `ExchangeDecide`-`ExecuteExchange` (0x145508FA0) bodies:** still not resolved statically — Ghidra has no function defined at `0x145508FA0` (exec-thunk/undefined), so "who waits for whom / hand-over order / what cancels" at the native level is not readable without defining+disassembling it. The BP-level order, the **distance gate 1000.0**, and the cancel/return path (`ExchangeGiveItemsBack`) are already documented above (T10-Q10-1). Open native pieces remain **capture-settled (T18)**; deferred with the live client.

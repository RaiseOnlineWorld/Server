# P11-034 — Clan Bank: open / put / take / gold / log / close (static settle, 2026-12-31)

The clan bank (clan warehouse) is a **separate, fully-modeled zone-UDP RPC set** on `ModularPlayerCharacter_C`
(`MMO_Native_Player`), added in client build 2026-12-17 (no index in the 2026-12-04 layer; "K240"). It is NOT
the personal bank (`ServerBankaIslem`/`BankaGoldIslemServer`, `docs/phase-4/re-bank.md`), though the item/gold
operations mirror it. Source: SDK header build-17 structs/enums + catalog `udp/rpcs/modular_player_character_c.toml`
(all RPCs `status = "verified"`) + `enums/server/client_17.toml`. No PII.

## Client consumer (WBP)
- `Content/MMO/Blueprints/UserInterface/Banka/ClanBankasi` = the clan-bank window.
- `.../Banka/WBP_ClanBankLog` + `WBP_ClanBankLogRow` + `DT_ClanBankLogTextStyle` = the **log view**.
- `.../ClanSystem/Buildings/ClanWareHouse` (+ `ClanWareHouseDestory_C`) = the in-world warehouse/portal object.
- Replicated client state on `ClanObject` (the pawn): `ClanBankaArrayClient: InventorySlotInfo[]` (@0x2C78),
  `ClanBankaGoldClient: FString` (@0x2C88), `bClanBankaCanWithdrawClient` (@0x2C98), `bClanBankaPremiumClient`
  (@0x2C99), `ClanBankaSessionEndTimeClient: float` (@0x2C9C) — the session countdown the window renders.

## The wire shape (verified RPCs)
**Open** — c2s `Server_ClanBankaOpen()` (no params) → s2c **`Client_SendClanBankaList(NewClanBankaArray:
InventorySlotInfo[], NewClanBankaGold:i64, bCanWithdraw:bool, bClanPremium:bool, SessionRemainingSeconds:i32)`**.
This is the initial fill: every slot, the clan gold, whether this member may withdraw (leader/assistants),
whether the clan has Clan Premium, and how long the window may stay open. If another member holds it:
s2c `Client_ClanBankaInUse(LockHolderName: FString)`.

**Put / take / move an item** — c2s **`Server_ClanBankaIslem(Type: EBankaServer(2 bits), BankSlotIndex:i32,
TargetSlot:i32, Amount:i32)`** → s2c **`Client_SendClanBankaIslem(Type: EBankaServer, BankSlotIndex:i32,
TargetSlot:i32, BankItem: InventorySlotInfo, TargetItem: InventorySlotInfo)`** (the two slots after the op) and
a separate **`Client_ClanBankaIslemResult(Type: EBankaServer, bSuccess:bool, Result: EClanBankaPortalResult
(5 bits))`** carrying the reason on failure. `EBankaServer` is the same op enum as the personal bank:
**0 BankaToInventory (take), 1 BankaToBanka (move), 2 InventoryToBanka (put)** (2 bits; the earlier
`EClanBankaPortalOp` inference was wrong, corrected by the live read in `re-live-batch-20261223.md`).

**Put / take gold** — c2s **`Server_ClanBankaGoldIslem(bType:u8, Amount:i64)`** → s2c
**`Client_SendClanBankaGoldIslem(bType:u8, NewClanBankaGold:i64, NewInvGold:i64)`**. `bType` as the personal
bank's `BankaGoldIslemServer` (1 = take out, else put in).

**Push to other members** (the "changed" broadcast) — s2c **`Client_ClanBankaChanged(SlotIndexes:i32[],
Slots: InventorySlotInfo[], NewClanBankaGold:i64)`** — the slots that changed, their new contents in the same
order, and the clan gold after. (Server struct `ClanBankaPortalChange{ClanID, ChangedSlotIndexes[], ChangedSlots[],
ClanGold}`.) This keeps every member's open window in sync.

**Close** — c2s `Server_ClanBankaClose()` (no params). Server-forced close — s2c
**`Client_ClanBankaClosedByServer(Reason: EClanBankaCloseReason(3 bits))`**.

## Codes / enums (verified, `client_17.toml`)
- **`EClanBankaPortalResult`** (5 bits, `Client_ClanBankaIslemResult.Result`): 0 Success, 1 Failed, 2 Disabled,
  3 LoadFailed, 4 DbError, 5 InvalidSlot, 6 EmptySlot, 7 ItemMismatch, 8 NotEnoughItem, 9 BankFull, 10
  NotEnoughGold, 11 GoldLimit, 12 Duplicate, 13 Timeout, 14 PortalOffline, 15 InventoryFull, 16 Rejected, 17
  InUse, 18 NotLockHolder.
- **`EClanBankaCloseReason`** (3 bits, `Client_ClanBankaClosedByServer.Reason`): 0 None, 1 LeftClan, 2
  PremiumExpired, 3 SessionExpired, 4 Disabled, 5 LockLost, 6 GradeTooLow.
- **`EClanBankaLogOpType`** (the server-side log, rendered by `WBP_ClanBankLog`): 0 None, 101 TakeItemStack,
  102 TakeItem, 103 MoveItem, 104 PutItemStack, 105 PutItem, 106 TakeGold, 107 PutGold, 108 TakeItemDenied,
  109 MoveItemDenied, 110 TakeGoldDenied. Economy-log reasons: `ClanBankDeposit`=1024, `ClanBankWithdrawal`=1025.

## Session / log / "left open until time ends"
- **Session length** is driven by `SessionRemainingSeconds` (in `Client_SendClanBankaList`) and the replicated
  `ClanBankaSessionEndTimeClient` float; when it elapses the server sends `Client_ClanBankaClosedByServer(
  Reason=SessionExpired=3)` — so leaving the window open until its time ends is a server push, not a client
  timer. The portal lock (one holder at a time) surfaces as `Client_ClanBankaInUse(LockHolderName)` for a
  second member and `LockLost`(5)/`NotLockHolder`(18) if the lock is taken.
- **The log** is a server-held list (op types above) shown by `WBP_ClanBankLog`; the server-side struct
  `ClanBankaEventInfo{Type: EClanBankaEventType, ClanID, PlayerId, PlayerName, Item: InventorySlotInfo,
  BankSlot, Gold, ClanBankaGoldAfter, Time}` is one log row. There is no separate client log-fetch RPC in the
  dump — the log rows arrive with the list / via `Client_ClanBankaChanged` and are rendered client-side.

## Verdict — **settled** (one minor enum gap)
Every open/put/take/gold/log/close request and reply **shape, field, and result/close-reason code is settled
statically** from the verified RPC set, the SDK structs, and the catalogued enums. **Partly** only on two
points that need a native enumerate or a recording: (1) the `EClanBankaPortalOp` and `EClanBankaEventType`
enum **value lists** are not in the catalog or the struct-only SDK header (they are server-side `//Script/RiseOnline`
UEnums) — the client-facing ops use `EBankaServer`, so these do not affect the wire, but their exact member
set would come from Ghidra (enumerate the `EClanBankaPortalOp`/`EClanBankaEventType` UEnum in the client image)
or a server recording; (2) the exact localized **on-screen strings** for each result/close-reason code are in
the build-17 locres (`GamePlayLocalization`), not re-extracted here — the enum names above are the meanings.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

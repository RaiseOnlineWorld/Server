# Phase-9 live batch 2 (2026-12-24): clan-bank enums, zone array, chat-command split, browser URLs

Same live sitting (our dev server, client 17.0.0, DLL build 3794, pid 22396, in-world Dorion, test
char authority 0). Passive live reads (`read_list_enums`, `read_class`, `read_instance`,
`read_function_props`) + Ghidra decompile of live `code_addr`s. No writes, no dev-DB writes, no
player/character names/ids. Domains below are game infrastructure already present in committed docs.

## P9-107 — Clan Bank enums (all decoded live)
- **`EBankaServer`** (= `Server_ClanBankaIslem.Type`): `BankaToInventory 0, BankaToBanka 1,
  InventoryToBanka 2` (MAX 3). ⇒ **3 values → 2 bits** (resolves the "2 bits vs 4 bits" question for this
  field: it is the 2-bit `EBankaServer`).
- **`EClanBankaPortalOp`** (= `Client_SendClanBankaIslem.Type` / `Client_ClanBankaIslemResult.Type`):
  `Open 0, PutItem 1, TakeItem 2, MoveItem 3, PutGold 4, TakeGold 5, RollbackItem 6, RollbackGold 7,
  Close 8` (MAX 9). ⇒ **9 values → 4 bits**.
- **`EClanBankaPortalResult`** (= `Client_ClanBankaIslemResult.Result`): `Success 0, Failed 1,
  Disabled 2, LoadFailed 3, DbError 4, InvalidSlot 5, EmptySlot 6, ItemMismatch 7, NotEnoughItem 8,
  BankFull 9, NotEnoughGold 10, GoldLimit 11, Duplicate 12, Timeout 13, PortalOffline 14,
  InventoryFull 15, Rejected 16, InUse 17, NotLockHolder 18`.
- Supporting enums: **`EClanBankaEventType`** `{PutItem 0, TakeItem 1, PutGold 2, TakeGold 3}`;
  **`EClanBankaLogOpType`** `{None 0, TakeItemStack 101, TakeItem 102, MoveItem 103, PutItemStack 104,
  PutItem 105, TakeGold 106, PutGold 107, TakeItemDenied 108, MoveItemDenied 109, TakeGoldDenied 110}`;
  **`EClanBankaCloseReason`** `{None 0, LeftClan 1, PremiumExpired 2, SessionExpired 3, Disabled 4,
  LockLost 5, GradeTooLow 6}`.
⇒ P9-107 closed; the other inferred clan-bank enum params (`re-c3-new-call-enums.md` INFERRED) are now
these verified enums. This also feeds the clan-bank recording rows (session codes/pushes are these).

## P9-090 — `AllZoneInfoArray` is empty on the client; zone list is server-owned
`MMOGameState.AllZoneInfoArray` is an `ArrayProperty<ZoneInfo>` at **offset 3232 (0xCA0)** (elem 80B);
the live world GameState (`SocialGameState_C @…`, MMOGameState subclass) has **count = 0** — and so does
`ZoneInfoNetWork` (offset 5136, `ZoneNetWork` elem 88B). ⇒ **the client does not hold the zone list; it
is server-owned / not replicated to the client.** A11 "every zone with its number" therefore cannot be
read from the client — it needs the server config or a recording. The **struct layout is fully readable**
though (what each zone row carries):
`ZoneInfo` (TableRowBase, 80B): `m_zoneType:ZoneAbilityType@8`, `m_zoneFlags:i32@12`, `m_byTariff:u8@16`,
`m_byMinLevel:u8@17`, `m_byMaxLevel:u8@18`, **`m_nZoneNumber:i32@20`** (the zone number), `m_GenaralChatID:i32@24`,
`m_TradeChatIDChatID:i32@28`, `ZoneName:FString@32`, `m_LoyaltySource:i32@48`, `m_LoyaltyTarget:i32@52`,
then bool flags: `m_PvpCoinDrop@56, bIsAddLoyaltyMonthly@57, ZF_TradeOtherNation@58, ZF_TradeSameNation@59,
ZF_TradePlayerMercant(u8)@60, ZF_TalkOtherNation@61, ZF_TalkSameNation@62, ZF_AtackSameNation@63,
ZF_AtackOtherNation@64, ZF_WarZone@65, ZF_FriendlyNpc@66, ZF_ClanUpdate@67, ZF_BlinkEnabled@68,
ZF_PkZone@69, ZF_PkEventZone@70, ZF_EventZone@71, ZF_BlockPawn@72`.

## P9-001 — a typed chat command is SPLIT by the client before the call
Chat commands are DataTable-driven: **`DT_ChatCommands`** (rows of **`ChatCommandDT`**: `Shortcut:FName@8,
Description:FText@16, Usage:FText@32, Type:ECommandType@48`). The handler
**`ChatCommand(Command:FName, Message:FString)`** (BP) takes the command **already split into two inputs**:
`Command` (the leading token as an FName) and `Message` (the remainder as an FString) — both are read-only
inputs (write_count 0), and the body compares `Command` against the known command names
(`EqualEqual_NameName` ×10) to route it. ⇒ **the client splits the typed line**: the first word becomes
`Command` (FName), the rest becomes `Message` (one FString) — it is **not** sent whole. So
`/zc 5500 <monster> 10` → `Command = zc`, `Message = "5500 <monster> 10"`; the argument string is passed
as a single `Message` (the handler parses its args as needed), not pre-tokenised field-by-field.
**`ECommandType`** routes it: `None 0, System 1, Server 2, Chat 3, Emote 4, Party 5, Guild 6, GM 7` — only
`Server (2)` commands are forwarded to the server; the rest are handled locally (channel switch, emote,
party/guild/GM paths).

## Correction — `GetURLToBrowserByType` is the event-page/shop browser launcher, NOT the ticket URL
`GetURLToBrowserByType(type)` (code 0x14558A330 → `FUN_14554c400`) is a switch mapping a browser-type byte
to a **plaintext** URL (so the earlier "clear-text obfuscated → live" note is wrong — the URLs are not
obfuscated):
`1 → forum.riseonlineworld.com/konular/xmas-snowman-etkinligi`,
`2 → forum…/yilbasi-ayaz-ata-etkinligi-2027.31190/`,
`3 → forum…/xmas-pvp-etkinligi-2027.31192/`,
`4 → shop.riseonlineworld.com/` (alt URL when flag `DAT_14c6602e8` set),
`5 → forum…/xmas-bingo-etkinligi-2027.31189/`,
`6 → forum…/xmas-bounty-etkinligi-2027.31188/`,
`7–16 (default) → www.riseonlineworld.com/`.
⇒ this is the **in-game "open event page / shop" launcher** (one URL per event/shop), **not** the support
ticket URL. The P8-T1 ticket URL (`?sessionKey=&user_id=`) is a separate WebTicketSystem call — the earlier
batch conflated the two; the ticket URL still needs its own function (or a live invoke) to pin.

---
Rows ticked: P9-107 (full), P9-090 (client-empty + struct), P9-001 (full); ticket-URL correction.
Evidence: live `read_list_enums`/`read_class`/`read_instance`/`read_function_props` on pid 22396 (build
3794) + Ghidra decompile/inspect at the returned addresses. No network addresses, no player/character
data, no keys; domains are game infrastructure.

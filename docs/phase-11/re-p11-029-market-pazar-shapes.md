# P11-029 — Market / pazar: hired merchant, stall click, buy-one, own-stall up/down, My Orders (static settle, 2026-12-31)

Consolidates the static shapes for every market flow the row names. Transports and capture status are
already proven in `docs/phase-9/sweep-market-p11-029.md` and `docs/phase-6/re-market.md`; this doc pins the
**request/reply field shapes** from the SDK structs, the build-17 catalog (`udp/rpcs`, `status = "verified"`
indices) and a fresh kismet read of the `SellingPazar` widgets. No PII, no IPs; addresses image-relative.

## Two transports
- **Player stall + auction-house actions** (set-up, buy, My-Orders fetch, give/remove orders) ride the
  **zone-UDP UE netcode** as `ModularPlayerCharacter_C` / `NPC_C` RPCs (verified by decoding real captures;
  `AuctionHouse_Buy_Items#67` decoded byte-clean over zone-UDP). **Not** zone-TCP 0x6x (no 0x6x family exists
  on the wire) and **not** Socket.IO — except:
- **The listing display only** (the offline-store / stall item list shown when you open a window) rides the
  `chat_auction` Socket.IO `pazarItems`/`pazarMessage {data, opType, PazarType}` event (TLS; payload values
  never captured, K93). `EPazarOpType`: **0 Offline, 1 Normal, 2 SellPazar, 3 BuyPazar**.

## Common item structs (SDK header, build-17)
- `PazarSlotInfo { Price: FString; Items: InventorySlotInfo }` (0x78).
- `PazarPreview { ItemId:i32; Duration:i32; Ruin:ItemRuinSlot; Gold:i32 }` (0x4C) — the replicated preview
  element a stall shows before purchase.
- `PazarAIinfo { PazarItemler: PazarSlotInfo[]; OwnerPlayerID:i32; SpawnLocation:Transform; FPlayerName; UnixTime }`.
- `InventorySlotInfo` (0x68): `ItemNum,Amount,SlotNumber,Duration,RemainingRentalTime,ExpirationTime,Ruin,SerialNum(i64),bFlag`.

## (a) Hired merchant + clicking the stall
- The hired shop is the `MerchantProxyLite_C` / `MercHantProxy` (`MerchantProxy_C`) actor (parents BP_NPC →
  BP_NPC_Base_C → MMOCharacter_C). It **replicates** `{PlayerID, PlayerName, PlayerRace, PazarType(EPazarOpType),
  PazarPreviewItem: PazarPreview[]}` and multicasts `UpdatePazarPreview#15` / `MultiCastPazarPreview`.
- **Clicking it opens the window off already-replicated data** — no request is needed: `OnRep_PazarPreviewItem`
  → `RecvPazarPreview` → `PazarGuncelle`/`PazarWidgetUpdate` fills the `SellingPazar`/`ShoOflineShowPazarMiniNormal_C`
  UI. Hired-merchant proxy nameplate = the owner's name; `m_unitType = 4`; `[Offline]` tag.
- **Hiring one** = `ModularPlayerCharacter_C.ServerBuyPazarKurNative#148(newPazarItemler: PazarSlotInfo[])`
  ("Pazar kur satın alma" — buy-order stall set-up). Routing impl `ServerPazarKurNativeBluprint` →
  `RO_ServerPazarKurImpl_PazarTypeRouter` (image-relative `0x14584CCC0`): PazarType 2 → `RO_PazarKur_Type2`
  (`0x1455573D0`), PazarType 3 → `RO_PazarKur_Type3a/b` (`0x145557020`/`0x145838D20`).

## (b) One piece bought from a stack
- c2s **`ServerPazarSatinAlNative(SlotIndex:i32, Count:i32)`** — **kismet-confirmed** from
  `SellingPazar_C."Item Satil Al"`: arg0 = `DropTargetSlot.DropSlotIndex` (the stall line clicked), arg1 =
  `Count`. Buying one piece = `Count = 1`.
- s2c reply **`ClinetPazarSatinAlNativeSuccesItem(SatinaAlinanItem: InventorySlotInfo, slot:i32, Adet:i32)`**
  — the bought item as a filled inventory slot, the stall line it came off (client subtracts `Adet` there),
  and the echoed quantity; the handler also writes the gold back.
- s2c refusal **`ClinetPazarSatinAlNativeFailed(ErrorNe:u8)`** — **1** no stall, **2** no item, **3** not
  enough (stock), **4** no gold.

## (c) Own merchant set up and taken down
- Pre-check: c2s `AskServerIfPazarCreationAllowed#260` → s2c `ClientPazarCreationNotAllowed#272` /
  `PazarKurmaFailed#301` on refusal.
- Set up: c2s **`ServerPazarKurNativeV2#155(IsOffline:bool, newPazarItemler: PazarSlotInfo[])`** (V1
  `ServerPazarKurNative#154` identical wire shape, legacy; client sends V2). Accompanied c2s by
  `SetPazarPlayerClinet#307(TargetPazarItemler, IsOfflinePazar:bool)`.
- **Take down**: c2s **`SocialSystemComponent_C.ServerOflinePazarClose#167`** (NetReliable|NetServer, **no
  params**).
- Item-sold / item-withdrawn broadcasts to viewers: s2c `PazarItemCekilldi#298` / `PazarItemlerBitti#299` /
  `PazarItemlerBittiSatinAlan#300`.

## (d) "My Orders" — one, then all
- Fetch: c2s **`ServerGetAuctionMyOrders(CheckForAutoRemove:bool)`** → s2c **`ClientReceiveAuctionMyOrders(
  MyOrders: PazarAIinfo, AuctionHouseType: EPazarOpType)`** — the own open orders (the window shows this list
  alone); `AuctionHouseType` 2 = sales, 3 = buy orders (the type a removal is sent with). `CheckForAutoRemove`
  true also auto-prunes expired listings server-side (sent `true` after a purchase, via `NotifyAuctionHouseUser`).
  Each order element has only market attributes (`Items.{ItemNum,Amount,SlotNumber,Duration,Ruin,RemainingRentalTime,
  ExpirationTime,bFlag(order state),SerialNum}`, `Price`, `PazarType`) — **no reason/source field**.
- Take back **one**: c2s `AuctionHouse_Remove_BuyPazar_Items#69(RemovedItem: InventorySlotInfo)` (cancel one buy
  order) or `AuctionHouse_Remove_Items#70(RemovedItem: InventorySlotInfo)` (remove one sale listing) — the entry
  exactly as `ClientReceiveAuctionMyOrders` had it. Removing **all** = the client sends one `#69`/`#70` per
  order. Fulfilling a buy order with goods = `AuctionHouse_Give_Items#68(RequesterId:i32, Adet:i32, ItemToSell:
  PazarSlotInfo)`. All are answered by s2c `ClientRefreshAuctionHouse#103 {}`.
- Error set (verified, `EAuctionHouseErrorCode`): 0 None, 6 Item_Not_Found, 9 Item_Already_Sold, 10
  Item_Amount_Insufficient, 11 Item_Price_Incorrect, 18 Zero_Price, 26 Insufficient_Balance, 28 Tax_Get_Err,
  … 29 (full list in `re-market.md`). Tax: stall (`PazarType != 2`) = `GameShopTax` flat on the seller;
  auction (`PazarType == 2`) = `GameAHTax[]` premium-scaled, 3 % off the seller's income (server-enforced; the
  client only renders the % in the confirm prompt).

## Verdict — **partly**
Every request/reply **shape, field, and code is settled statically** (buy args kismet-confirmed; all RPC
indices catalog-verified; reply/fail codes decoded). What only a recording can add, per the Dec-30 capture
sweep, is the on-wire **values/timing** for the flows no official capture holds: a **type-1 (Normal) hired
merchant** and `ServerBuyPazarKurNative#148`; an **online** personal stall (`IsOffline=0`) and the
**take-down `ServerOflinePazarClose#167`** (every captured stall was offline); and `#68`/`#69`/`#70`
(give/remove orders) — all zone-UDP-recoverable with one Dorion capture of those actions. The Socket.IO
`pazarMessage` **listing payload values** stay TLS-blocked (K93). The `PazarSlotInfo`/`newPazarItemler`
array-element inner type on the c2s set-up/hire bytes is the one remaining field-decode gap, which a hire/set-up
recording would close.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

# Phase 6 — Stall & auction house (full per-record pass)

Static kismet + prior social/zone RE. **Two markets, two transports:** the **player stall ("Pazar")** rides zone **UDP/TCP RPCs**; the **auction house** rides a dedicated **`SocketIOClient_auction` Socket.IO** channel. No PII.

## Player stall (Pazar) — zone RPCs (from the zone-gameplay RE)
- Buy: **`ServerPazarSatinAlNative`** (c2s) → **`ClinetPazarSatinAlNativeSuccesItem`** (s2c) with gold + item writeback (documented in the zone-gameplay/social-model work). Set-up/preview/offline-stall lists come via the pazar model (`pazarItems` / `pazarMessage` / `GetAllItems` in the social-records capture).
- Stall gating (distance/zone) is enforced on the buy path. The stall item array's inner element type was a prior gap (ArrayProperty "?") — see social-model notes.

## Auction house — `SocketIOClient_auction` (Socket.IO, controller)
- Socket lifecycle: `Socket Connected Auction` (E398) + the `SocketIOClient_auction` open/event bound-events (`SIOCOpenEventSignature`, `SIOCEventJsonSignature`).
- Events (from the social-records capture): `GetAllItems` / `pazarItems` (listing), create/preview, buy, orders (`GetMyOrders`), offline stall, limits & fees. The auction is JSON over Socket.IO, same server as chat/clan.
- `AuctionHouse*`-prefixed functions are aggregated across the god-widgets (`AnvilUprageUI`, `WBP_ItemProtection`, etc.) as forwarders; the real auction UI is the auction window + the `SocketIOClient_auction` payloads.

## Full per-record pass (2026-12-21)

### Auction house = the `chat_auction` Socket.IO service (catalog `socketio/events.toml`)
**Chat and auction share one Socket.IO listener**; the `Host` header tells them apart (`chat.` vs `auction.riseonlineworld.com`). Auth/handshake keys: `GUID` (per-connect nonce), `RND`, `TKN`. The service's event vocabulary:
- **client→server:** `ClientRegistration` (bind the socket), `chatMessage`, `pmBlock`, **`pazarItems`**, **`pazarMessage`**.
- **server→client:** `chatMessage`, **`pazarMessage`**.

So the **auction/stall-market records are `pazarItems` (listing) and `pazarMessage` (op + result)** — not bespoke event names. In the `social-records` capture (`auction-*.jsonl`) the `pazarMessage` payloads are keyed by **`opType`** with **`PazarType`**:

| `opType` | payload keys (non-PII) | meaning |
|---|---|---|
| `GetAllItems` | `PazarType`, `opType` | list all stalls/items of a pazar type |
| `0` | `MessageType` | a simple op/ack |
| `1` | `MessageType`, `PazarType`, `RightClickedPlayerId`, `ZoneId` | an op targeting another player's stall (open/preview by player id + zone) |

`PazarType` selects the market kind (player stall vs auction). The modeled payload field set (create/preview/buy/order/limit/fee) lives in `catalog/socketio/events.toml` under the `chat_auction` service (`pazarItems`/`pazarMessage`); per the catalog's own note the sub-event payloads were **never captured (K93) → guessed** — so the field *names* are modeled but values are not golden.

### Player stall ("Pazar") — zone RPCs (unchanged, cross-ref)
Buy stays `ServerPazarSatinAlNative` (c2s) → `ClinetPazarSatinAlNativeSuccesItem` (s2c) with gold+item writeback (zone-gameplay RE). The stall item ArrayProperty inner element type remains the prior gap (see social-model). Stall gating (distance/zone) is enforced on the buy path.

### Live / capture needs
- The `pazarItems`/`pazarMessage` **payload field values** (create/preview/buy/order/limit/fee) — never captured (K93); needs an auction-ops capture to go from modeled names to golden bytes.
- The **stall item ArrayProperty inner type**, the distance/zone constants, and the fee/limit formulas (server-side).

## P6-R7 — stall / auction market (static, 2026-12-22)
Two markets: **player stall ("Pazar")** = zone RPCs on `MMO_Native_Player`; **auction house** = `SocketIOClient_auction` JSON (shares the chat listener, `auction.` Host).
**`ServerPazarKurNative` vs `V2`:** identical wire signature `(IsOffline:bool, newPazarItemler:ArrayProperty)`, flags 0x80220CC0 (NetReliable|NetServer|NetValidate). The receive stubs (`@0x1455630B0` / `@0x1455632B0`) deserialize byte-for-byte the same; they differ ONLY in the vtable dispatch slot: **V1 `_Validate`+0xB80/`_Impl`+0xB88, V2 `_Validate`+0xB70/`_Impl`+0xB78** — two separate server implementations fed the same payload. **Live client sends V2** (V1 never observed → legacy); the behavioral delta is in the server `_Implementation` → needs the native body/capture. BP wrapper = `ServerPazarKurNativeBluprint(IsOfflinePazar, PazarType)`.
**"My Orders" record** (s2c `SetPazarPlayerClinet`-family → `AuctionHouseGetMyOrders`): each `PazarItemler[]` entry = `Items.{ItemNum, Amount, SlotNumber, Duration, Ruin(RuneValue), RemainingRentalTime, ExpirationTime, bFlag(order state), SerialNum(i64)}` + `Price`(string) + `PazarType`(byte). **NO "reason"/"source" field** — only market attributes.
**Failure codes `EAuctionHouseErrorCode`** (verified): 0 None, 2 Account_Based_Protection, 3 Update_Pazar, 4 Conflict_Pazar, 5 DB_Get_Items_Err, 6 Item_Not_Found, 7 Item_No_Serial, 8 Item_Duration, 9 Item_Already_Sold, 10 Item_Amount_Insufficient, 11 Item_Price_Incorrect, 12-17/29 Prem_Max_Items_Count_{FARM,ROYAL,BATTLE,XP,CRAFT,Unknown,ELITE}, 18 Zero_Price, 19 Zero_Items, 20 Zero_Gold, 21 Nothing_Updated, 22 Nothing_Refund, 23/24 Hash_Object_String_1/2, 25 Hash_Not_Equal, 26 Insufficient_Balance, 27 User_Incorrect, 28 Tax_Get_Err, 30 _MAX. (Prem_Max_Items_Count_* = per-premium listing cap = field AuctionHouseUsageLimit, server/premium-DB.)
**Tax:** **stall** (`PazarType != 2`) = `MMOGameState.GameShopTax` flat, shown to the **seller** in stall-setup ("Tax ({1}%):"). **Auction** (`PazarType == 2`) = `MMOGameState.GameAHTax[]` **premium-scaled** via `GetCalculatedAHTax(PremiumType)` (`MarketDiscountBonusPercent` reduces it), charged to the **buyer** at purchase ("You will pay a ({2}%) tax price. Are you sure?", GameAHTax[5]); `Tax_Get_Err(28)` guards the lookup. (Deducted side is server-enforced → capture to byte-confirm.)
**`pazarItems.hash`:** the `pazarItems` c2s request = `{character_id:str(6), session_key:str(20), hash:str(32)}`; `hash` = a 32-char integrity/auth hash; mismatch → `Hash_Not_Equal(25)` (+ Hash_Object_String_1/2 23/24). The hash construction formula = needs a capture (K93).
**`CheckForAutoRemove`:** the bool param of c2s `ServerGetAuctionMyOrders(CheckForAutoRemove:bool)` — when true the my-orders fetch also **auto-removes expired/completed listings** server-side; `NotifyAuctionHouseUser` calls it `true` after a purchase (post-buy cleanup). The order's only state marker is `bFlag` (listed/sold/expired, server-defined).
**(c) My-Orders shows NO non-market reasons** (Phase-7 table decision): the My-Orders widget renders only market fields (no reason/source label). Event-reward / lucky-draw / spin / store-refund are the **gold/BP/EXP change-LEDGER process-type enums**, NOT order-box entries:
- **`EBPChangeProcessTye`** (22): 0 None,1 Monster,2 Quest,3 Reward,4 UserKill,5 GMProcess,6 Skill,7 NpcShop,8 Trade,9 LuckyDraw,10 SpinBoardEvent,11 CrossExchange,12 EventReward,13 AuctionHouse,14 LuckyDrawWinner,15 LuckyDrawCancelled,16 ClanRefund,17 ItemRecoveryModule,18 SolaceReward,19 AwakeningLevel,20 BattlePointReset,21 ActionPointReset.
- **`EExpChangeProcessTye`** (18): …7 NpcShop,8 Trade,9 AuctionHouse,10 LuckyDraw,11 LuckyDrawWinner,12 LuckyDrawCancelled,13 ClanRefund,14 ItemRecoveryModule,15 SpinBoardEvent,16 SolaceReward,17 EventReward.
So the reasons live in the gold/exp log (these enums), with AuctionHouse as just one value; the Item-recovery buy-back box (`EDialogType::ItemRecovery=26`) is yet another separate widget.


## P6-R7 auction-tax CLARIFICATION (2026-12-22, peer check vs patch 9.5.0)
Public sources (patch note 9.5.0 + a player's numbers) say the auction tax is **3% taken out of the SELLER's income**. Re-checking the client: the AuctionHouse BuyingPazar flow only **DISPLAYS** the rate — `"You will pay a ({2}%) tax price. Are you sure?"` formatted from `GameAHTax[5]` / `GetCalculatedAHTax(PremiumType)` right before the confirm `SetVisibility(1)`. **There is NO client body that computes a buyer-side tax deduction** — the client neither subtracts nor adds the tax to the price it sends; it just shows the percent. So my earlier "the buyer pays it" was over-read from the confirm-prompt wording: the client only RENDERS the GameAHTax%, and the **actual 3% deduction (from the seller's income) is server-enforced** (consistent with the patch note). `Tax_Get_Err(28)` guards the server tax lookup. Net: the GameAHTax value is a display input; the deduction side/amount is server-side (seller-income 3%), not computed in any client body.

## MerchantProxy_C (hired player merchant) — client files, 2026-12-22
Asset `Content/MMO/AI/MerchantProxy/MercHantProxy` (class MerchantProxy_C).
- **Parents:** BP_NPC (`/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC`) → BP_NPC_Base_C → MMOCharacter_C (same lineage as Pet_C). So its net layout = MMOCharacter_C base + the pazar fields below; handle-by-handle net order/types are on the decoder side (not in a local reflection table), like Pet_C.
- **Which field opens the window:** the replicated **`PazarPreviewItem`** → **`OnRep_PazarPreviewItem`** fires → `RecvPazarPreview` / `PazarWidgetUpdate` open/fill the SellingPazar UI (`Content/MMO/Blueprints/UserInterface/SellingPazar/`, floating stall = `ShoOflineShowPazarMiniNormal_C`). So clicking the merchant opens the window off the already-replicated PazarPreview data; no extra request is needed just to open it.
- **RPCs / events:** `MultiCastPazarPreview` (Multicast — server broadcasts the stall preview to viewers), `PazarGuncelle` (fills/updates the stall item list), `PazarWidgetUpdate`, `RecvPazarPreview`, `ServerPazarItemCekmeCallback` (server callback for an item withdraw). Props: IsPazarBosaldi/IsPazarEmtpy (stall-empty flag), ItemID/ItemNum/Items/MerchantItem, LocalTempPazrSlot, m_unitType.
- **Fill a BUY stall by hand (R7):** the buy request is `ServerPazarSatinAlNative` → `ClinetPazarSatinAlNativeSuccesItem` (prior RE); the stall contents the buyer sees come from PazarPreviewItem/PazarGuncelle, not a per-open request.
- Live bytes (replicated prop net order, the open NetGUID) to be grabbed in part 2 if a MerchantProxy_C channel opens. No names/addresses/keys.

## Batch 2 — market windows string-scan (17.0.0, 2026-12-23)
Method: CUE4Parse save (combined .uasset) + string-scan. No names/addresses/keys (K125).

- **OfflineStore/AuctionHouse** (the Marketplace/"Buy Pazar"): socket event **`buy-market-blacklist`**; socket data arrays `pazarItemler`, `pazarMessage`; field **`PazarType`** (the 1/2/3 own-stall/marketplace/buy-order discriminator — native routing is the deferred Ghidra Q); keys `item_ids`, `price`, `amount`. Tax: "You will pay a ({2}%) tax price. Are you sure?" / "Tax price(2%) won't be received" (buyer pays ~2%); "Gold will be received / spent"; "Temp Auction House Infos Length : {1}". References SellingPazar_C + AuctionHouse_C.
- **OfflineStore/AuctionHouseDeatails**: buy-order detail — "Buy order [{name}]", "Buyer: {1}", "Store Buy", "Price : …m".
- **SellingPazar/SellingPazar** (main stall/marketplace UI): "Enter the item price", "Tax ({1}%):", "Item Price : {1} {0} Will you buy this item?", "Create buy orders on Marketplace", Buy/Sell, gold-color tags.
- **SellingPazar/BuyingPazar** (buy-order entry): "Buy Order", "Total Price:", "Buying price should be higher than 0.", "Insufficient gold.", "Enter an amount"; references WBP_PazarConfirm_C + AuctionHouse_C.
- **SellingPazar/WBP_PazarConfirm**: multi-item confirm — "I have checked all items and prices" + `PazarConfirmAccepted`.
- **AI/MerchantProxy/MercHantProxy**: `[Offline]` tag (the offline/hired-merchant marker; full RPCs in the earlier MerchantProxy_C section).
- WBP_CollectionRaceMain: no socket/collection strings in the widget itself — the CollectionRacePlus set is on ModularPlayerCharacter_C (functions OnSendClinetUpdateCollectionRacePlus{All,Fish,Gather,Task}, OnSendClinetCollectionRacePlus{Accept,Complete}Result); scan MPC for those event strings in a later pass.

## B4 (RE-MASTER-QUEUE) — ServerPazarKurNativeBluprint PazarType routing (Ghidra static, build-17, 2026-12-23)
`verified` from the decompiled impl. ServerPazarKurNativeBluprint (exec thunk 0x1455B20F0) unpacks two BP args — arg1 bool, arg2 byte = **PazarType** — and calls the impl RO_ServerPazarKurImpl_PazarTypeRouter (0x14584CCC0). The impl walks the player's pazar-item array (player+0x1D98, count +0x1DA0, 0x78-byte stride); on the first valid entry it switches on PazarType:
- **PazarType == 2** → `RO_PazarKur_Type2` (0x1455573D0), passed (player, arg1 bool, &itemArray, arg4, entry).
- **PazarType == 3** → `RO_PazarKur_Type3a` (0x145557020) then `RO_PazarKur_Type3b` (0x145838D20).
- **PazarType == 1 (or other)** → no action in this path (routed elsewhere / handled by ServerPazarKurNative / V2).
Siblings for later: ServerPazarKurNative exec 0x1455B1FC0 (→ vtable +0xBD8 kontrol / +0xBE0 kur), ServerPazarKurNativeV2 exec 0x1455B21C0, ServerBuyPazarKurNative exec 0x1455AF790 (impl FUN at its tail call — buy-order set-up). `AuctionHouse_Remove_Items_Client` not yet located (sparse strings; resolve via live UFunction lookup when a safe client is available). All addresses are module-relative to base 0x140000000 and renamed in the shared Ghidra project.

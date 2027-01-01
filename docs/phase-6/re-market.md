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

## Task 16: the stall, the hired merchant and the box, from the client's Blueprints (2026-12-22)

Read out of the Kismet bytecode of `ModularPlayerCharacter_C`, `MMOPlayerController_C`, `MerchantProxy_C`, `MerchantProxyLite_C` and of the widgets `SellingPazar`, `OfflineStore`, `OflineStoreItemDetails` (build 2026-12-04). The server halves of the Blueprints ship with the client.

### Opening (`ServerPazarKurNative`, server body)
| Case | What it does |
|---|---|
| attended stall | takes the goods out of the bag, sends `PazatKurmaInvYenileme` with what is left, then merchant state 1, then the preview |
| hired merchant (`isoffline`) | takes the goods out, spawns `MerchantProxy_C` (`PlayerID`, `OwnerPlayerName`, `MerchantItem`, a life span of `GetOflineStoreLifeCreate`), sends `PazatKurmaInvYenileme`, sets the owner's `OflineZoneID`; **no** merchant state |
| `EPazarOpType` 2 and 3 | `Create or Update AHProxy`: spawns, updates or removes a **`MerchantProxyLite_C`** (`PlayerID`, `PlayerRace`, `PlayerName`, `PazarPreviewItem`, `PazarType`), found again by player and type; an update is also sent as `UpdatePazarPreview` |

- `newPazarItemler[].Items.SlotNumber` is the slot of the bag; item 0 is an empty cell. A zone with `ZF_TradePlayerMercant` 0 opens none.
- **Two actors.** `MerchantProxyLite_C` stands for the *marketplace* orders of a player (type 2 sells, 3 buys): 592 captured opens, of the 174 decoded ones 167 have type 2 and 7 type 3. The hired merchant is `MerchantProxy_C`, a child of `BP_NPC_Base_C`; no capture has one and its replicated fields and handles are not in our tables. The click on an actor sends `GetPazarOflineServer` only after a cast to `MerchantProxy_C`.

### Buying
- `ServerPazarSatinAlNative(slot, Adet)`: `slot` is the place in the list. In `ClinetPazarSatinAlNativeSuccesItem` it is that place again: the client takes `Adet` pieces off `TargetPazarItemler[slot]` by itself, and a sold-out line becomes an empty record.
- `PazarItemCekilldi(ItemId, Count, CekenKisi)` goes to the owner at every sale.

### The box (`OfflineInventorySlot`)
| `ShopType` | The window shows |
|---|---|
| 1 | something sold: `Info` is read with `ParseOption`: `?PRC=` price, `?CNT=` pieces, `?ITN=` item name, `?BUY=` name of the buyer |
| 3 | `Info` as a plain name |
| other | the item `IvnItem` with its amount |

- `UnixTime` 0 shows no date. `OfflineZoneId` above 0 shows the button that sends the hired merchant away (`ServerOflinePazarClose`).
- Taking: `ServerGetOfflineInventorySlotItem(NPC, IvnItem.SlotNumber, IvnItem.ItemNum, IvnItem.Amount, isActionHouse)`, "take all" one call per entry in a burst. `ClientNativeNewOfflineShopItem(NewItem, SlotNumber)` is the answer to a take: the window drops that entry.

### Recorded on the official server (2026-12-22, build 2026-12-17)
Read with the recording readers of `phase-8/t28a-evidence`; no name, id or address was kept.

- **`MerchantProxyLite_C`:** 387 merchants in 459 opens (357 of type 2, 30 of type 3). The layout of our catalog reads every open to the last bit. Each carries exactly `RemoteRole` 1, `Role` 3, `Instigator`, `PlayerID`, `PlayerRace`, `PlayerName`, `PazarPreviewItem` with every member of every entry, and `PazarType`: 2 or 3, never 0 or 1. Only `PlayerRace` is missing in 5 opens: race 0 is the class default, which the engine does not send. `MerchantProxy_C`: none.
- `Instigator` is a pawn for 50 of them and null for the rest; one merchant was opened once with and once without: the owner's pawn while it is in the world.
- The preview has one entry per order with the price of one piece, 1 to 16 entries, the same item several times when there are several orders. 50 of 459 have exactly 16 and none has more, although Craft allows 20 orders: the list is probably cut at 16. It stands at the height of a pawn's own location.
- Every close is `Relevancy`. 2,370 updates repeat only the two roles; we do not know why and send none. The goods of no merchant changed while it was in view, so `UpdatePazarPreview` was not seen.
- **`SocialGameState_C`:** `GameShopTax` 2.0; `GameAHTax` ten numbers, all 3.0 except the sixth, 0.0. The setup window (`SellingPazar.PazarTax`) shows `GetCalculatedAHTax(own premium)` for type 2 and `GameShopTax` for every other type, and nothing while `GameAHTax` has fewer than 8 numbers. So the marketplace takes 3 % and a merchant 2 %. "Tax (0%)" is only the label's text before a rate is set, so it is no evidence for a stall without tax.
- **Marketplace window:** opened once, for 2.4 s. The client opened a connection of its own to `auction.` on the chat listener's port for just that time, separate from the chat connection, and closed it with the window. About 1.3 KB went up and 8.9 KB came down, encrypted, so its records cannot be read from a recording. No zone call went with it.
- **Not in the recording (20:11 to 21:56):** any call of a stall, a hired merchant, a purchase or the box, and any player in view behind a stall.

### Still open
1. ~~The replicated fields, handles and checksum of `MerchantProxy_C`~~: resolved, see the last section.
2. ~~What a player sends to fill a buy stall (R7)~~: there is no buy stall, see the last section.
3. Whether `PRC` is the price before or after the tax, what `UnixTime` counts, and when `ShopType` 3 is sent.
4. Which NPC opens the box window.
5. ~~What the sixth number of `GameAHTax` stands for~~: the window shows it when all own orders are taken back, which is free. We send 0.0 there.
6. Whether a stall its owner stands behind pays the 2 % too: the window shows it for that one as well, client text C8 names only the hired merchant. We take none.

## MerchantProxy_C (hired player merchant) — client files, 2026-12-22
Asset `Content/MMO/AI/MerchantProxy/MercHantProxy` (class MerchantProxy_C).
- **Parents:** BP_NPC (`/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC`) → BP_NPC_Base_C → MMOCharacter_C (same lineage as Pet_C). So its net layout = MMOCharacter_C base + the pazar fields below; handle-by-handle net order/types are on the decoder side (not in a local reflection table), like Pet_C.
- **Which field opens the window:** the replicated **`PazarPreviewItem`** → **`OnRep_PazarPreviewItem`** fires → `RecvPazarPreview` / `PazarWidgetUpdate` open/fill the SellingPazar UI (`Content/MMO/Blueprints/UserInterface/SellingPazar/`, floating stall = `ShoOflineShowPazarMiniNormal_C`). So clicking the merchant opens the window off the already-replicated PazarPreview data; no extra request is needed just to open it.
- **RPCs / events:** `MultiCastPazarPreview` (Multicast — server broadcasts the stall preview to viewers), `PazarGuncelle` (fills/updates the stall item list), `PazarWidgetUpdate`, `RecvPazarPreview`, `ServerPazarItemCekmeCallback` (server callback for an item withdraw). Props: IsPazarBosaldi/IsPazarEmtpy (stall-empty flag), ItemID/ItemNum/Items/MerchantItem, LocalTempPazrSlot, m_unitType.
- **Fill a BUY stall by hand (R7):** the buy request is `ServerPazarSatinAlNative` → `ClinetPazarSatinAlNativeSuccesItem` (prior RE); the stall contents the buyer sees come from PazarPreviewItem/PazarGuncelle, not a per-open request.
- Live bytes (replicated prop net order, the open NetGUID) to be grabbed in part 2 if a MerchantProxy_C channel opens. No names/addresses/keys.

### Compared with the bytecode and the recording above (2026-12-22)
- **The parents are confirmed**, and the layout since (last section).
- **The window is not opened by the replicated preview.** `OnRep_PazarPreviewItem` fills the board that floats above the merchant. A click casts the actor to `MerchantProxy_C` and sends `GetPazarOflineServer`; the goods come with its answer. So the request stays necessary, and the server answers it.
- **R7:** `ServerPazarSatinAlNative` buys *from* a stall. Goods go to a buy order with `AuctionHouse_Give_Items` (below).

## The marketplace window (static, 2026-12-22, for Task 17)
Bytecode of `AuctionHouse` (widget), `ModularPlayerCharacter.receivePazarMessageBP` and `MMOPlayerController` (build 2026-12-04). Nothing of it was seen on the wire: the recorded connection is encrypted.

**On the socket `auction.`, client to server**

| Event | Payload | When |
|---|---|---|
| `pazarMessage` | `{MessageType: 1, ZoneId, PazarType: 1}` | as soon as the socket is connected |
| `pazarMessage` | `{MessageType: 1, ZoneId, PazarType, RightClickedPlayerId}` | the window asks for a list; `RightClickedPlayerId` above 0 after a click on a merchant, else 0 or below |
| `pazarMessage` | `{MessageType: 0}` | the window closes |
| `hcr@es2` | `{PazarType, ItemName, IsSearchFullName}` | a search |

`PazarType` is `EPazarOpType`: **1 the merchants, 2 the sell orders of the marketplace, 3 the buy orders.** The catalog's names `own_stall` and `player_stall` for 1 and 2 are wrong.

**Server to client:** `pazarMessage` `{opType: "GetAllItems", PazarType, data: [...]}`. Another `opType` is ignored. Each entry of `data` is one seller:

| Key | Type | Meaning |
|---|---|---|
| `PlayerID` | number | the seller; compared with the clicked one |
| `ZoneID` | number | zone number with the channel; type 1 finds the name in the game state's channel list |
| `UnixTime` | number | the column of the time |
| `MerchantInfo` | text | a JSON object as text, below |

`MerchantInfo`: `fPlayerName` (text), `ownerPlayerId` (number: the `SellerId` of a purchase), `spawnLocation.translation` `{x, y, z}` (numbers), and `pazarItemler[]`: `price` (text) and `items`:
`itemNum`, `amount`, `slotNumber`, `duration`, `remainingRentalTime`, `expirationTime`, `bFlag` (numbers), `serialNum` (text), `ruin` with `slot1` to `slot4`: `isSlotEmpty`, `isSlotOpen` (true or false), `slotType` (text), `slotValue` (number), `limitedSlot` (text: `None`, `LeftEarring`, `RightEarring`, `LeftHand`, `RightHand`, `LeftRing`, `RightRing`), `ruinFlag` (text: `None`, `Expirated`), `ruinExpirationTime` (number). An entry with `itemNum` 0 is skipped.

**Calls in the zone**

| Call | Sent by | Parameters |
|---|---|---|
| `AuctionHouse_Buy_Items` | "Purchase" on an entry of another type than 3 | `SellerId` = `ownerPlayerId`; `Adet` pieces; the whole entry as it was in the list, `SerialNum` and `Price` included |
| `AuctionHouse_Give_Items` | "Sell" on an entry of type 3 | the same; it names no stack of the giver's bag |
| `ServerGetAuctionMyOrders(false or true)` | the tab of the own orders; true at another place of the window | |
| `AuctionHouse_Remove_Items_Client(entry, PazarType)` | taking an own order back | a client function; which server call it makes is not read |
| `ServerGetofflineinventory`, `ServerGetOfflineInventorySlotItem(null, slot, item, amount, true)` | the box, inside this window | as in the box window |

- **`SerialNum` comes back as it was listed**, as a text of up to 64 bits: a listing's own number can travel there, so that a purchase names the listing.
- Before a purchase the client itself asks for a free slot and for the weight.
- "First, you need to get the products from the My Orders section." is shown by the client.

## Task 17: orders, own orders, `MerchantProxy_C` (client bytecode, build 2026-12-04; read 2026-12-22)

### There is no buy stall
The widget `BuyingPazar` belongs to the marketplace's window. It calls `ServerPazarKurNativeBluprint(false, 3)`, which sends `ServerBuyPazarKurNative`: **buy orders of the marketplace.** They stand as a figure of their own (`MerchantProxyLite_C`, `PazarType` 3) and the player walks on, without a merchant state. `MultiCastAHPazar` and the state `MerchantStateBuying` are left over from an older build; we send neither. The buy stall of Task 16b is removed.

### Making orders
- Sales (type 2) go through the same native function. **Which of `ServerPazarKurNative` and `ServerPazarKurNativeV2` it sends for them is open** (question at the RE peer). Both have the same fields. Until then `StallRpc::set_up` takes V2, which was seen for a stall, for stalls and hired merchants, and the other one for the marketplace (`guessed`).
- The window makes orders only while none is open: one kind, one set at a time, 16 places. It also asks for 3 m to every other character.
- On success the own orders and the bag are sent again; a refusal is `PazarKurmaFailed`.

### Own orders
- `ClientReceiveAuctionMyOrders(MyOrders, AuctionHouseType)`: every message takes the place of the list shown. `bFlag` in it is only the flag of the item, no state of the order. `SlotNumber` is the place.
- Taking one back sends the entry as it came, `SerialNum` included: that is why it carries the number of the order. `AuctionHouse_Remove_Items_Client(entry, type)` presumably sends `AuctionHouse_Remove_Items` for type 2 and `AuctionHouse_Remove_BuyPazar_Items` for 3 (asked too); we take both for any own order.
- **After a purchase** the server half of `NotifyAuctionHouseUser` runs on the server; the client never sends it: the own orders, then `ClinetWriteLogFromServer(16, "Buying item operation completed successfully.", 6, false, 0)`. We add `ClientRefreshAuctionHouse`. A failure is `ClinetPazarSatinAlNativeFailed(code)`.

### The socket
- `pazarItems` is sent as soon as the socket is connected, together with the first `pazarMessage`. Its `hash` is an MD5 the client makes of a fixed text, the character id and the session key: it proves nothing the key does not.
- The window empties itself before it asks and adds every answer; without a search it shows 50 to 200 rows. A search is sent from 3 letters on.
- `slotType` is the client's name of the `ERuinType`, `LOCK` to `RUINTYPEMAX`. `UnixTime` is shown as a date in UTC. The seller's outer `UnixTime` moves to the second of a purchase (official recording of 2026-12-10, sweep A, `docs/phase-11/sweep-a-recorded-flows.md`): ours carries the later of the newest order and the last sale since the P11 follow-ups (the newest order without a sale is `guessed`).
- Entries of type 1 only offer the way there, so they carry no number of a listing.
- **Items nobody may order:** the window asks on the *clan* socket, `buy-market-blacklist {}`, and gets `message {type: "success", event: "buy-market-blacklist", item_ids: [{item_id: "<number as text>"}]}`. The official answer was recorded on 2026-12-10: 1204 items, kept in `config/market-not-ordered.txt` (setting `market_not_ordered_file`). They may still be sold.

### `MerchantProxy_C`
- Child of `BP_NPC_Base_C`; one replicated property of its own, `PazarPreviewItem` (handle 72, `COND_InitialOnly`; the bytecode marks it dirty with index 46, the first after the 46 of its parent), and one call of its own, `MultiCastPazarPreview` (field 187).
- **Checksum `0x013e581f`, computed** the way the engine computes it from the checksum of `AActor`; the same computation gives the captured value of `MerchantProxyLite_C`.
- The server half gives it the NPC number 8032 and the name `[Offline]-<owner>`, but on its own side only: neither the name nor `PlayerID` is replicated.
- `guessed`: that it carries what every captured actor of its parent class carries (roles, controller, movement mode), its health from the table of NPC 8032, that it has no actor id, that it closes with `Destroyed`.

### Still open
1. Which call the client sends for sales in the marketplace (above).
2. Whether a hired merchant has an actor id of the zone's TCP records, and what its name plate shows without one.
3. What the client sends as `ItemToSell` when several stacks would be needed; we take one stack that has all pieces and refuse otherwise.
4. The limits of buy orders without a premium, with Royal and with Complete, and whether orders may be made outside of Dorion.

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

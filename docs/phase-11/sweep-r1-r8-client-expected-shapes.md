> **CORRECTED by re-p11-b19-shapes-corrections.md** (recordings win, R-PROTO-10): R1 PlayerID/ZoneID/UnixTime are OUTSIDE MerchantInfo; itemNum is a JSON number; ClientRefreshAuctionHouse DOES exist; item_ids[] is the buy-market-blacklist key (not the list); 0x11 IS the buff-end (my stat-pair reading was another build); 0x31 holds only item arrays (saved buffs replay via 0x23). See the corrections doc + P11-034 clan-bank shapes there.

# Phase-11 sweep: R1–R8 client-EXPECTED s2c record shapes

**Goal:** so the local server can answer **before** the recordings exist, document the s2c record
shapes the **client** expects for the R1–R8 recording flows — i.e. the client's inbound/reply
handlers and the exact field keys/types each reads. This is the **client-side contract** (what the
BP/native code will try to read), **not** a capture. Pair with the capture-side doc
`sweep-social-logs.md` (which established which flows ride socket.io vs Zone-TCP) and
`re-p11-tranche-091-093-104-105-111.md` (socket request shapes).

**Build:** 2026-12-23 (CUE4Parse kismet, `RiseOnline-Win64-Shipping-Ingame_1701.usmap`).
**Method:** per-call BP-kismet parse. For each handler, the record key = the first string arg of each
`Get*Field("<key>")` call (`GetStringField`/`GetNumberField`/`GetBoolField`/`GetObjectField`/
`GetObjectArrayField`/`GetArrayField`; and the dev's custom `GetNumberField` = numeric-string→int).
`SetField`+`Emit` = the outbound request (shown only for orientation). Native opcode facts cross-cited
to `docs/PROTOCOL-SPEC.md`, `docs/opcode-fields-ghidra-summary.md`, `docs/c2s-rpc-registry.md`,
`docs/auxiliary-sockets.md`. No debugger; no ue5cedumper/x64dbg. All addresses image-relative.

**Carrier legend:** **SIO** = socket.io JSON (BP reads it with `Get*Field`); **TCP** = Zone-TCP binary
opcode (native handler, no BP JSON body); **RPC** = UE Client/Server UFunction (native marshalling, no
BP JSON body).

---

## R1 — market (pazar + auction house) — **SIO, fully BP-parsed**

**Carrier:** socket.io events `pazarMessage` (browse/stall + auction list), `hcr@es2` (obfuscated =
auction search by name), `buy-market-blacklist`. **There is NO native `ClientRefreshAuctionHouse`
RPC** (not in SDK; not an exec) — the "auction-house refresh" is just a `pazarMessage` s2c with
`opType:"GetAllItems"` / `PazarType:1`.

**Inbound handlers (BP):** `AuctionHouse_C::ExecuteUbergraph_AuctionHouse` (envelope + MerchantInfo
decode) and `AuctionHouse_C::ParseItemsArray` (per-item). `GetAllItems`/`AuctionHouseGetMyOrders`/
`AuctionHouseUpdateOfflinePazarList`/`AuctionHouseUpdateOflineInventorty`/`AuctionHouseAuctionHouseOpen`
are thin wrappers that jump into the ubergraph.

**s2c `pazarMessage` envelope — `ExecuteUbergraph_AuctionHouse` reads:**
- `MerchantInfo` — **string**, a *nested stringified JSON* blob (`Conv_StringToJsonValue` →
  `ValueFromJsonString` on it). Decodes to:
  - `pazarItemler` — **array** (the stall's item list; each element re-parsed, see R1-item below).
  - `items` — **object** (per-element item object inside `pazarItemler`).
  - `PlayerID` — **number**; `ZoneID` — **number**; `UnixTime` — **number**.
  - `fPlayerName` — **string** (stall owner name); `ownerPlayerId` — **number**.
  - `spawnLocation` — **object** → `translation` — **object** → `x`,`y`,`z` — **numbers**
    (stall world position).
  - `price` — **string** (per-entry gold price).
- `item_ids` — **ObjectArray** (top-level, the aggregated auction-house list form, read alongside
  `AuctionHouse_Remove_Items_Client`).

**R1-item — `ParseItemsArray` reads per item object:**
- `amount` — **number**
- `itemNum` — **GetNumberField** (numeric string → int)
- `ruin` — **object** → `slot1`,`slot2`,`slot3`,`slot4` — each an **object** with:
  - `ruinExpirationTime` — numeric-string→int, `ruinFlag` — **string**, `limitedSlot` — **string**,
    `slotValue` — **number**, `slotType` — **string**, `isSlotOpen` — **bool**, `isSlotEmpty` — **bool**
- `bFlag` — **number**, `serialNum` — **string**, `expirationTime` — **number**,
  `remainingRentalTime` — **number**, `duration` — **number**, `slotNumber` — **number**

**Request side (orientation only):** `FuncPazarMessage` → `pazarMessage {MessageType, ZoneId,
PazarType, RightClickedPlayerId}` (PazarType 1 = auction/all-items list, 2 = a player's personal
stall); `PazarCrypto` → `hcr@es2 {PazarType, ItemName, IsSearchFullName}`; `FuncBlackMarket` →
`buy-market-blacklist`.

**For the server:** a `pazarMessage` reply must carry `data[]` of objects whose `MerchantInfo` is a
**stringified** JSON of `{pazarItemler:[{items:{…R1-item…}, price, …}], PlayerID, ZoneID, UnixTime,
fPlayerName, ownerPlayerId, spawnLocation:{translation:{x,y,z}}}`; the auction-list form adds
`opType:"GetAllItems"` and a top-level `item_ids[]`.

---

## R2 — party & trade — **TCP (native); party-SEEK board is SIO**

Trade and the in-party member frame do **not** ride socket.io (confirmed: `Trade_C`,
`TradeDropSlotPanel_C`, `PartFrameMain_C`, `PartyFrame_C` have **0** `Get*Field` calls across 1432+
functions). Their s2c replies are **native Zone-TCP**; the BP only has typed fill-functions.

**Trade window — NATIVE (no BP body).**
- Invite/response opcode **0x25 INVITATION_RESPONSE** (handler `FUN_145640B70`; c2s echoes ack — see
  `pcap-c2s-parser-spec.md` 0x25 = party/trade accept/decline).
- Trade gold c2s `ServerTradeGold`(RPC 157){newExchangeGold: UInt64}.
- BP fill functions (on the HUD class, typed inputs from native, **not** JSON):
  `ShowTrade` / `TradeDecideUI` / `TradeItemAddSlot` / `TradeOkeyTarget` / `TradeCancel` /
  `SendTradeItem` / `SendTradeGold`, plus the duel/pvp/clan variants `DuelShowTrade`,
  `PvpTradeShowTrade`, `ClanPVPShowTrade`, `PartyVsTradeShowTrade` (each with its own `*TradeDecideUI`).
- UI the record fills (widget props): `OwnerTradeGold`/`TargetTradeGold` labels,
  `OwnerTradeCount`, `TradeLockCheck_OnlyYou`, `VerifyImageSelf`/`VerifyImageTarget`, the two
  `Trade(UI)_Overlay`s. The client expects: both parties' item slots, both gold amounts, each side's
  lock/accept flag, verify state.

**Party member frame — NATIVE (no BP body).**
- Opcode **0x81 GUILD_OR_PARTY** (handler `FUN_145647460`; "4 sub-ops; mixes u32, FString, pair-u32").
- BP fill functions: `PartFramePartyBarType`, `PartFrameUpdatePlayerLevel`, `PartFrameSyncDPSMeter`,
  `PartFrameSyncPlayerSkillDepot`, … (all typed, no JSON).

**Party-SEEK (LFG board) — SIO, BP-parsed.** (Not the same as the party member frame.)
- Carrier event `party-seek` (requests documented in the 091 tranche: `{action:"new"|"list"|"delete",
  …}`). Inbound parse: **`SekkingParty_C::ExecuteUbergraph_SekkingParty`**.
- Reply envelope: `{ page_count:<number>, results:[ {…seeker…} ] }`, each `results[]` entry:
  - `character_id` — **number**, `character_name` — **string**, `class` — **number**,
    `jobs` — read **both** as number **and** string, `level` — **number**, `min_level` — **number**,
    `max_level` — **number**, `awakelevel` — **number**, `nation` — **number**, `role` — **number**,
    `seek_open` — **number**, `type` — **number**, `zone_id` — **number**, `zone` — **string**,
    `title` — **string**, `current` — **string**.

**For the server:** trade/party-member → emit the binary 0x25/0x81 frames (no JSON). party-seek list →
emit socket.io `party-seek` reply `{page_count, results:[…the 17 keys above…]}`.

---

## R3 — clan bank — **SIO, fully BP-parsed** (contract present even though captures lacked it)

`sweep-social-logs.md` could not capture clan-bank events, but the **client contract is fully in the
BP**. Four socket.io events: `clan-bank`, `store`, `deposit`, `get-clan-balances`.

**`clan-bank` (the bank log/list) — `WBP_ClanBankLog_C`.**
- Request `CBL_Emit`: `{action, filter}` → `Emit("clan-bank")`.
- Reply top-level `CBL_OnData` reads: `type` — **string** (=="error" path), `message` — **string**,
  `action` — **string** (dispatch: "logs" | "get").
- Per-row `CBL_FillLogs`: `character_name` — **string**, `created_at` — **string**,
  `item_name` — **string**, `text` — **string**.
- Row meta `CBL_RowMeta`: `amount` — **number**, `gold` — **string**, `kind` — **string**,
  `type` — **string**.
- Header/balance `CBL_FillInfo`: `is_premium` — **number**, `gold` — **string**.

**`store` (clan warehouse item list) — `ClanWareHouse_C::ExecuteUbergraph_ClanWareHouse`.**
- Envelope `{ results:[ … ] }`, each entry: `id` — **number**, `warehouse_slot` — **number**,
  `resource_id` — GetNumberField (num-string→int), `resource_quantity` — **string**,
  `type` — **string** (=="item"). (`ClanWareHouse_C::FuncStoreHistoryEmit` emits `store`.)

**`get-clan-balances` / `deposit` — `ClanDonate_C::ExecuteUbergraph_ClanDonate`.**
- Top-level treasury totals: `total_cash`, `total_price`, `total_bp`, `total_action_point` — **all
  strings**.
- `results:[ {…donation log…} ]`, each: `created_at` — **string**, `value` — **string**,
  `field` — **string**, `character_name` — **string**.
- Emitters: `FuncBalanceDoonateEmit`/`NewBalancesEmit`/`NewBalancesAllEmit` → `get-clan-balances`;
  `FuncDepoistEmit` → `deposit`; `FuncStoreHistroyEmit`/`NewFunction` → `store`.

**`ClanResourcesLog_C::ExecuteUbergraph_ClanResourcesLog`** (resource/building log, sibling of the
bank log): `character_name`, `created_at`, `field`, `text`, `value` — all **strings**.

**For the server:** `clan-bank` → `{type, message, action:"logs"|"get", … rows with
character_name/created_at/item_name/text/amount/gold/kind/type, is_premium}`; `store` →
`{results:[{id, warehouse_slot, resource_id, resource_quantity, type:"item"}]}`; `get-clan-balances`
→ `{total_cash, total_price, total_bp, total_action_point, results:[{created_at, value, field,
character_name}]}`.

---

## R4 — death & buffs — **NATIVE (TCP/RPC); no BP JSON body**

> **Opcode-number caution:** the task's "`s2c 0x11` end-of-buff" is **KO-lineage numbering and does
> NOT match this build.** In this client build, **`0x11` = `U8_U32_U8_UPDATE`** (mini stat-pair:
> `u32 field_id + u32 value` → `MMOClient_SetStatPair` `FUN_1457B2780`; HP/MaxHP, MP/MaxMP, Exp/Next,
> Lv/Gold), handler `FUN_145643100`. It is **not** a buff record. The real buff/death records in this
> build are below.

- **Buff apply / skill effect:** **0x26 SKILL_EFFECT/BUFF_APPLY** — handler `FUN_14563B7B0`, 15/43B:
  `u8 hasTgtPos + u64 id + u8 zone + u8 + u32 skill + opt(u32 + 3× u64)`. (Buff end is signalled by a
  re-apply with a new duration / a stat clear, not a dedicated opcode.)
- **Saved-magic the client reads on LOGIN:** carried inside **0x31 INVENTORY_FULL_SYNC** — handler
  `FUN_14563AAD0` (~1KB+): "3 bag arrays, 2 FStrings, timestamps, **buff-slot array** (15-slot buffs +
  timestamps), quickslot array" → finishes at `MMOClient_ApplyInventorySync` `FUN_1454EA5B0`. The
  client re-hydrates active/saved magic from this 15-slot buff array at login — **native, no BP JSON**.
  - c2s trigger: `Server_RecastSavedMagic`(RPC 136){strPlayerName: Str, BuffType: Int}.
- **Death / HP→0 + respawn:** char state via **0x13 CHAR_STATE_STRUCT** (`FUN_145647DF0`) and the 0x11
  stat-pair (HP→0); `DeadPlayerDialog_C` is **native-driven** (1160 funcs, **0** `Get*Field`).
  Respawn is c2s `MulticastAgreeReSpawmEmit` (see P11-066).

**For the server:** emit buffs as 0x26 frames; on login include the 15-slot buff array in the 0x31
full-sync (with timestamps); there is **no** JSON record for any of these.

---

## R5 — shop / box / costume — **NATIVE UE RPC; no BP JSON, no socket**

The panels `NpcSellTablo_C`, `SellingInventory_C`, `DropBoxWidget_C`, `SpecialBox_C`, `DropBox_C` have
**0** `Get*Field` and **0** `Emit` — everything rides UE Client/Server RPCs; results arrive as typed
params into HUD callbacks (not JSON). Result codes are `ErrorCode` enum ints.

**NPC shop (list + buy/sell result).**
- c2s `SendServerShopBuying`(RPC 225){BuyingPacket: Array, ShopNpc: Object},
  `SendServerShopSelling`(RPC 226){SellingPacket: Array, ShopNpc: Object}.
- Native `ServerBuyingItemNative(Buying[], ShopGrup→, ErrorCode→, SellGoldLost→, pTargetNpc) → bool`
  (`ShopGrup`, `ErrorCode`, `SellGoldLost` are out-params). Shop open + list is native
  (`NpcSellingUIShowNpcShop`); failure → `NpcSellingUIShopError`. The reply the client reads = the
  **inventory/gold writeback + ErrorCode**, not a JSON record.
- `BuyingPacket` struct is at SDK `//Script/RiseOnline/BuyingPacket`.

**Box open (result).**
- c2s `TryToLootBox`(RPC 250){TargetBox: Object}, `TryToLootBoxSpecialbox`(RPC 251){TargetBox: Object}
  (both **implemented** in registry); loot pull `ServerLootItemGet(SlotIndex, OpenBox:DropBox)`.
- HUD state: `CurrentOpenLootBox:DropBox_C`, `SpecialOpenLootBox:SpecialBox_C`. Reply = loot/inventory
  writeback (native), surfaced via `DropBoxOpenWidget`.

**Costume / item upgrade (result).**
- c2s RPCs: `Server_JewelryUpgradeRequest`(140){Type:Enum, MainItemSlot:Byte, MainItemID:Int,
  RequiredItems:Array, Materials:Array}, `Server_RewindableUpgradeRequest`(142){…,
  RewindableUpgradeAsset:Object}, `ServerUprageItemBp`(306){Type:Byte, itemslot:Byte,
  SlotScrollArray:Array, AnvilActor:Object, PriceType:Enum, PriceValue:Int, ExBoosterPercentage:Double},
  `Server_ExchangeItemRun`(91){pTargetNpc, RequiredItemID, RequiredSlot}, `Server_CrossExchange`(89).
- Result delivered to HUD BP callbacks with **typed params** (ResultCode / new item id / ruin), **not
  JSON**: `AnvilUprageUIUpgradeResultCallback`, `AccessoryUprageUIJewelryUpgradeResultCallback`,
  `RelicUpgradeUIRewindableItemResultCallback`, `ExchangeExchangeResult`, `DismantleDismantleResult`,
  `ItemProtectionProtectionResult`. (`AnvilUprageUIUpgradeRequiredItemListCallback` fills the required
  list.)

> Not R5: the "Showroom"/`WBP_WingPreview` web cash-shop is HTTP `api.php` (`category_id`,
> `formatted_price`, `price_type`, `stock`, `item_id`/`item_id_1`, `do=info`→`{type,success,balance}`)
> — see `re-p11-batch17-showroom-*`. That is the *premium costume store*, not the item costume-upgrade.

**For the server:** reply to shop/box/upgrade with the corresponding native RPC callback carrying an
`ErrorCode` + the inventory/gold/item writeback; there is no JSON record to shape.

---

## R6 — whisper + item-link — **NATIVE; chat widgets have 0 BP JSON reads**

All chat widgets (`ChatWindow_C`, `ChatLine_C`, `PrivateChatLine_C`, `DeadChatLine_C`, `ChatInput_C`)
have **0** `Get*Field` and **0** `Emit`: the chat socket JSON and the TCP chat opcode are **parsed in
native code** and delivered to the BP as typed fields (`ActivateWhisperChannel`,
`ChatWindowGetChatScrollBoxwhisper`, the whisper/`PrivateChatLine` panels).

**Whisper — socket.io path (native-parsed `chatMessage`).**
- s2c envelope: `{PlayerId, PlayerName, PlayerNation, channelId, isGM, MessageType, Message, address}`
  (`auxiliary-sockets.md` §6.1). `address` = sender socket **ip:port** (leaks real IP on production —
  redact in any artifact).
- `MessageType` for whisper: **6** per `sweep-social-logs.md` (tester self-labeled: 1=All, 2=Zone,
  4=Party, 5=Clan, **6=Whisper**, 8=Global, 12=Alliance). **Discrepancy to flag:** the local-emulator
  `auxiliary-sockets.md` lists 1=whisper/2=general/5=clan/8=party — the two enums disagree; the
  self-labeled capture (6=whisper) is the empirical one. c2s whisper targets by `RMP` (single recipient
  id); proximity chat uses `IRP` (id array).

**Whisper — Zone-TCP path.** `0x14 CHAT_PRIVATE` — handler `FUN_14563BE00`:
`u8 sub + u8 flag_a + u32 + FString name + (u8 + u64 + u32)`.

**Item-link — Zone-TCP `0x27 CHAT`** (the task's `0x27 chat_item_link`). Handler `FUN_1456432C0`
(`MMOClient_Handle_0x27_Chat`, 11.3KB), dispatcher case 0x26. **Sub-ops 2..8 = Whisper / Party / Guild
/ System / Channel**, each record: **`FString sender + FString body + u32 id + u32 color + u8 flag`**.
The shift-clicked item link is **markup embedded in the `body` FString** (the socket `chatMessage`
only ever carries the plaintext the player typed — the link is encoded on this TCP opcode instead, see
`sweep-social-logs.md` P11-069). Native — **no BP body**.

**For the server:** whisper delivery → native frame (socket `chatMessage` MessageType 6 to the
recipient socket, or TCP `0x14`); item-link in Say/Clan → TCP `0x27` sub-op N with `{sender, body
(with the link markup), id, color, flag}`. No BP JSON record is read for either.

---

## Summary table

| Flow | Carrier | BP inbound handler (or "native") | What the client reads |
|---|---|---|---|
| **R1** market | SIO `pazarMessage`/`hcr@es2` | `AuctionHouse_C::ExecuteUbergraph` + `ParseItemsArray` | `MerchantInfo`(stringified)→`pazarItemler[]`{items,PlayerID,ZoneID,UnixTime,fPlayerName,ownerPlayerId,spawnLocation.translation{x,y,z},price}; per-item{amount,itemNum,ruin.slot1-4{ruinExpirationTime,ruinFlag,limitedSlot,slotValue,slotType,isSlotOpen,isSlotEmpty},bFlag,serialNum,expirationTime,remainingRentalTime,duration,slotNumber}; list form `item_ids[]`+opType"GetAllItems". No native ClientRefreshAuctionHouse. |
| **R2** trade | TCP native | — (no BP JSON) | 0x25 INVITATION_RESPONSE; ServerTradeGold(157); fill fns ShowTrade/TradeDecideUI/TradeItemAddSlot |
| **R2** party frame | TCP native | — | 0x81 GUILD_OR_PARTY; PartFrame* fill fns |
| **R2** party-seek | SIO `party-seek` | `SekkingParty_C::ExecuteUbergraph` | `{page_count,results:[{character_id,character_name,class,jobs(num+str),level,min_level,max_level,awakelevel,nation,role,seek_open,type,zone_id,zone,title,current}]}` |
| **R3** clan bank | SIO `clan-bank`/`store`/`deposit`/`get-clan-balances` | `WBP_ClanBankLog_C`, `ClanWareHouse_C`, `ClanDonate_C`, `ClanResourcesLog_C` | clan-bank:{type,message,action; rows{character_name,created_at,item_name,text,amount,gold,kind,type,is_premium}}; store:{results:[{id,warehouse_slot,resource_id,resource_quantity,type:"item"}]}; balances:{total_cash,total_price,total_bp,total_action_point,results:[{created_at,value,field,character_name}]} |
| **R4** death-buffs | TCP native | — (no BP JSON) | **0x11≠buff in this build** (=stat-pair). Buff=0x26; login saved-magic=0x31 15-slot buff array+timestamps; c2s Server_RecastSavedMagic(136). DeadPlayerDialog native. |
| **R5** shop/box/costume | RPC native | — (no BP JSON) | shop SendServerShopBuying(225)/Selling(226)+ServerBuyingItemNative(…,ErrorCode→); box TryToLootBox(250)/Specialbox(251); upgrade JewelryUpgrade(140)/Rewindable(142)/UprageItemBp(306)/ExchangeItemRun(91)→HUD *ResultCallback typed params |
| **R6** whisper+item-link | native (SIO `chatMessage` + TCP 0x14/0x27) | — (no BP JSON) | chatMessage{PlayerId,PlayerName,PlayerNation,channelId,isGM,MessageType(6=whisper*),Message,address}; TCP 0x14 CHAT_PRIVATE; **0x27 CHAT sub-ops 2..8 = {FString sender, FString body(item-link markup), u32 id, u32 color, u8 flag}** |

\* MessageType whisper=6 per self-labeled capture; `auxiliary-sockets.md` local emulator lists 1 — enums disagree, flagged.

## Caveats / open points
- **R1** `GetNumberField` (`itemNum`, `resource_id`) means those arrive as **numeric strings** on
  the wire and are parsed to int client-side — do not send them as JSON numbers.
- **R4** the "0x11" label is KO-lineage and wrong for this build; shapes above are the real build
  opcodes. "end-of-buff" has no dedicated opcode (re-apply/clear semantics).
- **R5** result-code integer enums (`ErrorCode`, upgrade `Type`) are not enumerable from the BP; a
  capture or the server DB is needed for the value sets.
- **R6** whisper MessageType enum conflict (6 vs 1) is unresolved; prefer the self-labeled 6.
- R2 trade / R4 / R5 / R6 are **native** — a byte-level server must emit the TCP/RPC frames; there is
  no JSON record for the client to read, so `sweep-social-logs.md`'s "needs recording" for those is for
  the *binary* wire, which these BP bodies cannot supply.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

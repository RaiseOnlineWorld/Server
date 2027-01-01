# Phase 11 sweep A: market, trade, party, clan, king and chat rows from the held recordings (2026-12-29)

Rows: P11-029, P11-030, P11-032, P11-034, P11-038, P11-055, P11-060, P11-067, P11-068, P11-069.

**Sources.** The official recordings of 2026-12-06 (`full-proxy-…190608`, `proxy-…195717`), 2026-12-10
(`proxy-…214036`, `proxy-…220526`), 2026-12-12 (`phase3-official-…`, `phase3-anvil-…`), 2026-12-22
(`official-drop-all-MERGED`), 2026-12-25 (`official-20261225-180854`, `official-drops-…185119`) and 2026-12-26
(`official-session-…021003`). Read only through the project's readers (`tools/drop-tables` `zone_udp`/`zone_tcp`/`masking`,
`tools/capture-inventory` `capture_tally` handle tables) under `capture-lock.sh`, with the build layer of each
recording (2026-12-04 for 12-06 to 12-12, 2026-12-17 for 12-22, 2026-12-23 for 12-25/26). Game texts were named only
through `Hidden.known` against texts our code and docs already hold; every other text stays a length. The Socket.IO
sides come from the plaintext records the prototype's proxy kept (`logs/pcap/{chat,clan,auction}-*.jsonl`, 12-06 to
12-26), read for shapes and numbers only. No name, id, key or address of the recordings is kept here.

Note on the tool: the current `ro-pcap walk-zone` reads every recording with the newest catalog, so on the recordings
of build 2026-12-04 it names calls wrongly (the field indexes moved). The Python readers with `--build` do not.

## P11-029: market (partly closed)

### Recorded: a figure of the marketplace clicked, one piece bought from a stack (2026-12-10 22:12-22:13, build 2026-12-04)
1. The figures in Dorion are all `MerchantProxyLite_C` of `PazarType` 2 (sell orders of the marketplace); no
   `MerchantProxy_C` (hired merchant) is in any recording, and the socket's list of type 1 (`PazarType` 1, merchants)
   came back empty in all three sessions that asked for it.
2. **The click sends no zone call.** The client asks the auction socket: `pazarMessage {MessageType: 1, PazarType: 2,
   RightClickedPlayerId: <the seller>, ZoneId}` (on the socket's first connect also `{MessageType: 1, PazarType: 1,
   ZoneId}` and `pazarItems`). The answer `pazarMessage {opType: "GetAllItems", PazarType: 2, data: [one seller]}`
   holds exactly the clicked seller (`PlayerID` = `RightClickedPlayerId` = `ownerPlayerId`). Closing the window sends
   `{MessageType: 0}`.
3. **The purchase** (one piece of a stack of 27):
   - c2s `AuctionHouse_Buy_Items {SellerId, Adet: 1, ItemToBuy: <the entry as listed>}`: `Amount` is the whole stack as
     listed (27), `SerialNum` 0 for a stack, `Price` the text of the price of one piece.
   - +148 ms s2c `ChangeGoldClinetSend {TypeValue: 1, newGold: price × Adet, CurrentGold}`: the buyer pays the listed
     price, no tax on top.
   - +185 ms TCP `write_log_from_server (16, "Buying item operation completed successfully.", 6, false, 2)`.
   - +228 ms s2c `ClientRefreshAuctionHouse {}`; the client asks the socket again; the entry shows 26 pieces, and the
     seller's outer `UnixTime` is now the second of the purchase (it was 463 s old before).
   - **Nothing else**: no `ClientReceiveAuctionMyOrders`, no bag record, no `ClientReceiveLoot`: the piece goes to
     the box (seen there on 2026-12-25, below).
4. The whole list (`RightClickedPlayerId` 0) held 50 sellers, never more (238 and 235 orders, 1 to 10 per seller,
   sellers of channels 1 and 2 of Dorion together). `MerchantInfo.unixTime` was 0 in every entry; the outer
   `UnixTime` is a Unix second. A stack has `serialNum` "0", a single item its own serial.

### Recorded: four purchases, a refused one, My Orders and the box (2026-12-25 18:22-18:43, build 2026-12-23)
- Four purchases answered exactly as above (gold change +130 to +165 ms, the line, refresh +80 ms after the gold).
- **A purchase the gold does not cover** (268,888,887 asked, 14.5 million held; a single item with its serial):
  the only answer was TCP `write_log_from_server (16, "Insufficient Balance.", 2, false, 2)`. No
  `ClinetPazarSatinAlNativeFailed`, no refresh.
- **My Orders:** `ServerGetAuctionMyOrders {CheckForAutoRemove: true}` → `ClientReceiveAuctionMyOrders` after 185 to
  195 ms (its body is not read by the Python reader: a rotator type).
- **The box:** `ClientNativeOfflineShopInventorty {InventoryList: [{IvnItem, ShopType, UnixTime, Info}], OfflineZoneId:
  -1}`. A bought piece arrives with `ShopType` 1 and `UnixTime` the Unix second of the purchase; `IvnItem.SlotNumber`
  is the box entry's own number (5 to 7 digits), not a place. `Info` is a text of 32 to 49 bytes (not a known game
  text; probably names, not read).
- **Taking from the box:** `ServerGetOfflineInventorySlotItem {NPC: null, itemslot: <the entry's number>, ItemId,
  Amount: <the whole entry>, isActionHouse: true}` → `ClientNativeNewOfflineShopItem {NewItem: <the bag slot>,
  SlotNumber: <the entry's number>}` and the whole box again, twice (~250 ms apart). One take was refused with a TCP
  line of 51 bytes (16, 2, false, 2), text not among the known ones; the same take succeeded 33 s later.

### Our answers changed to the recording (this sweep)
- `Player::deal_done_line`: window group `Item` (2), not the body's 0.
- `Instance::deal_done`: after a purchase (`AuctionHouse_Buy_Items`) no own orders are sent; after goods given to a buy
  order they still are (no such deal recorded, `guessed`).
- A marketplace purchase the market refuses for gold: the line "Insufficient Balance." (16, 2, false, `Item`) alone,
  no `ClinetPazarSatinAlNativeFailed`.
- Register: the My Orders row now says `ShopType` 1 and `UnixTime` of a bought piece are observed.

### Left of P11-029 (recording)
A hired merchant (type 1) clicked and bought from, an own merchant set up and taken down, an own sell order made and
taken back from My Orders (one, then all), goods given to a buy order. Steps: own merchant in Dorion with two lines,
then take it down; one sell order in the marketplace window, then take it back in My Orders; a second client buys
from it. Also seen but not changed: our seller entry's `UnixTime` is the oldest order's time, the official one moved
to the last sale.

## P11-030: party and trade (partly)

- **A trade request the asker withdraws** (2026-12-06 19:12, 2026-12-25 18:30): `SendServerTradeTarget
  {TradeTargetPlayer, TradeType}` (`TradeType` not sent in 12-06, 1 on 12-25), the asker's `ServerTradeCancelWait {}`
  after 1.1 and 1.4 s, then `ExchangeCancelClinetSend {TypeValue: 3}` to the asker after 45 and 105 ms. Ours does the
  same (`udp.trade.cancel.request`).
- `SendServerTradeBLock {isTradeBlock: true}` and `false` 32 s apart (2026-12-12): no answer of the server.
- **Party invites** (`party_invite {user_id}`, TCP, four times on 12-06, 12-10 and 12-25): no record answered the
  asker within 10 s; the targets did not answer either (no accept or refusal is in any recording).
- Left (needs a second player, RECORDING-PART2 step 8): invite accepted and refused, shared kills, leave, a trade
  done and one cancelled from the open window.

## P11-055: king and castle (partly)

`SocialGameState_C`, the same in all six sessions of 2026-12-10 to 2026-12-26 (builds 2026-12-04 to 2026-12-23):

| Field | Value |
|---|---|
| `KingSystemInfo.LunaskarKingSystemDetails.TaxValue`, `…ProteanKingSystemDetails.TaxValue` | 3 and 3 |
| `CDWOptions.MaxTaxPercent`, `LunaskarTaxPercent`, `ProteanTaxPercent` | 5, 5, 5 (`MinTaxPercent` never sent: 0) |
| `CDWOptions.MaxTaxGoldBalanceValue` | 4,000,000,000 |
| `CDWOptions.TaxGoldBalance` | 165,965,379 (Lunaskar 12-10), 459,198,916 (Dorion 12-10), 214,733,582 (12-12), 781,458,115 (12-22), 1,773,298,686 (12-25 and 12-26) |
| `GameShopTax` | 2.0; **3.0 in the Land of Despair (zone 15000)** on 12-26 |
| `GameAHTax` | ten numbers, 3.0 but the sixth 0.0 |

- Done: content 0926 sets `castle_war.maximum_tax_balance` 4,000,000,000 (seed and migration, tests in `ro-import`
  and the heavy `phase7_events_real`).
- **For the user:** the castle share is 3 % by K229 (3); the official window shows 5 % (Max, Lunaskar and Protean), as
  PN 10.0.6 says. We still send 3 for all four and `MinTaxPercent` 3 where the official sends nothing.
- We do not send `KingSystemDetails.TaxValue` (what the client does with it is not known): it is 3 for both nations.
- Left: the king's treasury, notices and bonus events, the price of a clan boss entry: the kingdom and clan boss
  windows, recorded.

## P11-032 and P11-068: lucky draw (still open)

- Every recorded `lucky` exchange is on the clan socket (`list`, `detail`, `participants`, `joined`), plus pushes:
  `lucky-message` `lucky_joined` and `status` (`notify_type` "0", `lucky_status` 1, every 6.0 s). Nothing recorded a
  `join`, a `winners` answer or the subevent socket; `logs/pcap/luckydraw-*.jsonl` are all empty.
- The draws of 2026-12-06, 12-10 and 12-12 ran **16:00 to 21:00 UTC** (created 16:00Z, `expiration` 21:00Z, 19:00 to
  24:00 Turkish time). No session ran at 21:00 UTC, so no draw ending was recorded.
- Recording steps: be logged in with the clan socket and the subevent socket recorded across 21:00 UTC (24:00 local),
  buy one ticket (`join`) before, open the result window (`winners`) after; the zone UDP for
  `Client_LuckyDrawInterplayResult` and `Client_LuckyDrawRollingResult` at the same time.

## P11-034: clan bank (still open)
No recording holds a clan bank call (`Server_ClanBankaIslem` that the newest `walk-zone` names in 12-10 is a misread of
the old build). RECORDING-PART2 steps 19 and 22 stand.

## P11-038: whisper (still open)
One whisper was sent (2026-12-10 22:06): c2s `chatMessage {Message, MessageType: 6, RMP}`; nothing came back to the
sender within 6 s, as ours (no echo). No whisper was received in any record, so the s2c shape at the target stays
guessed: a second player must whisper to the recorded one.

## P11-060 (still open)
Nothing new: no box that cannot be opened, no costume upgrade, no hiding seen from a second client; the anvil
recording of 2026-12-12 holds 4 `ShowAnvilFx` and no long series of tries on the zone UDP.

## P11-067: clan shouts (still open)
All socket records hold one `shout-monsterinfo` (2026-12-12: `target_name` "Soul Portal", `ai_hpturn` 0,
`ai_hpturnmax` 0, `respawn_type` 1, `room_type` 5, `proc_idx` 1, Haddar Lighlands 1), the one the catalog knows, and 32
`shout-iteminfo`: `shout_type` 2 with `Exchange` (14) and `Crafting` (6), 4 (8) and 5 (4) with `BlackSmith`; none for a
rare drop. RE question: what the client's shout widget shows for `ai_hpturn`/`respawn_type`.

## P11-069: item share in chat (still open)
Still one `chat_item_link` (2026-12-26 02:29:55, `chat_type` 16). The Say messages of 12-06 and 12-10 carried none. A
share in Say and one in Clan chat, a second client watching, stays the step.

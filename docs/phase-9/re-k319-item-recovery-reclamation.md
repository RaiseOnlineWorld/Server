# K319 — item-recovery & Gift-of-Reclamation client socket contract (2026-12-25)

Answers the six client questions for K319 item recovery, from the build-17 UI Blueprint
Kismet (cue4parse) of `Item-recovery` (`/Game/MMO/Blueprints/UserInterface/Item-recovery/
Item-recovery`) and `WBP_GiftofReclamation` (`…/OfflineStore/WBP_GiftofReclamation`), tracing
the per-emit `SetStringField` chain (socket.io request keys = the chain in the emitting
function, [[socketio-trace-setfield-chain]]). Two distinct socket events are involved. No
player data (structure only; `character_name` is a reply key, never a value here).

## The two events

| event | emitting WBP | request (SetField chain) | reply parsed keys |
|---|---|---|---|
| `item-recovery` | Item-recovery | list: `item-recovery` with **no `action`** (default fetch); buy: `{action:"buy", buy_id, buy_index}` | `results[]` of `{buy_index, buy_id, buy_price, amount, type, itemId, is_claimed}` |
| `item-failed-pool` | WBP_GiftofReclamation | `{action:"list"}` | `results[]` of `{character_name, item_id, …}` |

## Q1 — item-recovery request keys + how the list is asked

- **List** is requested by `FuncReocveryEmit`: it emits `item-recovery` with **no `action`
  key** (an empty/default payload) — "give me my recovery list"; the server replies with
  the `results[]` list.
- **Recover (buy back)** is `FuncItemRecoveryEmit`: `SetStringField` chain = `action` =
  **"buy"**, `buy_id`, `buy_index` (all strings). So the buy-back request is
  `{action:"buy", buy_id, buy_index}`.

## Q2 — buy_index, buy_id, type

From the reply `results[]` entry `{buy_index, buy_id, buy_price, amount, type, itemId,
is_claimed}` and the buy request echoing `buy_id`+`buy_index`:

- **`buy_id`** — the recovery entry's unique id (the server's handle for that recoverable
  record); it is what the buy request sends to identify *which* entry to recover.
- **`buy_index`** — the entry's index/slot within the player's recovery list (list
  position); sent alongside `buy_id` in the buy request.
- **`type`** — the entry/item type (category of the recoverable item).
- (`buy_price` = gold cost, `amount` = quantity, `itemId` = the actual item number,
  `is_claimed` = whether this entry was already recovered.)

## Q3 — s2c wrapper + item-recovery-success payload

The s2c reply wrapper is `{ results: [ … ] }` (the ubergraph parses a `results` array, one
object per recoverable entry). Each success entry =
`{buy_index, buy_id, buy_price, amount, type, itemId, is_claimed}`. (`is_claimed` flips to
true after a successful buy, so the same list reflects what has been recovered.)

## Q4 — item-failed-pool results[] keys

`WBP_GiftofReclamation` parses `results[]` with per-entry keys **`character_name`** and
**`item_id`** (the pool of this character's failed/lost items). These are the confirmed
parsed keys; the widget also references gold/cost strings (see Q6).

## Q5 — reclaim action value; item_id = item number or entry id

- `item-failed-pool` uses **`action:"list"`** only (fetch the failed-item pool); this WBP
  emits no other action — the actual reclaim/buy-back is driven through the **`item-recovery`
  `action:"buy"`** path above.
- In the failed-pool reply, **`item_id` is the item number** (the id of the failed item
  shown). The recovery/buy identifies the entry by **`buy_id`** (the recovery-entry id),
  with **`buy_index`** as the list position — i.e. the "pool entry id" on the buy side is
  `buy_id`, distinct from the displayed `item_id`.

## Q6 — which losses each window shows; is the Gift of Reclamation paid

- **Item-recovery window**: the player's recoverable items (buy-back list), each with
  **`buy_price`** → it is **paid**: recovering an entry costs gold (`buy_price`; gold/cost
  strings present in the widget).
- **Gift-of-Reclamation window** (`item-failed-pool`): the character's **failed/lost item
  pool** (`character_name` + `item_id` per entry). The widget references gold/cost/price
  strings too, so a cost is shown for reclaiming; the WBP itself only emits the `list`
  fetch, so the actual reclaim payment (gold vs consuming a Gift-of-Reclamation item) is
  taken on the recovery/buy path or server-side — the pool window itself only lists and
  displays the cost, it does not carry the payment emit. (Whether the fee is gold or the
  Gift item is the one residual; it is not decided inside this WBP's bytecode.)

## R-K319-3 — the reclaim fee path (resolves the Q6 residual) — live dump 2026-12-25

The reclaim is **not** a socket.io event; it is a c2s RPC
**`PlayerControllerNative.Server_RecoverItem(itemslot:int, ItemId:int, RecoverItemAsset:RecoverItemSystemModule)`**
(verified live on build 3794). The `RecoverItemAsset` is a **`RecoverItemSystemModule`** DataAsset:

```
RecoverItemSystemModule : DataAsset
  GroupName : FString
  NeedPremiumForExchange : bool        // reclaim optionally gated behind Premium
  RecoverableItemArray : TArray<ItemRecoverSystemData>
ItemRecoverSystemData
  MainItemID : int32                   // the lost/original item
  MainItemFlag : ItemFlag
  RecoveredItemID : int32              // what you get back
  RecoveredItemFlag : ItemFlag
  RecovedCostPrice : int32             // the reclaim fee, in GOLD
```

So the fee is **gold** (`RecovedCostPrice` on the per-item `ItemRecoverSystemData` row), **not** a
consumed Gift-of-Reclamation item; `NeedPremiumForExchange` can additionally require Premium. The UI
string "You can get this product back for {1} price" fills `{1}` from `RecovedCostPrice`. This closes
the Q6 residual (fee = gold, optionally premium, via the `RecoverItemSystemModule` the request carries).

**Method:** cue4parse Kismet of the two WBPs; per-emit `SetStringField` chain for request
keys, ubergraph `GetField` keys for replies; R-K319-3 via live ue5cedumper read of
`RecoverItemSystemModule` + the SDK-17 `ItemRecoverSystemData` struct. No player data, no addresses, no keys.

## R-K319 client-emitter clarification — two distinct paths (2026-12-25)

Re-scanned `Item-recovery_C`, `WBP_GiftofReclamation_C`, `Item-RecoveryInfo_C` kismet (Ingame_1701) for
`Server_RecoverItem` callers: **none of the player recovery widgets emit `Server_RecoverItem`.** They
emit only the socket events above and parse the reply through **`RecoveryIsInitItemRecovery(JsonObject :
SIOJsonObject)`** (the s2c socket-reply handler; this is the P9-119 "RecoveryIsInitItemRecovery" entry).
So there are two separate mechanisms, and R-K319-3 above conflated them:

- **Player reclaim = the socket path** (`item-recovery` with `{action:"buy", buy_id, buy_index}`,
  reply via `RecoveryIsInitItemRecovery`). This is what the live player UI actually drives — Q1–Q3 stand.
- **`Server_RecoverItem(itemslot:int32, ItemId:int32, RecoverItemAsset:RecoverItemSystemModule)`** (c2s
  RPC, NetServer 0x4220CC0) is **not emitted by any player recovery widget** — so it is the GM/RAP or a
  server-internal path, not the live player reclaim. The gold fee (`RecovedCostPrice` on the
  `RecoverItemSystemModule` the RPC carries) describes **that** RPC path, not the socket buy. So R-K319-3's
  "the reclaim is not a socket event, it is `Server_RecoverItem`" is true only for the GM/RPC path; the
  **player** reclaim IS the socket `item-recovery action:"buy"`.
- s2c answer: the socket path is answered by `RecoveryIsInitItemRecovery`. The `Server_RecoverItem` RPC's
  own s2c companion (a `Client_*` result) is not identified among these widgets — it would be on the RPC's
  controller/module, not the recovery UI.

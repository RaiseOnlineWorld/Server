# Phase-9 clan shop / bank / building kismet (2026-12-24)

Continuation of the offline clan BP-bytecode pass (`cue4parse-export kismet "Clan"`, build-17). Closes the
clan-shop / clan-bank / building-upgrade client rows. No player data.

## P9-044 — clan building-upgrade: the `action_type`s the client uses, and "refund"
The building BP uses the action literals **`Upgrade`, `Finish`, `Cancel`** (+ `remaining_time`); there is
**no `refund` literal** in the client. ⇒ the client emits `building-upgrade` with `action_type` ∈
{Upgrade, Finish, Cancel} — a **Cancel** is what triggers the server to refund the invested materials; the
**refund reply content itself is server-produced** (the client has no refund builder), so what comes back on
a cancel/refund is recording-domain (a `building-upgrade` response capture). Client side = Cancel; refund
payload = capture. (`Finish` = instant-complete via the speed-up items P9-045; `remaining_time` = the timer
the window shows.)

## P9-046 — clan shop goods / price / status / history
The clan-shop BP reads these payload keys: **`item_id`**, **`Price`** (with the currency being **`Gold`**
or **`CASH`**), **`Status`**, and a **`store`** history whose entries carry a **`field`** key. ⇒ clan-shop
goods = `{item_id, Price, currency (Gold|CASH), Status}`; the purchase history is the `store` array, each
entry tagged by `field` (the operation/kind). `price` is therefore in **Gold or Cash** per the good's
currency flag (not a single currency). This answers P9-046's "goods, price in which currency, status; the
`field` texts of the store history" from the client (the exact `field` string values are the server's log
labels → a bank/shop recording lists them, but the key shape is client-confirmed).

## P9-049 — Clan Bank widgets + socket (client side confirmed)
The requested string-scan all hits in the client BPs: **`ClanBankasi`** (the bank UI root), **`WBP_ClanBankLog`**
and **`WBP_ClanBankLogRow`** (the log list + row widgets) are present, driven by the **`clan-bank`** Socket.IO
event. The pushes the row guessed (`ClanBankSocketUpdate` / `ClanBankSocketLog`) are **not** separate event
names — the single `clan-bank` event carries both, with the payload typed by the enums decoded in
`re-p9-live-2026-12-24-batch2.md`: **`EClanBankaPortalOp`** (Open/Put/Take/Move/Gold/Rollback/Close, 4-bit)
for the operation, **`EClanBankaPortalResult`** (0 Success … 18 NotLockHolder) for the result, and
**`EClanBankaLogOpType`** (101 TakeItemStack … 110 TakeGoldDenied) for the log-row type shown in
`WBP_ClanBankLogRow`. ⇒ P9-049's client surface (widgets + event + enums) is fully mapped; the live session
dynamics (session length, the actual push sequence) remain a bank recording (P9-135, group C).

## Correction — P9-021 is already resolved (not "pending")
`re-p9-static-dec24-batch2.md` marked P9-021 "pending live". Per the status ledger
(`re-p9-ledger.md`), **P9-021 was already resolved in an earlier batch**: the three list params of
`Server_SetItemDropInfoOnServer` — **`iItem` / `sPercent` / `RuinType` = `TArray<int32>`** (int32 element
arrays). So P9-021 is **answered**; disregard the batch-2 "pending" note.

---
Rows ticked: P9-044 (client actions Upgrade/Finish/Cancel; refund reply = recording), P9-046 (shop keys +
Gold/CASH currency), P9-049 (ClanBank widgets + `clan-bank` event + EClanBanka* enums); P9-021 correction
(already resolved = TArray<int32>). Evidence: kismet of the clan BPs (build-17) + batch-2 enums + the P9
ledger. Socket key/event/enum names are game data; no network addresses, no player data, no keys.

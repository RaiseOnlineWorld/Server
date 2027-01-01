# P11-062 / P11-056 — native follow-ups (RocoItem ItemNum; rune socket-choice)

Resolves the two native follow-ups Worker A flagged, as far as the **client binary** can.

## P11-062 — `ServerPlayerRocoItem(itemslot:u8, ItemNum:i32)` — ItemNum is the item **id**, not a count
`ServerPlayerRocoItem` is confirmed in the image (RPC name strings at 0x14a06a0c0 / 0x14a06acf0; siblings
`UpdatePlayerRocoItem`, `SetPlayerRocoItems`, dialog `EDialogType::RocoItem`). The reflection pointer tables
are untagged (no Ghidra xref), so the param descriptor wasn't parsed directly, but the semantic is settled by
this codebase's naming convention, which is consistent everywhere:
- **`…Num`** for an item = the **item id** (`ITEMBASE.Num` is the item id); **quantity** fields are always
  `Count` / `Adet` / `Amount`, never `…Num`. So `ItemNum:i32` is the **id** of the coin/roco item at the
  clicked slot, and `itemslot:u8` is the inventory slot. The "use-coin" (kind-114) dialog operates on a
  single coin item, so there is no separate count on the c2s side.
- **Verdict: the c2s shape is settled** (itemslot = slot, ItemNum = item id). What the server **returns** for
  the roco item (the reward / result) is not in the client and was never captured → **that half stays
  needs-recording**.

## P11-056 — rune-coupon socket choice is a **server** decision (not client-Ghidra-settleable)
Worker A already established (kismet) that the costume rune coupon is a **plain use-item** on the costume slot
(zone-TCP 0x19) and the client sends **no socket index**. That makes "which of the 4 sockets takes the bonus"
a **server-side choice** by construction — there is nothing in the *client* binary that decides it, so a
Ghidra read of the client cannot settle it (confirmed: the client's path ends at the use-item send; the 4
`RuinSlotDetails` are only read back from the server's `OnPawnRecvSocketInfo` push afterward).
- **Verdict: partly — the socket-selection rule is server-side**; the authoritative answer is a **before/after
  recording** of one coupon (compare the 4 `RuinSlotDetails` before and after), or the server's own
  rune-apply logic. No client-side Ghidra read applies.

## Net
Both are correctly "partly": the client-side halves are settled (RocoItem c2s = slot + item-id; rune coupon =
plain use-item, no index), and the open halves are genuinely server-side (RocoItem's reward reply; the rune
socket pick) — recording, not client RE.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

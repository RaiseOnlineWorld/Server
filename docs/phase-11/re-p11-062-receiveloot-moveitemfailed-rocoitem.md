# P11-062 — three item records with no code: `ReceiveLoot`, `MoveItemFailed`, `ServerPlayerRocoItem` (static settle, 2026-12-31)

Source: catalog `udp/rpcs/{modular_player_character_c,mmo_player_controller_c}.toml` (verified RPCs), the
class-net-field-tables dump, and the cited RE. No PII; addresses image-relative.

## 1. s2c `ModularPlayerCharacter_C.ReceiveLoot` — the BP twin of `ClientReceiveLoot`, never sent
- **Shape (settled):** `ReceiveLoot(ItemNum: InventorySlotInfo, Picket: bool)` — identical to the live-sent
  **`ClientReceiveLoot(NewItem: InventorySlotInfo, Picket: bool)`** (the native variant that carried every
  captured item pick-up and shop delivery in the official session 2026-12-12). `InventorySlotInfo` = the item
  as the inventory slot it now fills; `Picket` is a received-item flag (false in every capture, meaning
  unresolved — K69).
- **Status:** `never_sent` (K384). 0 calls of its own in the RPC counts of all 15 sessions and the official
  session; no caller in the served build — the official server uses the native `ClientReceiveLoot` instead.
- **Verdict: settled** — shape = `ClientReceiveLoot`'s; it is only a never-sent decision. A capture that shows
  the official server sending `ReceiveLoot` (the BP twin) reopens it; nothing static is missing.

## 2. s2c `ModularPlayerCharacter_C.MoveItemFailed` — only a never-sent decision is missing
- **Shape (settled):** **no parameters.** Its handler only logs `"Item couldn't move"` (RE-24,
  `docs/phase-4/re-combat.md`).
- **Confirmation (the row's ask):** **no Blueprint and no native code of the build calls it**, and the client
  never moves an item before the server's answer, so there is nothing to revert. `never_sent` (K384). A sibling
  move-reply `MoveInventoryStackClinet` is likewise never sent (K398); inventory moves travel as TCP 0x30 and
  are answered by s2c 0x30/0x01 `inventory_move_stack_result`.
- **Verdict: settled** — confirmed it is only a never-sent decision (no caller in the build, no params, handler
  is log-only). A recording or RE that shows one call reopens it.

## 3. c2s `MMOPlayerController_C.ServerPlayerRocoItem` — the kind-114 "use coin" item
- **Shape (settled):** `ServerPlayerRocoItem(itemslot:u8, ItemNum:i32)` (`PlayerControllerNative`, NetReliable|
  NetServer, index #175).
  - `itemslot:u8` — **verified** (8 bits, plain uint8, no enum): the inventory slot of the coin item.
  - `ItemNum:i32` — **verified present** (live reflection, build 3794 = 17.0.1); whether it is a **count or an
    item id is open** (RE-BATCH B10).
- **Trigger (settled):** sent from the confirm button of the "use coin" dialog that a right-click on a kind-114
  item opens: `Inventoryv2_C.IsRocoItem` → `dialog_C.FuncRocoItemAcceptButton` → `ServerPlayerRocoItem`.
- **Transport:** rides **zone-TCP**, not zone-UDP — #175 appears 0× on the zone-UDP NetConnection in every
  capture while dozens of other c2s RPCs decode healthily (`re-p11-060-anvil-tcp-opcode.md`: "declared RPC, not
  observed on zone-UDP; carried over zone-TCP"). Our own client sent one on 2026-12-19 from the use-coin dialog
  (short c2s frame: one byte + one i32); its exact TCP opcode is not yet pinned.
- **What the server returns is NOT known.** No capture of the reply, and no item text or server rule says what
  the coin gives. Until then our server logs it and changes nothing (R-PROTO-1).
- **Verdict: partly / needs recording.** The c2s request shape + trigger are settled statically; the server's
  answer (and whether `ItemNum` is a count or an item id) needs a recording of the use-coin action on an
  official server (zone-TCP) or a server rule/item text that says what kind-114 "use coin" grants.

### Native follow-up for the main session (optional, Ghidra on build-17, base 0x140000000)
- Pin the **zone-TCP opcode** for `ServerPlayerRocoItem` by decoding `phase3-official-173003` (:22000) and
  matching the short `u8 + i32` c2s frame around the use-coin action; then disambiguate `ItemNum` (count vs id)
  from the handler. No new recording required for the opcode (the action is in that capture) — only for the
  server's reply/effect.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

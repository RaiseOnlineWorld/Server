# P11-044 — special box + magic loot stubs: `TryToLootBoxSpecialbox`, `LootItemSpecial`, `TyLooatMagic`, `ItemBoxRec` (static settle, 2026-12-31)

Decodes the param/record shapes of the four decoded-but-never-served loot stubs (G-P3-122). Source: catalog
verified RPCs (`class-net-field-tables.json` dump), the normal-box RE (`docs/phase-4/re-magic-loot-timing.md`),
and the `DropBox_C` client BP. No PII.

## The normal loot path (reference)
- c2s `TryToLootBox(TargetBox: DropBox_C*)` (open a box) → s2c **`OpenLootContainer(Name: FText[empty],
  ItemsArray: InventorySlotInfo[], Location: vector, IsSpecial: bool)`** — captured 38× in the official session
  (0/1/2 entries = 196/784/1356 bits; `IsSpecial` false every time). Taking one = c2s `LootItem(slot:i32)` (the
  entry index 0..11 in `OpenLootContainer.ItemsArray`) → s2c `DropItemSucces` with the same slot.

## The four special/magic stubs (shapes decoded from the dump)
1. **`TryToLootBoxSpecialbox(TargetBox: DropBox_C*)`** — c2s, NetReliable|NetServer (`ModularPlayerCharacter_C`).
   The special-box twin of `TryToLootBox`: open a special loot box (the clicked `DropBox_C` actor). Its reply
   is `OpenLootContainer` with **`IsSpecial = true`** (the only member that distinguishes a special box on the
   wire). `refusal` K219: no special box exists on our server and none was ever captured.
2. **`LootItemSpecial(slot:i32)`** — c2s, NetReliable|NetServer. The special-box twin of `LootItem`: take the
   entry at index `slot` (0..11) from the opened special box. Reply = `DropItemSucces` (same pattern as
   `LootItem`). `refusal` K219.
3. **`TyLooatMagic(TargetBox: DropBox_C*)`** — c2s, NetReliable|NetServer. The **Magical Looter** auto-loot: the
   `DropBox_C` client BP's Magic-Hand ReceiveTick branch (client-only; no timer on this path) checks
   `IsValid(LocalPlayer)` → ownership `IsHideLoot?` → `Is Magic Hand` → `MagicOpen?` → `VSize(box − player) ≤
   2000 uu` → **`BI_TyLooatMagic(Self)` → `TyLooatMagic(TargetBox=the box)`**, fires once per box
   (`MagicOpen=true`). The server then picks up the **whole box** through the `LootItem` pick-up (no per-entry
   `LootItem` from the client). **Live-verified** 2026-12-21: our server logged two calls (17 bits, `TargetBox`
   = the NetGUIDs of two fresh `DropBox_C` boxes) while wearing Magical Looter 800751000.
4. **`ItemBoxRec(TriggerPlayer: object, TriggerActor: object)`** — c2s on **`MMOPlayerController_C`**, NetServer.
   A special-box **trigger** record: `TriggerPlayer` = the player's own pawn, `TriggerActor` = the targeted
   box/chest actor. Param meanings are read from the dump names/types only; never captured (0 calls in all 15
   sessions and the official session), and exactly which actor the trigger names is open (R3-04). `refusal` K219.

## What is settled vs. what needs a capture
- **Settled (static):** the **param shapes** of all four — `TargetBox`/`TriggerActor` are `DropBox_C` actor
  object refs; `LootItemSpecial.slot` is an `i32` entry index; `ItemBoxRec` carries the pawn + the box actor.
  The special-box **reply record** is `OpenLootContainer` with `IsSpecial = true` (same field layout as the
  normal box, proven byte-level from the 39 captured normal-box calls).
- **Needs recording (why):** no special box was ever captured (`IsSpecial` false in all 38 captures) and no
  call of any of the four is in any capture. What a recording must give: the **contents** of a special box
  (`OpenLootContainer.ItemsArray` for a special box), what the **magic** loot yields per box, which **actor**
  `ItemBoxRec.TriggerActor` names, and the server's reply bytes for `LootItemSpecial`. These are server-side
  (box payloads / native rune-apply timing) — the param shapes are decoded, the payload values are not.

## Verdict — **partly**
All four param/record shapes are **settled statically**; the special-box/magic **payload values and the
`ItemBoxRec` trigger actor need a recording** of a special box being opened and a magic-loot segment (the
looter capture steps are in `docs/phase-4/re-magic-loot-timing.md`).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

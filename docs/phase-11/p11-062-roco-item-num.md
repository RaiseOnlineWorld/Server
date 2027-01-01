# P11-062 (P9-507, G-P8-59): `ServerPlayerRocoItem.ItemNum` is the coin item's number

Sweep C, 2026-12-29.

## The question

Of the three item records of Phase 8 Task 27, K384 (3) made `ReceiveLoot` and `MoveItemFailed` never sent. Left:
c2s `MMOPlayerController_C.ServerPlayerRocoItem(itemslot u8, ItemNum int32)`, sent by the client's "use coin" dialog
(`EDialogType::RocoItem`, `FuncRocoItemAcceptButton`) for an item of kind 114. `itemslot` has its meaning (the coin's
inventory slot); `ItemNum` (a count or an item number) was open, and what the server gives for the coin is unknown.

## Evidence

- **Our own server's wire log of 2026-12-19** (the one call our client ever sent, from the dialog of item 508160105,
  kind 114): the call decoded with `itemslot` 2 and `ItemNum` 508160105, the number of the coin item itself (6 bytes,
  42 bits, all used). A count would have been 1.
- **RE** (`docs/phase-4/re-remaining-rows.md` section 6, `docs/phase-8/re-world-item-residues.md` RE8-21): the dialog
  sends the chosen item and its slot; the server side stores it in the player's Roco item set
  (`NativeGameMode.SetPlayerRocoItems`, `GameManeger.UpdatePlayerRocoItem`).

## Result

`ItemNum` = the item number (`ItemBase.Num`) of the coin in `itemslot`, observed 2026-12-19 on our own client (one call)
and in line with the RE reading. A server check that follows from it: the item in `itemslot` must be that number (a
mismatch is a changed client). What the official server gives for the coin, and whether it answers, stays open: no
official recording holds the call.

Not done here: the catalog meaning of `ServerPlayerRocoItem.ItemNum` (and its `status`) should say "the item number of
the coin in `itemslot` (observed 2026-12-19, own client)"; the text is copied into the generated code, so it waits for a
batch that runs `ro-codegen generate`. The guessed row `docs/phase-8/guessed-values.md` ("`ItemNum` stays without a
meaning") is updated here.

## What still settles the rest

An official recording: use a Roco coin (an item of kind 114) from its "use coin" dialog; record the TCP and UDP answer,
the inventory change and any window the client opens.

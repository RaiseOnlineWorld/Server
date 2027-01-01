# P11-073 — `ServerHideArmor` item 0: "hide the armour" vs "shown, but nothing worn" (static settle, 2026-12-31)

**Question (G-P4-174):** `ServerHideArmor`'s `ItemId = 0` has two meanings — the player deliberately hid the
armour, and the player wears neither armour nor costume (so the "show" path also sends 0). How does the client
tell them apart? Source: kismet of the hide path (`docs/phase-4/re-appearance.md`, `docs/phase-8/re-world-item-residues.md`)
+ catalog verified RPC params + SDK offsets. No PII.

## The path (proven in cooked Blueprints)
`LocalHideArmorClient(Checked, StartGame)` → `MMOPlayerController_C.CosplayArmorHiding(Condition=Checked,
InputPin=StartGame)` → `ModularPlayerCharacter_C.HideArmor2(ItemNum, Slot)` (ubergraph m00d1c2) →
c2s **`ServerHideArmor(ItemId:i32, SlotItem: EquipmentType(8 bits))`** + server body (m00d1e3) →
s2c multicast mirror **`MultiCastHideArmor(ItemId:i32, SlotItem: EquipmentType(8 bits))`**.

`CosplayArmorHiding` branch bodies (decoded):
- **Checked = true (hide ON)** → `IsArmorHiddden = true`; `HideArmor2(0, slot)` → `ServerHideArmor(0, slot)`;
  `ChangeLookItem(18,{0,0})` clears the local model.
- **Checked = false, StartGame = false (user unchecks)** → `IsArmorHiddden = false`;
  `HideArmor2(COSP_BREAST.Num or EquipmentArray[4].ItemNum, slot)` → `ServerHideArmor(realItem, slot)`.
- **Checked = false, StartGame = true (entry while hide OFF)** → **early return, no send** (base equipment
  already carries the armour to observers).

`SlotItem` = **18** (`COSP_BREAST`) while a costume is worn, **4** (real body-armour slot) otherwise. `ItemId`
= 0 (hide) or the worn costume/`EquipmentArray[4].ItemNum` (show). A player wearing neither armour nor costume
on the "show" path sends `EquipmentArray[4].ItemNum = 0` → **also ItemId 0**.

## Answer: the two cases are NOT distinguished on the `ServerHideArmor`/`MultiCastHideArmor` wire — and do not need to be
Both "hide ON" and "show while nothing worn" put `ItemId = 0` on the wire with the same `SlotItem`. The
observer handler `MultiCastHideArmor` treats `ItemId = 0` **unconditionally** as "hidden": it sets
`IsArmorHiddden` and clears the slot-18/4 look; a non-zero item instead clears the flag and calls
`ChangeLookItem(SlotItem, {item, 1000})`. The pawn's **own** client ignores the multicast. So on observers the
two origins **render identically** (no armour shown) — there is nothing to disambiguate visually, because an
empty armour slot and a hidden armour look the same.

The authoritative hide boolean is carried **separately**, not inferred from `ItemId`:
- **Locally on the owner** by `IsArmorHiddden` (the `HideArmorCheck` checkbox state), set in `CosplayArmorHiding`.
- **For arriving observers** by the **0x03 full-character entry byte**: `MMOClient_Read0x03FullCharStruct`
  (image-relative `0x1457ACC00`) reads a 4-byte hidden-flags block into consecutive bools —
  `IsHelmetHiddden`@0xCC2, **`IsArmorHiddden`@0xCC3**, `IsWingsHiddden`@0xCC4, `IsHelmetHiddden_Equip`@0xCC5 —
  each via `('\0' < c)` (wire byte > 0 → hidden). In the 0x03 entry **1 = hidden, 0 = shown** (the opposite
  sense of the multicast's item, where 0 = hidden). This byte is the real per-pawn hide state at spawn/relevancy
  regardless of what is worn, so a fresh observer never has to guess it from `ItemId`.

`ServerHideArmor` carries no `Condition` bool and does not echo it, so G-P4-174's observation that "the request
cannot be told from 'hide' on the wire" is **correct** — but it is harmless: the live multicast `ItemId = 0` is
only a "clear the armour look" instruction, and the true boolean rides the 0x03 byte + the owner's local flag.
(The server keeps `is_armor_hidden = 1` when the item is 0 and re-broadcasts; it does not verify the item is the
one actually worn — a modified client could show others any item.)

## Verdict — **settled** (static)
The disambiguation is resolved: the client does not — and need not — distinguish the two `ItemId = 0` cases on
the `ServerHideArmor`/`MultiCastHideArmor` wire (both render as no-armour). The real hide state is the boolean
`IsArmorHiddden`, which travels authoritatively in the 0x03 full-character entry byte (1 = hidden) to observers
and is held locally on the owner. No recording is needed.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

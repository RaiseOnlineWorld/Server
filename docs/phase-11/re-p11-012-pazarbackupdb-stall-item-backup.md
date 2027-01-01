# P11-012 — `PlayerControllerNative.PazarBackupDb` (+0xC50) is the pazar-stall item backup (InventorySlotInfo[]), not a market table (2026-12-29)

**Answer: `PazarBackupDb` is NOT filled from the market/`PAZAR_*` config tables, and it is NOT unused. It is a
per-player `TArray<InventorySlotInfo>` — a backup of the player's personal pazar (stall) item slots — written
natively and restored at login.** Its fields map to the inventory-slot struct, the same as inventory/bank,
so there is no market-table mapping to make.

Live dumper (read-only) on build 3794 (pid in-world) + offline kismet. No debugger.

## Field + type (dumper)
- `read_search_properties PazarBackupDb` → one hit: class **`PlayerControllerNative`**, `prop_offset 3152`
  (**0xC50** ✓), `ArrayProperty` of `StructProperty`, `prop_size 16` (TArray header).
- Live instance `MMOPlayerController_C` read as `PlayerControllerNative`: `PazarBackupDb` offset 3152,
  `array_struct_type = InventorySlotInfo` (elem size 104), **count 0** in-world (no active stall).
- `InventorySlotInfo` (//Script/RiseOnline/InventorySlotInfo, 104 B): `ItemNum:i32 +0`, `Amount:i32 +4`,
  `SlotNumber:i32 +8`, `Duration:i32 +12`, `RemainingRentalTime:i32 +16`, `ExpirationTime:i32 +20`,
  `Ruin:ItemRuinSlot +24 (64B)`, `SerialNum:i64 +88`, `bFlag:u8 +96`. This is the standard item-slot record
  (same struct the inventory and bank use) — not any market-config layout.

## Who writes / reads it
- `read_property_xrefs` on the property: **exactly one** BP xref — `MMOPlayerController_C.LoadPlayerData`,
  `write_count 0` (a read). **No Blueprint writes it** → it is written natively (the stall/market native path),
  as the row suspected ("no catalogued record writes it"; the 0x31 sync writes `BagsListDb` +0xC40, a sibling,
  not this).
- `LoadPlayerData` reads it and calls `ModularPlayerCharacter_C.RecoverPazarItem(PazarBackupDb)` (offline
  kismet) — i.e. on login/load the client **recovers the player's pazar-stall items** from this backup array.

## Resolution
`PazarBackupDb` = the native, per-player backup of the personal-market (pazar) stall's item slots, as
`InventorySlotInfo` records, persisted server-side and restored into the stall at login via `RecoverPazarItem`.
So: its fields map to the **inventory-slot** structure, not to a market table; there is nothing to map to
`PAZAR_*`. Correct the row's two options to: **"used — stall-item backup (InventorySlotInfo[]), recovered at
login; not a market-config table."**

Side note for P11-004: `RemainingRentalTime` lives in `InventorySlotInfo` at +16 (with `Duration` +12 and
`ExpirationTime` +20) — so a slot's rental countdown is a per-slot int in this same struct.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

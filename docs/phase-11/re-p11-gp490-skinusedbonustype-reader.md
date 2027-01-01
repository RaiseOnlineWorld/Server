# G-P4-90 — SkinUsedBonusType: where it lives and who reads it

**Build:** 2026-12-23 / live client 3794 (local dev server). **Method:** live dumper
(read_search_properties + read_property_xrefs) + verified catalog enum. Read-only.

## Question

The native reader of `SkinUsedBonusType` on `MMO_Native_Player` (believed not reflected) — how the
skin bonus source is chosen.

## Finding — it IS reflected (BP-read), on the GameInstance

`SelectedSkinType` (type `SkinUsedBonusType`, 1-byte enum) is a field on:

| class | offset | live value |
|-------|-------:|------------|
| `MMOInstance_C` (the game instance) | 0x5E40 (24128) | `SkinUsedBonusType::UseItemBonus` |
| `MMOEquipModeSave_C` (SaveGame) | 0x01DC (476) | `SkinUsedBonusType::UseItemBonus` |

Enum `SkinUsedBonusType` (verified, `catalog/enums/rise/item.toml`):

- `0 = UseItemBonus` — the look uses the underlying **item's** bonus
- `1 = UseSkinBonus` — the look uses the **skin/costume's own** bonus
- `2 = UseKingBonus` — the look uses the **king** bonus
- `3 = MAX`

**Readers** (read_property_xrefs on the MMOInstance_C field; all `write_count=0`):

- **`ModularPlayerCharacter_C.ExecuteUbergraph`** — event **`EquipItemRepair`** (3 refs): the
  player reads `SelectedSkinType` on equip/repair to decide which bonus source applies. So the
  choice **is reflected** — read by the player BP, not a native-only path.
- `PlayerInventoryBase_C.ExecuteUbergraph` — events `updateCapeSkinList` / `SetRepairOpen` /
  WingsHide (20 refs): the inventory / cape-skin UI reads it to show which bonus is active.
- `ExampleLayout1_C` event `CapeSkinLoad` (2 refs).

The persisted preference is `MMOEquipModeSave_C.SelectedSkinType` (SaveGame); the live/authoritative
copy is `MMOInstance_C.SelectedSkinType`.

## Answer

The skin bonus source is the enum **`SkinUsedBonusType`** held in `MMOInstance_C.SelectedSkinType`
(@0x5E40; saved copy on `MMOEquipModeSave_C` @0x1DC). Values **0 UseItemBonus / 1 UseSkinBonus /
2 UseKingBonus** pick whether an equipped look contributes the item's, the skin's, or the king's
bonus. It is **read by `ModularPlayerCharacter_C` on `EquipItemRepair`** (applies it) and by the
inventory/cape-skin UI — i.e. it is reflected (correcting the "native-only" premise). Live value
this session: `UseItemBonus`.

**Open (native):** the BP `EquipItemRepair` path likely calls a native stat-apply that actually
sums the chosen bonus into the player's stats; the exact native application site (which bonus value
is added) wasn't pinned — but the selector field, its enum, and the reflected reader are confirmed.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

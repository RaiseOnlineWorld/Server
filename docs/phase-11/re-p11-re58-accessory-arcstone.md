# RE-5.8 — AccessoryUprageUI accepts Arcstones; cost from the Arcstone (partial)

**Build:** 2026-12-23. **Method:** offline BP kismet of `AccessoryUprageUI_C` + SDK. The exact
kind/level specifics are in native `MMOUtility` (client was closed; no dumper re-anchor this pass).

## Finding

`AccessoryUprageUI_C` **does accept Arcstones/RuneStones** as upgrade material. Its drag-drop and
slot-fill gates call the native library `MMOUtility`:

- `getMaterialValidationForDragDrop`, `getDetectedEmptyIndexForMaterials`, `Put Item Slot`,
  `Put Item Jewelry Upgrade Slots`, `canUpgradeAccessories` all call
  **`MMOUtility:isUpgradeableRuneStone`** (accept-as-material gate) and
  `MMOUtility:IsExpiratedRuneGradeUpdateScroll`.
- `loadRequiredCostPrice` calls **`MMOUtility:getJewelryUpgradeCost`**;
  `Put Item Jewelry Upgrade Slots` also calls `MMOUtility:getJewelryUpgradeMaterialCount`.
- Result handling: `JewelryUpgradeResultCallback` / `AccessoryUprageUIJewelryUpgradeResultCallback`.

So: **yes**, an Arcstone (RuneStone) is accepted by the accessory/jewelry upgrade UI
(`isUpgradeableRuneStone` decides acceptance), and the **upgrade cost scales with the Arcstone**
via `getJewelryUpgradeCost` (and the required material count via `getJewelryUpgradeMaterialCount`).

## Open (native)

`MMOUtility` is a **native** `BlueprintFunctionLibrary` (SDK: `struct MMOUtility : public
BlueprintFunctionLibrary`), so `isUpgradeableRuneStone` and `getJewelryUpgradeCost` are native code.
The precise "**kind 192**" acceptance test and exactly **which field `getJewelryUpgradeCost` reads as
the Arcstone's level** (item level vs a rune grade/level field) are inside those native functions.
kind 192 is not in `ITEMEXT_0` (Arcstones live in another ITEMEXT shard / a RuneStone table). To pin
them: re-anchor `MMOUtility:getJewelryUpgradeCost` / `isUpgradeableRuneStone` via the dumper (client
open) → Ghidra decompile; or a capture of an Arcstone upgrade. The acceptance + cost-source are
confirmed above; only the numeric kind and the exact level field are parked.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

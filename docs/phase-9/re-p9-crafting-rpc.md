# Batch 1b — Crafting RPCs + CraftingExchangeInfo (official 17.0.1) (2026-12-25)

From the official 17.0.1 session (the user crafted a Small HP Recovery Potion). RPCs on
SocialSystemComponent_C over the zone UDP; signatures from the Ingame_1701 dump, s2c values from the
raw-param dumper. No ids/names/IPs.

## The craft request names a CraftingExchangeAsset
- **c2s `Server_CraftingStart(CraftingExchangeInfo : ObjectProperty, obj_class = CraftingExchangeAsset)`**
  — `CraftingExchangeInfo` is a **NetGUID object reference to a `CraftingExchangeAsset`** (the recipe /
  exchange DataAsset). So the client names the recipe by its CraftingExchangeAsset object, not by an id
  field. (This is the same CraftingExchangeAsset family that mis-decoded under the old Ingame_17 usmap —
  see re-datatable-17.0.1-vs-17.0.0.md.) The c2s param isn't in an s2c capture; type is from the dump.

## s2c result flow (all observed in the session)
- **`Client_CraftingProcessStatusChange(bStatus : bool)`** — the crafting-in-progress toggle (33× in the
  session as the craft starts/stops).
- **`Client_CraftSytemXp(CraftType : enum u8, NewXp : int64, currentXp : int64)`** — the crafting-skill
  XP update (5×): the craft-type, the gained XP and the running total.
- **`Client_CraftExchangeResult(iResultCode : int32, RewardItemArray : Array)`** — the exchange result +
  the produced items (1×; 2114-bit field = the reward-item array).
- **`Client_ExchangeItemRunResult(ResultCode : u8, ExchangeItemGroup : struct EXCHANGE_ITEM_GROUP[64B])`**
  — the exchange-run result + the item group struct (8×).

## Net
Crafting is a UE-RPC flow on SocialSystemComponent_C over the zone stream (not socket.io): start names a
CraftingExchangeAsset → status toggles → XP update → result (CraftExchangeResult / ExchangeItemRunResult)
with the reward items. The p5-1701 catalog decodes all fields (0 "parameters not decoded"); exact field
values per craft are in the catalog decode.

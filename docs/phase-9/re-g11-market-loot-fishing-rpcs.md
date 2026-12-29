# G11 — market / loot / items / fishing RPCs (2026-12-27)

From the bulk bp-dump (`MMOPlayerController` carries the one BP-defined row).

## Resolved
- **`MMOPlayerController_C.OnClinetCommandModePvpTradeOkey`** (BlueprintEvent, s2c): `ItemID`(int),
  `TradeGold`(int64). → the PvP command-mode trade confirmation carries the staked item and gold. **The
  "value sent when no item is staked" = `ItemID` 0** (no item), with `TradeGold` the staked gold (0 if
  nothing). So a pure-gold stake is `ItemID=0, TradeGold=<amount>`; nothing staked is `0,0`.

## Routed (native-base reflected UFunctions → live reflection, client up)
- `ServerPlayerRocoItem` (`ItemNum`, what the coin gives — K210(5)), `Server_PossesRiverSlot` /
  `Client_PossesRiverMessage` (their params, P9-510). Read their reflected param FProperties via ue5cedumper
  when the client is next up (same bridge used for the fishing `Server_PossesFishSlot`).

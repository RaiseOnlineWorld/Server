# R3 / P9-148 — NPC shop BuyingError/SellingError code → displayed text (2026-12-25)

Completes R3: the catalog (`enums/rise/shop_errors.toml`) already has the verified
code→**meaning**; this adds the literal **UI text** the player sees per code, read from
the `NpcSellTablo` widget's `ShopError` Kismet bytecode (cue4parse `kismet`,
`/Game/MMO/Blueprints/UserInterface/NPCSelling/NpcSellTablo`). No player data.

## How ShopError renders a code

`ShopError(ErrorCode)` (the impl of interface `NpcSellingUIShopError`, called by
`MMOPlayerCharacter_C.BuyingError` / `SellingError`) first branches on `SellingMode`
(enum `ItemSlotType`: buy vs sell), then runs a UE **Select** (`EX_SwitchValue`) whose
index **is the raw `ErrorCode`** and whose cases hold the message. The Select index =
the error code is proven by exact alignment (e.g. index 6 → "don't have enough gold" =
BuyingErrorCode 6 `NotEnoughGold`; index 7 → "inventory full" = 7 `NoFreeSlot`). Codes
above the defined cases (111 `OwnerControllerBlocked`, 112 `*Busy`, and sell-only 11)
hit the Select **default** → the placeholder text, so the anvil-style "busy/blocked"
codes show no dedicated string in this widget.

The texts are inline `EX_TextConst` **source strings** (namespace empty); each also
carries a GamePlayLocalization key (below), so the localized (tr/de/es/fr/ko/ru) string
resolves by that key against `RiseOnline/Content/Localization/GamePlayLocalization`. The
English source is the authoritative in-asset string.

## Buy mode (SellingMode = buy) — BuyingErrorCode → text

| code | catalog meaning | displayed text | loc key |
|-----:|-----------------|----------------|---------|
| 1 | ItemNotOffered / bad line (incl. count > 9999) | `You can't carry more than 9999 of this item. ` | 603F9B91… |
| 3 | NotCountable | `You can't buy multiple amount of this item` | 92F880AB… |
| 4 | Overweight | `You can not exceed max weight` | 521A1670… |
| 5 | TotalAboveCap | `You can not exceed max gold` | 0F28CD5B… |
| 6 | NotEnoughGold | `You don't have enough gold` | EFFE112C… |
| 7 | NoFreeSlot | `Your inventory is full` | FAD559E3… |
| 2 | (no buy code 2) | `unkow` (placeholder) | 7484EF29… |
| 0 / 111 / 112 / other | success / blocked / busy | `UnkNow` (default) | D1037B0A… |

## Sell mode (SellingMode = sell) — SellingErrorCode → text

| code | catalog meaning | displayed text | loc key |
|-----:|-----------------|----------------|---------|
| 1 | BadCount (count outside 1..9999) | `You can't carry more than 9999 of this item. ` | B189DB4E… |
| 2 | NotEnoughPieces | `You don't have enough amount` | 9CB71BB1… |
| 3 | NotCountable | `You can't buy multiple amount of this item` | 6D00B482… |
| 4 | GoldAboveCap | `Max Gold ` | C4A4920E… |
| 5 | NotSellable | `You can't sell this item.` | 8B9EF7F1… |
| 0 / 11 / 111 / 112 / other | success / slot-mismatch / blocked / busy | `UnkNow` (default) | D1037B0A… |

## Notes

- The source strings are the ship build's own (typos preserved: "UnkNow", "unkow",
  "Max Gold " with trailing space).
- The "blocked"/"busy" codes (111, 112) and sell slot-mismatch (11) are produced by the
  client checks and sent, but `NpcSellTablo` has no dedicated text for them → they render
  as the `UnkNow` default. If Phase 3/8 wants those surfaced, a different widget/log path
  must carry them.
- The code→meaning side is unchanged from `enums/rise/shop_errors.toml` (verified from the
  client's `IsBuyingSucces` / `IsSellinSucces` bodies).

**Method:** client static — cue4parse Kismet decompile of `NpcSellTablo.ShopError` +
catalog. No player data, no addresses, no keys.

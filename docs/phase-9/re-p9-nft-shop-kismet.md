# Phase-9 NFT-mint + ShopItem kismet (2026-12-24)

Offline BP-bytecode pass over the NFT and ShopItem widgets (`cue4parse-export kismet
"ShopItem|GameMaster|GmPanel|Nft|Charter|ExportCharacter"`, build-17). Closes P9-002 (field-fill) and
P9-082 (give-count). No player data.

## P9-002 — `CreateNftCharter` field-fill (the Export-Character-Scroll NFT mint)
Native shape (batch 1): `CreateNftCharter(int32 PlayerID, FString WalletAddress, FString ProtectionPassword)`.
The NFT mint UI is `NftCharacherInfo` / `NFT_WD` (opened by the Export Character Scroll, item 810412000, and
the NFT overview). In its kismet the call references `CreateNftCharter` with the fill sources:
- **`PlayerID`** ← **`GetPlayerId`** (the player's own character id; `GetPlayerId` appears 24×) — the
  character being minted.
- **`WalletAddress`** ← the player's stored NFT info **`GameNftInfo` / `PlayerNft`** (`GameNftInfo` 64×,
  `PlayerNft` 8×) — i.e. `PlayerNft[GameNftInfo].PlayerWalletAddress` (the wallet the account linked), not
  typed each time.
- **`ProtectionPassword`** ← a **user-entered text field** of the mint widget (no stored source literal; the
  player types the protection password in the dialog).
⇒ P9-002 answered: right-clicking the Export Character Scroll opens the NFT mint window (`NFT_WD` /
`NftCharacherInfo`), which calls `CreateNftCharter(own PlayerID, GameNftInfo wallet address, typed
protection password)`. The native thunk (batch 1) forwards them to `vtable+0x1100`.

## P9-082 — ShopItem give-count (G-P3-59)
`ShopItem_C.ExecuteUbergraph_ShopItem` calls **`Server_TestShopGiveRewardItem(ItemID, <count>)`** through
the player's `SocialSystemComponent` (`GetSocialComponent`). The two args:
- arg 1 = **`ItemID`** (the widget's `ItemID` int property),
- arg 2 = an **`EX_SwitchValue`** on a bool (`Temp_bool_Variable`) selecting the widget's **`ItemCount`**
  property.
⇒ the count the client hands to the give is the **widget `ItemCount`** (the purchase quantity), **not**
`npc_shop_item.sell_price`. For a single item `ItemCount` is 1 (or the shop row's fixed quantity); the bool
switch picks between the single/standard path and the `ItemCount` path. So the earlier "§2d.4 sell_price =
pieces a give hands out" is **corrected for the client side**: the client passes `ItemCount`. Whether the
**server** honours `ItemCount > 1` for a non-stacking item (the G-P3-59 limitation) stays server-side — the
client will send the count regardless.

## P9-019 — GM window number rounding [still pending]
This widget export (`ShopItem|GameMaster|GmPanel|Nft|Charter|ExportCharacter`) captured **no GM panel**
Blueprint — the GM window uses a different package name. So P9-019 (does a GM page round a number when it
fills its form, making an untouched page an edit) is **not** answered here; it needs the GM-panel WBP by its
real name (a later kismet pass) or a live save of an untouched page on our server (game currently closed).

---
Rows ticked: P9-002 (field-fill), P9-082 (give-count = ItemCount, corrects sell_price). P9-019 pending the
GM-panel widget. Evidence: kismet of `NftCharacherInfo`/`NFT_WD`/`ShopItem` (build-17) + batch-1 native
shape. Game data only; no network addresses, no player/character data, no keys.

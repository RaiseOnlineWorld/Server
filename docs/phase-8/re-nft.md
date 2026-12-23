# Phase 8 — NFT system (static RE 2026-12-22)

Moved to phase 8 (K206 (4)). The client has a full **NFT** feature: mint a character/item as an NFT tied to a blockchain **wallet address**, and equip NFT items for a **set bonus**. All records on `PlayerControllerNative` / `SocialSystemNativeComponet`. Data: `DataTables/NFTSystem/DT_ItemNFTInfoDB`. UI: `NftOverview/NFT_WD`, `NFTScroll/NftCharacherInfo`/`NftCharacterDetay`/`NFTRequirements`, `Emre/WBP_NFTSetBonusAsMenu`.

## Records
| Record | Dir | Params / meaning |
|---|---|---|
| **`CreateNftCharter(int, FString, FString)`** @0x14551BE50 | c2s | mint a character as an NFT ("charter") — int = character id/slot; the two strings = wallet address + charter/metadata (name/uri). |
| **`Server_SetNFTBonus(…)`** @0x145568430 | c2s | set/activate the NFT set-bonus selection. |
| **`NativeServerNftEquip(…)`** @0x14554EF10 / **`NativeServerNftUnEquip`** @0x14554EFE0 / **`NativeServerNftUnEquipBySlot`** @0x14554F070 | c2s | equip / unequip an NFT item (for the set bonus); by slot. |
| **`ClinetSendNft(…)`** @0x145519660 / **`ClinetSendDeleteNft`** @0x145519270 | s2c | push an NFT entry to the client / delete one. |
| **`Client_CharacterNFTMintResult(…)`** @0x1455D2F30 / `OnCharacterNFTMintResult` | s2c | the mint result (success/fail + the minted NFT). `GameManeger.updateCharacterNFTMint` @0x1455874B0 applies it. |
| **`Client_GetNFTBonusChangeMenu`** @0x1455D52C0 / `OnGetNFTBonusChangeMenu` | s2c | the NFT set-bonus menu/options (`WBP_NFTSetBonusAsMenu`). |
| **`Client_NFTBonusSetResult`** @0x1455D60B0 / `OnNFTBonusSetResult` | s2c | the result of `Server_SetNFTBonus`. |
| **`OnClinetNft`** | s2c | generic NFT push to the client. |
| **`GameManeger.GetPlayerWalletAdress`** @0x145532480 | local/server | the player's linked wallet address (the blockchain account the NFTs bind to). |

## What it does
- A player links a **wallet address** (`GetPlayerWalletAdress`); the server can **mint** their character as an NFT (`CreateNftCharter` → `Client_CharacterNFTMintResult`) and mint/track NFT **items** (`DT_ItemNFTInfoDB`, `ClinetSendNft`/`ClinetSendDeleteNft`).
- Equipping NFT items (`NativeServerNftEquip`/`UnEquip`/`UnEquipBySlot`) grants an **NFT set bonus**, chosen via the bonus menu (`Client_GetNFTBonusChangeMenu`) and set by `Server_SetNFTBonus` → `Client_NFTBonusSetResult`.

## For the phase-8 decision
This is a **blockchain-integration** feature (wallet address + mint). For a private/local server, phase 8 can **stub** it: accept the records, answer with a benign result (mint "unavailable" / no wallet), and treat the NFT **set-bonus** purely as a server-side item-set rule from `DT_ItemNFTInfoDB` if the set bonus is wanted without real minting. Nothing here requires an actual chain unless the design wants it. The records above are the full client surface to satisfy (ack them so the UI doesn't hang).

## Open / capture
- Exact param layouts of `Server_SetNFTBonus` / the equip RPCs / the mint-result struct (shared thunks → live `read_functions`), the mint-result code set, and `DT_ItemNFTInfoDB` contents (DataTable export).

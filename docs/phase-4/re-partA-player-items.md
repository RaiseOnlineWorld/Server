# RE-MASTER-QUEUE Part A — A1 (chat/Export Scroll), A2 (items), A4 (skill points/helper)

2026-12-23, fork. Method: kismet static disassembly of the OLD build (zendecoded) + the exported DataTables. Build caveat: old-build BP; 17.0.0 logic largely unchanged but confirm where noted. No player names/addresses/keys (K125). Verdict per item: verified / inferred / not-found.

## Headline
A1/A2/A4 are **overwhelmingly native (MMO_Native_Player) or 17.0.0-new or DataTable data — NOT old-build Blueprint.** Route them to the Ghidra worker (addresses below) rather than kismet. The few genuinely data/BP-answerable points are resolved here.

## A1 — chat line → server, Export Scroll 810412000
- **Q1 Export Char Scroll 810412000 → CreateNftCharter(PlayerID, WalletAddress, ProtectionPassword):** `not-found in old-build BP`. `CreateNftCharter` / any `Nft*` function is absent from zendecoded (ModularPlayerCharacter + all BP) → it is 17.0.0-new or native. The right-click use path itself is `ServerUseItem(Index, IsEquipmentSlot, EquipmentSlotType)` (BP RPC on ModularPlayerCharacter → ubergraph); the NFT window + its 3 fields are new/native. → Ghidra on the 17.0.0 native, or infer from the in-game dump/SDK struct.
- **Q2 BP_JailEscape_C ClickDistance + item 389041000 before JailEscape:** `verified`, already answered in docs/phase-4/re-build17-crafting-and-class-exports.md — ClickDistance = `VSize(player−gate) ≤ 1500.0` uu; the gate BP has **no** reference to item 389041000 and no HasItem/inventory check — within 1500 uu it only opens the escape panel via `LocalShowBpJailEspace`. Any 389041000 requirement is in the panel/interface handler or server-side.
- **Q3 dialog type 31 → Server_CharacterSkillTransferRequest:** `not-found in old-build BP`. `SkillTransfer*` absent from zendecoded → 17.0.0-new/native (also Phase-5 T16). → Ghidra.
- **Q4 arrow count / FlySkillConsume / item 391010101:** `inferred native`. In old-build BP, `OnArrowMagic` and `SpawnProjectileArrow` are thin dispatchers into the ubergraph with no item/count/391010101 check; `FlySkillConsume` is not a BP function → arrow/quiver consumption is native. → Ghidra.
- **"/zc 5500 name 10" — is the whole rest sent?** `inferred native`. The typed line reaches `ChatWidget::ChatWindowGlobalCommand(StringChat, Color, TargetKill)` → `ExecuteUbergraph(1145)`; the command-split and the actual send go through the native Socket.IO chat connection (no BP server RPC carries it). Whether the full trailing string is forwarded is decided in the ubergraph/native socket, not in the BP dispatcher → confirm in Ghidra / a chat capture. (ChatWidget has no BP "SendChat/Server…" command sender; sends are native.)

## A2 — items (task-38b-items 11 questions)
- **Q1 ReqLevel/ReqLevelMax refuse (test 0x14579EDD0):** native → Ghidra (address given in the task).
- **Q2 two buffs of one kind exclude / scroll ends at death:** native/server → Ghidra.
- **Q3 kind 33 percent+flat fields; kinds 244/10 magic attack; kind 233 staff defence:** DataTable column semantics → data/native.
- **Q4 AttackSpeed form for kind 206 (100 = nothing or +100%):** DataTable value interpretation → data/native.
- **Q5 direct type 35 (all worn or one), EndDamage 255; Q6 direct type 51 (%HP, radius), kind 237 defence; Q7 Special<Class>Amount columns:** DataTable/native → Ghidra + data.
- **Q8 pet items 508149410–508149460 → which NPC:** `verified (data)`. Mapping is `DT_PetInfoDB` (data/csv/row_PetInfoDT.csv): `ItemNum → PetID → PetName`; summon spawns the `Pet_C` actor for that PetID. In this old snapshot: ItemNum 508149400 → PetID 100031 "Otto", 508149470 → 100032 "Puppy (xmas)" (the exact 410–460 ids are not in the old export; the 17.0.0 table carries the full range — read it there).
- **Q9 users of KuleLunaskar/KuleProtean/Gift Rain/CrystalFor/kind 236:** DataTable (skill/MAGIC user column) → data.
- **Q10 Quiver of Eternity arrow drop / client check for 391010101:** native (see Q4) → Ghidra.
- **Q11 Export/Summon/Resurrection scroll on right-click:** Export = NFT (new/native, see A1 Q1); the "Resurrection Scroll names Great mana potion as its effect" is a DataTable item-effect naming quirk (effect-id reused) → data.

## A4 — skill points & player helper (skill-points.md §6: RE-1 … RE-8)
`All 8 are NATIVE` — the source's own "Read" column cites a native address for each. Route to Ghidra with these anchors:
- RE-1 skill-point copy into pawn: `SetSkillPoint` 0x1455716F0, the copy `FUN_1454EA5B0`, stores to pawn `+0x30DC`; truncation to u8?
- RE-3 `SkillPointChangeClinet` native body (optimistic vs wait; succes/FreeSkillPoint/newTypeValue).
- RE-4 "+" button client gates + job-class gate `0x1457C24B0`.
- RE-5 `AllSkillPointChangeClinet` + `Client_ResetPointCallback` 0x145514210 result codes/order.
- RE-6 `Server_SocialCommand_ResetPoints` thunk 0x1455ECDD0 callers; `getSkillRedistributionCost` 0x145584660 (what sets bIsFree).
- RE-7 `AllSkillPointPreset` (absolute vs additive) + `Client_SkillPointPresetResult` body.
- RE-8 `SendSkillPoint(SkillPoint[], Class)` native body.
Only the widget-side reads are BP (RE-2 skill-window free-points text binding; RE-4 the "+" button handler widget; RE-7 preset widget send path) — but the gates/limits themselves are native. No old-build BP decode adds to what §3/§4 of skill-points.md already settled.

## For the Ghidra worker (native backlog surfaced by Part A)
0x14579EDD0 (item ReqLevel test), 0x1455716F0 (SetSkillPoint), FUN_1454EA5B0 (skill-point copy), 0x1457C24B0 (job-class gate), 0x145514210 (Client_ResetPointCallback), 0x1455ECDD0 (ResetPoints thunk), 0x145584660 (getSkillRedistributionCost); plus the 17.0.0-new natives CreateNftCharter, Server_CharacterSkillTransferRequest, FlySkillConsume (resolve via the 17.0.0 live dump UObject addrs + read_function_code while a safe client is up).

# Professions — crafting, fishing, dismantle, craft-exchange (T32, static RE 2026-12-21)

All on **`SocialSystemNativeComponet`** (the social component, reached from UI via `SocialControllerInterface.GetSocialComponent`), plus the `MMOFishingArea` world actor. Records from the client UFunction→native map + the `Crafting` widget BP (`Blueprints/UserInterface/Crafting/Crafting`). Native-map addresses for the c2s RPCs are shared exec-thunks, so exact param layouts need a live `read_functions` (client was closed); the names + flow + result records are below.

## Profession kinds — `CraftSytemType` (live-verified, `re-rpc-enums.md`)
None 0, FishCraft 1, WoodCutter 2, FarmCraft 3, MineCraft 4, Archaeology 5, Stonemasonry 6, Skinning 7, Alchemy 8, ArmorSmithing 9, Blacksmithing 10, Carpentry 11, Cooking 12, Harvesting 13, JewelCrafting 14, Tailoring 15, WeaponCrafting 16, Leatherworking 17, Herbalism 18, MaxCraft 19. Grouping `CraftSytemGrup` {Professions 0, Gatherings 1}; non-careering `CraftSytemTypeNonCareering` {None 0, XMas 1, Other 2}.

## Crafting
Recipe asset: **`CraftingExchangeAsset`** (`.Build` @0x145508FA0) — a `CraftExchangeInfo` row: inputs (materials) → output, per `CraftSytemType`. The UI caches them as `MMOCraftCache` (`Type`, `MainIcon`, materials).

**c2s (`SocialSystemNativeComponet`):**
- **`Server_CraftingStart`** (@thunk 0x1427AF4C0) — begin crafting the selected recipe (the recipe id/type + count; exact params need live read). Sent from the `Crafting` widget after a requirements check (`Check Craft Exp Data`, material/level/exp gates).
- **`Server_CraftingCancel`** (@thunk 0x142776980) — cancel the in-progress craft (the widget calls `GetSocialComponent().Server_CraftingCancel()`).

**s2c (client handlers / BIEs):**
- **`OnCraftionProcessStatusChange`** — the craft process state changed (start/progress/finish/fail) → drives `CraftingProggesBar`.
- **`OnCraftTimeDurationChange`** — the craft timer/duration (per-step time) → progress bar timing.
- **`Client_CraftingProcessSpeedChange`** / **`OnCraftingProcessSpeedBonus`** — the process-speed bonus changed (speed buffs/skill).
- **`OnCraftExchangeResult`** — the craft completed: the produced item(s) → `CraftingSuccesReward` (`RewardItems`). `OnCrossExchangeResult` = the cross/alt exchange result; `OnExchangeItemRunResult` = an item-run exchange result.
- **`OnCraftSytemXp`** — profession XP gained for the `CraftSytemType`.

**Client timing/bonus helpers (local calc):** `CraftSkillGetSpeedBonus` (@0x14551BA50), `CraftSkillGetRateBonus` (@0x14551B9C0) — per-profession speed/success-rate bonuses from the player's skill level. The craft **timer is server-authoritative** (`OnCraftTimeDurationChange` pushes the duration); the client only renders the bar. On an error mid-batch the UI shows "…automatically continue" (auto-retry) vs Stop.

**Flow:** pick profession tab → pick recipe (`CraftExchangeInfo`) → requirements check (materials, profession level/exp) → `Server_CraftingStart` → server runs the timer, pushes `OnCraftionProcessStatusChange`/`OnCraftTimeDurationChange` → on finish `OnCraftExchangeResult` (products) + `OnCraftSytemXp` (xp); or `Server_CraftingCancel`.

## Dismantle
Recipe asset: **`DismantleExchangeAsset`** (`.Build` @0x145508FA0) — the item→materials breakdown table. Result record: **`OnDismantleResult`** (s2c) — the materials yielded from dismantling an item. The c2s dismantle request rides the exchange path (an `ExecuteExchange`/item-run style call with the dismantle recipe; exact RPC needs a live read). Server-authoritative outcome (random material yield per the asset), pushed via `OnDismantleResult`.

## Fishing
World actor **`MMOFishingArea`** (fishing zones): `OnSpawn` (@0x145508FA0), `GenerateComponents` (@0x1455221B0), `OnAreaBeginOverlap`/`OnAreaEndOverlap` (@0x14554FA90/0x14554FDD0 — enter/leave the fishing water), `OnSlotClinetOverlap`, `RefrehArea`, `GetLTSAtDistance`. The player fishes while overlapping the area.
- **s2c:** `OnClient_WacthFish` (the fish-watch / bite event — a fish is on / the mini-game state) and `OnPossesFishMessage` (fishing possession/result message). Catch feeds `FishCraft` (profession 1) and `CollectionRacePlus` fishing (`OnSendClinetUpdateCollectionRacePlusFish`, the fishing event/race).
- Fishing is start-in-area + server-driven bite/catch (the client shows the watch/mini-game; the server decides the catch), results pushed via the two s2c above.

## Craft-exchange / exchange family (the item exchange engine)
The craft/dismantle outputs ride a generic **exchange** engine (`...ExchangeAsset.Build` @0x145508FA0 shared by Crafting/Dismantle/RewindableItemUpgrade): inputs consumed → outputs granted, server-side, result pushed to the client. `OnCraftExchangeResult`/`OnCrossExchangeResult`/`OnExchangeItemRunResult` are its result records. (Note: this is the *crafting* exchange, distinct from player-to-player trade `ServerTradeReady…` in T35 and the `ExchangeDecide`/`ExecuteExchange`/`CheckExchange` trade path.)

## Server part (for the reimpl)
- **Crafting:** accept `Server_CraftingStart` (validate recipe owned/unlocked for the profession, materials present, level/exp gate) → consume inputs, run the server timer (push `OnCraftTimeDurationChange` + `OnCraftionProcessStatusChange`), on finish grant the output (`CraftingExchangeAsset` row) via `OnCraftExchangeResult` and award `OnCraftSytemXp`. Honour `Server_CraftingCancel` (stop, refund per rule). Speed/rate are server-applied from the player's profession skill (client `CraftSkillGet*Bonus` is display-only).
- **Dismantle:** consume the item, roll the `DismantleExchangeAsset` yield, push `OnDismantleResult`.
- **Fishing:** gate on being in an `MMOFishingArea`, run the bite/catch, push `OnClient_WacthFish`/`OnPossesFishMessage`, grant the fish + `FishCraft` xp.

## Open / needs a live read or capture
- Exact param layouts of `Server_CraftingStart` / the dismantle & fishing c2s (shared thunks → need live `read_functions` on `SocialSystemNativeComponet`).
- The result-code / status enums of `OnCraftionProcessStatusChange` and `OnDismantleResult` (not enum-bound in the BP; server/DB data).
- `CraftingExchangeAsset`/`DismantleExchangeAsset` row contents = the recipe DB (export from the PAK DataTables, per script-driven-exports).

## Correction (T32 implementer, server-body read 2026-12-22)
From the real server body `Server_RunCraftingExchange` (`SocialSystemNativeComponet` vtable+0x758 = **0x1456D2AA0**):
- **Materials are consumed at the END, not at start.** `Server_CraftingStart`/`Server_CraftingCancel` only **set/clear the craft start time** and send `Client_CraftingProcessStatusChange`. The inputs are taken (and the output granted) by **`Server_RunCraftingExchange`** when the craft completes — so a cancel before completion costs no materials.
- **Timed recipe gate:** starting a timed recipe sets `PlayerCraftInfo.TimeDuration[cType] = now + minutes × 600000000 ticks` (600000000 ticks = 1 minute; UE `FDateTime` 100 ns ticks). The **next craft of that profession (`cType`) is refused with result code 14** until that time passes. So the per-profession cooldown/timer is a server-side `TimeDuration[cType]` stamp, and code 14 = "still crafting / on cooldown for this profession".
- (Supersedes this doc's earlier "consume inputs at Start / run the server timer then grant" wording — the consume+grant is the END step `Server_RunCraftingExchange`; Start only stamps the timer.)

## LIVE — authoritative profession RPC param layouts (#2, read_functions on SocialSystemNativeComponet, 2026-12-22)
Real UFunction params behind the shared thunks (class @0x7FE8DDFC9E10):
- **`Server_CraftingStart()`** — NO params. The recipe/craft selection is carried in the component's pre-set craft state (set before Start), not passed. (So T32's `TimeDuration[cType]` stamp reads cType from that state, not a Start arg.)
- **`Server_CraftingCancel()`** — no params.
- **`Server_RunCraftingExchange(CraftingExchangeInfo: CraftingExchangeAsset*)`** — the exchange that consumes materials + produces output (the END step; cf. T32 consume-at-end).
- **`Server_RunDismantle(DismantleAsset: DismantleExchangeAsset*, SlotIndex: int, ItemId: int)`** — dismantle a specific slot/item via a dismantle recipe asset.
- **`Server_CraftingXPManupulation(cType: enum, xpAmount: int64, ManupulationType: byte)`** — server/GM XP adjust per profession.
- **`Server_TestCraftingBonusSkill(fRateBonus: float, CraftType: enum, BonusType: int)`** — apply/test a craft bonus.

Results (s2c): **`Client_CraftingProcessStatusChange(bStatus: bool)`** (craft in-progress toggle); **`OnDismantleResult(iResultCode: int, RewardItem: ExchangeRewardItemInfo)`** + **`Client_DismantleResult(iResultCode: int, RewardItem: ExchangeRewardItemInfo)`**.

**`ExchangeRewardItemInfo`** (92 B): ItemNum@0, Amount@4, Duration@8, RemainingRentalTime@12, ExpirationTime@16, bFlag@20(byte), **RuneDetails@24 (64B = `ItemRuinSlot`)**, Droprate@88(int). So a craft/dismantle reward item carries its own rune-socket block (see [[re-sets-runes]]).

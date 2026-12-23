# C7 — Profession foods/scrolls buffs (static, 2026-12-23)

Static pass from SDK header `RiseOnline-Win64-Shipping_SDK-Ingame_17.h` + live reflection
dumps (`build17-live/*.jsonl`). The "crafting body" = **`MMO_Native_Player`** (same native
class as the combat formulas). Live addrs below are UFunction objects (not code); native
code_addr resolution needs a live session (game currently closed) and some xrefs are blocked
on Ghidra auto-analysis (still `analyzing:true`).

## Q3 — Client_CraftingProcessSpeedChange: yes, 1 byte

* `MMO_Native_Player.Client_CraftingProcessSpeedChange(speedValue : Byte)` @ 0x7FE8DE4F8AD8 —
  **server→client RPC carrying a single byte** = the new crafting speed bonus.
* Received value flows into `MMO_Native_Player.OnCraftingProcessSpeedBonus(speedValue : Byte)`
  @ 0x7FE8DE50DAD8, which (by name) applies it to the field at +0xACA.
* So the client contract is: **1 byte `speedValue` → sets `m_CraftingProcessSpeedBonus` (+0xACA).**
  Whether the *trigger* is specifically a crafting potion/scroll (vs title/premium/event) is
  decided by the server-side sender — not visible in client reflection; needs the sender
  decompile to attribute the exact cause. The wire shape is settled: one byte.

## Q2 — writers of +0xACA and +0x12AA

* **+0xACA = `m_CraftingProcessSpeedBonus`** (uint8, ByteProperty — reflected). Writer:
  **`OnCraftingProcessSpeedBonus(speedValue:Byte)`** (the RPC handler above). Strong match
  (name + single byte param + field name); confirming the store targets exactly +0xACA is a
  one-line decompile (pending live/Ghidra).
* **+0x12AA = NOT a reflected property** — the usmap reflection shows `Pad_12AA[0x0002]` (2-byte
  padding) there, so "craft experience" at +0x12AA is a **native, non-reflected field**. Its
  writer cannot be named from reflection; it needs a Ghidra xref/decompile on
  `MMO_Native_Player+0x12AA` (**blocked**: auto-analysis still running + game closed for the
  native code_addr). Note: the crafting-exp *computation* is
  `getFinalEarnExpByCrafting(nExp:Int64, premium, external, skill, server, rune) → Int64`
  @ 0x7FE8DE4FEDB8 — but that returns Int64, so +0x12AA (2 bytes) is not the exp total; more
  likely a craft-exp bonus% / small accumulator. Confirm by decompile.

## Q1 — does any server-side body read gathering/fishing buffs?

**Crafting: yes, explicitly.** `MMO_Native_Player` has a dedicated bonus-consuming family that
takes the buff percentages as parameters and returns the final value:
* `getFinalEarnExpByCrafting(nExp, premium, external, skill, server, rune)` — final craft XP
* `getFinalSuccessTimeByCrafting(fSuccessTime, cType, premium, class, external, skill, rune)` — craft speed/time
* `getFinalCooldownByCrafting(iCooldownTime, premium, external, skill)` — craft cooldown
* `getFinalLoseGoldByCrafting(nCost, premium, external, clanBuilding)` — craft cost

**Gathering / fishing: NO equivalent named `getFinal*ByGathering/ByFishing` consumer exists.**
The buffs are modeled as data and applied through the generic external-bonus system, not a
dedicated per-action reader:
* `MMO_Native_Player` fields: `m_GatheringDoubleDropRate` (0x144C), `m_GatheringDoubleXPRate`
  (0x1450), `m_CraftingDoubleXPRate` (0x1454).
* `PREMIUM_ITEM` (TableRowBase; DB table, 9 rows in the decrypted DB): `FishingSpeedRateBonus`
  (+0x70), `FishingXPBonus` (+0x74).
* `ExternalTitleBonuses` / `ExternalTitleBonusesWithCooldown`: `GatheringXPBonus`,
  `GatheringTurnSpeedBonus` (ExtraBonusInfo / …WithCooldown).
* Enums: `EExternalBonusTypes` GatheringXp(24)/GatheringTurnSpeedBonus(40)/GatheringDoubleDropRateBonus(48)/
  GatheringDoubleXPRateBonus(49); `PremiumPropertyOpCodes` GatheringTurnRateBonus(16)/
  GatheringXPPercentBonus(17)/FishingSpeed(26)/FishingXPBonus(27)/FishingSuccessRate(28)/
  GatheringDoubleDropRate(29)/GatheringDoubleXPRate(30); `EGatheringItemSubBonusType`
  None/ExperienceBonus/TurnSpeedBonus/DropRateBonus.
* Catch chance: `bIsFishCatch` flag (+0x215 on the fishing actor) + `FishingSuccessRate`
  premium op; **no standalone catch-chance computation function** surfaced.

**Honest conclusion for Q1:** the gathering/fishing speed/XP/catch buffs are *stored and
typed*, and crafting has explicit server-side consumers, but there is **no dedicated named
gathering/fishing bonus-reader** in reflection — the read path is either inlined or runs
through the generic bonus-aggregation system. Confirming whether a server body reads them
during an actual gather/fish action (and where) requires a Ghidra decompile of the gather/fish
handlers (blocked on analysis + game closed). This is the one part that cannot be answered
from reflection alone.

## Next to close it (needs live own-server session or Ghidra idle)
1. Decompile `OnCraftingProcessSpeedBonus` → confirm store to +0xACA; decompile the writer of
   native +0x12AA (xref MMO_Native_Player+0x12AA).
2. Decompile the gather/fish action handlers to see if/where the gathering/fishing bonus fields
   are read (answers Q1 definitively).
3. Live `read_class` to name any param enums (e.g. CraftSytemType) alongside the queued C5/C6
   enum confirmations.

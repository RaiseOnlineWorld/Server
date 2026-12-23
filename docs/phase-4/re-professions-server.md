# Professions: the server bodies in the client binary (Phase 4 Task 32)

Read statically on 2026-12-22 (Ghidra, `RiseOnline-Win64-Shipping`, image base 0x140000000; read-only). Unlike the item services of Task 11c, the shipping client still holds the **server bodies** of the profession requests of `SocialSystemNativeComponet`: the C++ vtable (`0x149F099A8`, `re-quest-awake-structs.md`) points at full implementations. This completes and corrects `re-professions.md` (the RE peer's first pass, which guessed that the materials are taken at the start). Struct offsets come from the SDK dump (`RiseOnline-Win64-Shipping_SDK-Ingame.h`); `player` is the `MMO_Native_Player` the component reaches through `+0x1A0` (`NativeOwnerController`) `+0x928`; `comp` is the component.

## Request and record addresses

| Record | Exec thunk | Body | Notes |
|---|---|---|---|
| `Server_CraftingStart()` | `0x1427AF4C0` | vtable+0x740 = `0x1456CD3D0` | no parameter |
| `Server_CraftingCancel()` | `0x142776980` (shared) | vtable+0x738 = `0x1456CD390` | no parameter |
| `Server_RunCraftingExchange(CraftingExchangeInfo)` | `0x1455EC770` | vtable+0x758 = `0x1456D2AA0` | object of class `CraftingExchangeAsset` |
| `Server_CraftingXPManupulation(cType, xpAmount, ManupulationType)` | `0x1455E97A0` | vtable+0x760 = `0x1456CD410` | |
| `Server_RunDismantle(DismantleAsset, SlotIndex, ItemId)` | `0x1455EC800` | vtable+0x618 = `0x1456D4D30` | object of class `DismantleExchangeAsset` |
| `Server_PossesFishSlot(PossesObject)` | `0x1455EC270` | vtable+0x788 = `0x1456D1C00` → `0x145685760` | object of class `MMOFishingArea` |
| `Server_PossesObject(PossesObject)` | `0x1455EC300` | vtable+0x790 = `0x1456D1C80` → `0x145686370` | object of class `NativeObjeActor` (a gathering node) |
| `Client_CraftExchangeResult(iResultCode, RewardItemArray)` | sender `0x1455BF1F0` | | the array's element is **`ITEMTABLE`** (inner property constructor `0x1454A29E0` registers `L"ITEMTABLE"`; elements of 0xF8 bytes) |
| `Client_CraftingProcessStatusChange(bStatus)` | sender `0x1455BF3C0` | | |
| `Client_CraftSytemXp(CraftType, NewXp, currentXp)` | sender `0x1455BF300` | | `NewXp` is the **change** (negative for a loss), `currentXp` the total |
| `Client_CraftTimeDurationChange(CraftType, TimeDuration)` | sender `0x1455BF360` | | |
| `Client_DismantleResult(iResultCode, RewardItem)` | sender `0x1455BF400` | | |
| `Client_PossesFishMessage(MessageFish)` | sender `0x1455BFF20` | | an English text |

## Clocks

- `0x14C48CD88` (int): the Unix time in **seconds** (`0x141218530`: ticks since 1970-01-01 / 10^7).
- `0x14C48D3B8` (int64): read as the current instant in `FDateTime` **ticks** (100 ns), from its use (`minutes x 600 000 000` is added to it); its writer was not read. `PlayerCraftInfo.TimeDuration` is such a tick count: the instant the profession's cooldown ends.
- The seconds clock comes from `0x141464850` -> `GetLocalTime`, so the official server counts in the **local time** of its machine. Our `Client_UpdateServerTime` sends UTC ticks; sending `TimeDuration` in that same clock is `guessed` until the client's reading of it is checked.

## Start and cancel

- **Start** (`0x1456CD3D0`): `comp+0xE8 = unix seconds`; `player+0xA9D = 1`; `Client_CraftingProcessStatusChange(true)`. No check at all.
- **Cancel** (`0x1456CD390`): `comp+0xE8 = 0`; `player+0xA9D = 0`; `Client_CraftingProcessStatusChange(false)`.

Nothing is taken or reserved at the start: the start only opens the time window that the exchange checks.

## The craft (`Server_RunCraftingExchange`, `0x1456D2AA0`)

Global switch `0x14BEEB674` (1 in the build): off → no answer. Asset offsets: `0x51 cType`, `0x58 CraftLevelInfo`, `0x60 NeedWeight`, `0x64 MinCraftLevel`, `0x68 SuccesTime`, `0x70/0x78 NeedItemArray`, `0x80/0x88 NeedCraftTypeAndXPInfo`, `0x90 TimeMinutes`, `0x94 bGiveAllReward`, `0x98/0xA0 RewardItemArray` (0x5C bytes each), `0xA8 GainCraftingExp`, `0xAC LoseCraftingExp`, `0xB0 cLoseType`, `0xB4 LoseGold`, `0xD0/0xD8 RewardItemExArray`, `0xE0 bGiveAllRewardEx`, `0xE1 NeedReqLevel`. `bIsActive` is **not** checked.

Checks in the body's order, with the code of `Client_CraftExchangeResult`:

| # | Check | Code |
|---|---|---|
| 1 | no player or no asset | 1 |
| 2 | `player+0xED5` clear (the player is not in the world) | no answer |
| 3 | `EPunishmentTypes` 13 `CraftingExchangePunishment` active | no answer; the punishment notice (`0x1457C57C0`) |
| 4 | busy: `0x1456DC750`, vfunc +0x1060 (dead), `0x1455F1C10`, `m_bMerchantState` (+0x1D20) ≠ 0, `+0xF41` | 1 |
| 5 | `TimeMinutes > 0`, `cType` ≠ 0 and now (ticks) < `PlayerCraftInfo[cType].TimeDuration` | 14 |
| 6 | `0x1456DC750` again | 10 (unreachable after 4) |
| 7 | `IsMount` (+0xCB8) ≥ 1 | 11 |
| 8 | no start (`comp+0xE8` = 0) | 12 |
| 9 | `SuccesTime > 0` and switch `0x14BEEB759` (1): `now_s − start_s < (int)(final_success_time × 0.75)` (float `0x14BEEB75C` = 0.75) | 13 |
| 10 | `NeedReqLevel` ≠ 0 and above `m_bLevel` (+0x1051) | 15 |
| 11 | `cType` ≠ 0: the profession level of `cType`'s experience on `CraftLevelInfo`'s level list (below), 0 without a list, is below `MinCraftLevel` | 8 |
| 12 | an entry of `NeedCraftTypeAndXPInfo` whose type is not 0 or 19 needs more experience than held | 8 |
| 13 | `NeedWeight` ≠ 0 and `m_sItemWeight + NeedWeight > m_sMaxWeight` | 2 |
| 14 | `LoseGold` ≠ 0 and above the gold | 3 |
| 15 | `cLoseType` outside the profession array | 4 |
| 16 | `RewardItemArray` empty | no answer |
| 17 | free inventory slots (`0x1457874E0`) < `n + 1`, `n` = (give all ? reward count : 1) + (extra rewards ? (give all extra ? extra count : 1) : 0) | 9 |
| 18 | per input: the **first** inventory slot holding the item has fewer than `Amount` pieces | 5 |
| 19 | not every input was found | 6 |
| 20 | an input could not be removed (`0x1457AEE70`, reason 12 `DeleteOperationCraftingExchange`) | 7 |
| 21 | draw: the `Droprate`s of the list do not add up to 10000, or the drawn item is unknown | 7 |
| — | done | 0 |

**Profession level** (step 11): the level list holds `(level, MinXp, MaxXp)`. Experience at or above the last row's `MaxXp` gives the last row's level; otherwise the first row with `MinXp ≤ xp ≤ MaxXp`, and 1 when none fits. The result is clamped to 1 … 50.

**Rewards.** With `bGiveAllReward` every reward is given (an item that `0x145739BA0` does not know is skipped). Without it one is drawn: a table of 10 000 bytes gets `Droprate` entries of each reward's index + 1, is shuffled with the player's stream and one entry is taken; each reward's chance is `Droprate / 10000`. The extra list (`RewardItemExArray`) does the same; an extra reward whose `ItemNum` is 0 gives nothing. Each reward is given with `EGiveItemType` 7 (`ObjectDrop`) and the text `CraftingReward(<description>)` (`CraftingRewardEx(…)` for the extra list), and its `ITEMTABLE` row is added to the answer's array.

**After the rewards**, in this order:
1. `TimeMinutes > 0`: `TimeDuration[cType] = now_ticks + round(final_minutes × 600 000 000)`, `Client_CraftTimeDurationChange(cType, TimeDuration)`. `final_minutes` (`0x1457C9F30`) = `m − m × premium.CraftingCDReducePercent / 100`, then minus the title bonus 0x26 when positive, not below 0.
2. `LoseCraftingExp` ≠ 0 and `cLoseType` ≠ 0: experience of `cLoseType` − `LoseCraftingExp`, not below 0 (`0x145785600`), `Client_CraftSytemXp(cLoseType, −loss, total)`.
3. `GainCraftingExp` ≠ 0 and `cType` ≠ 0: `gain` (`0x1457CA030`) = `g + g × premium.CraftingMixExpBonusPercent / 100` + title bonus 0x19 + two more player percentages (`+0x12AA` above 100, `+0xB8C`) + a clan percentage; doubled when `rand(0..=10000) ≤ title_bonus(0x32) × 100 + m_CraftingDoubleXPRate + premium.CraftingDoubleXPRateBonus × 100`; added (`0x145785540`, no cap) and told with `Client_CraftSytemXp(cType, gain, total)`.
4. `LoseGold > 0`: `cost` (`0x1457CA2C0`) = `c − c × premium.CraftingCostDiscountPercent / 100`, minus a clan percentage, minus the title bonus 0x27, not below 0; paid with `EGoldLossType` 14 `Crafting`.
5. `Client_CraftExchangeResult(0, rewards)`, then `comp+0xE8 = 0` (a new craft needs a new start).

**Final success time** (`0x1457CA440`, float, the client's `getFinalSuccessTimeByCrafting` too): with `t = SuccesTime` (seconds): `t − class% × t / 100` (`GATHERING_BONUS` of `cType` for the class category, `content.gathering_class_bonus`), `− (+0xB88)% × t / 100`, `− premium.CraftingMixSpeedBonusPercent × t / 100`, `− title bonus 0x29`, `− (m_aca − 100)% × t / 100` when the byte `+0xACA` is above 100; at least 1.0. Every percentage takes the base `t`.

## The GM experience change (`0x1456CD410`)

Only for `m_bAuthority` = 0 (a full GM; `AuthorityTypes`), only for `cType` inside the profession array. `ManupulationType` 1 sets the experience to `xpAmount` and sends `Client_CraftSytemXp(cType, 0, xpAmount)`; 2 adds a positive `xpAmount` or removes a negative one (as above, text `GMManupulation`); 0 and any other value do nothing. No answer otherwise.

## Dismantle (`0x1456D4D30`)

Switch: bit 0x40 of `0x14C48DF38` set → no answer. Asset offsets: `0x38 bIsActive`, `0x39 GiveAllReward`, `0x3A EquipType`, `0x3C NeedWeight`, `0x40 SuccesTime` (not read), `0x44 OwnerItemClass`, `0x48/0x50 RewardItemArray`, `0x58 LoseGold`.

| # | Check | Code |
|---|---|---|
| 1 | no asset, `SlotIndex` = −1, `ItemId` ≤ 0 or no reward | 1 |
| 2 | asset inactive or `EquipType` = 0 | 2 |
| 3 | no controller, or `0x1431021B0` | 3 |
| 4 | no player | 4 |
| 5 | `EPunishmentTypes` 22 `DismantlePunishment` | no answer; the punishment notice |
| 6 | busy (merchant state, `+0xF41`, `0x1456DC750`, `0x1455F1C10`, dead, a skill being applied) | 13 |
| 7 | the slot is outside the inventory, holds another item, its flag is 2, its `ExpirationTime` (+0x14) > 0, its flag is 1, 3, 14 or 18, or its flag ≥ 100 (protected) | 5 |
| 8 | the item is unknown or its `ItemClass` ≠ `OwnerItemClass` | 6 |
| 9 | `ItemClass` ∈ {5, 35, 38, 41} | 5 |
| 10 | the upgrade number of the item's name (`0x14574C970` reads it from `strName`): kinds 91 … 94 need 0, every other kind at most 6 | 5 |
| 11 | `LoseGold > 0` above the gold | 7 |
| 12 | weight + `NeedWeight` above the maximum | 8 |
| 13 | free slots < (give all ? reward count : 1) | 9 |
| 14 | the item could not be removed (`0x1457AFC00`, the whole stack) | 10 |
| 15 | the gold could not be paid (`EGoldLossType` 17 `Dismantle`) | 11 |
| 16 | give all: a reward could not be given | 12 |
| 17 | draw: `Droprate`s do not add up to 10 000 | 1 |
| 18 | draw: the drawn index is outside the list | 14 |
| — | done | 0, with the reward (give all: the last one given) |

Rewards with `ItemNum > 0` and `Amount ≠ 0` are given with `EGiveItemType` 10 (`ExchangeSystem`) and the text `Dismantle`. **The request's asset decides the rule; `EquipType` is not compared with the item.** The material, the gold and the rewards are separate calls in the official body: a failure after the removal leaves the item removed (codes 11, 12). Our server does all of it in one transaction (spec §11.4), so these codes cannot occur.

## Fishing: taking a slot (`0x145685760`)

The answer is always `Client_PossesFishMessage` with one of these texts, in this order:

| Check | Text |
|---|---|
| the area is not authoritative (`+0x168` ≠ 3) or no player | `Error Fishing` |
| `FishingPunishment` (11) | `You can't use Fishing system.` and the punishment notice |
| `player+0xED5` clear, or the switch `0x14C48DF5D` set | `Fishing System Disabled` |
| `PossesPlayerArrary` count ≥ `MaxPlayerPosses` | `MAX PLAYER SLOT` |
| `IsMount` (`player[0x197]`) ≥ 1 | `Player State Failed` |
| `player[0x1DE]` set | `Player State Not Run` |
| the player is already in the list | `Your progress already activated!` |
| merchant state, `+0xF41`, `0x1455F1C10` or dead | `Your character is busy or dead right now. You can't start fishing!` |
| neither equipment slot 8 nor 6 holds a rod of the area's `EquipItem` (by `MMOFishEquip.ItemId`), or a hand holds an item whose `Duration` (+0xC) is 0 | `Equipment Error` |
| the rod's item is unknown, or its `ReqLevel`/`ReqLevelMax` do not fit the player's fishing level (1 … 50; 1 without a level list) | `You can't use your equipment.` |
| the fishing level is below the rod's `ItemLevel` | `Equipment Level Error` |
| `UseItem` > 0 and the player has none (`0x14577C8B0`) | `bait not found` |
| the player is not in the area's overlap map (`FishAreaOverlepPlayer`, keyed by the player's id) | `Player FisihingSlot Far` |
| — | `Start Fishing Mode`: stealth ends, the player's resting state becomes 5 (`PlayerResHpType::FISH`), and a `PossesFishingActor` is added: turn time now, watch wait `rand(MinWatchFishTime, MaxWatchFishTime)`, the rod |

## Fishing: the area's tick (`0x14566EA80` → `0x145688E50`)

A slot whose player is gone or whose resting state (`+0xEF0`) is not 5 leaves the list. For every other one, with `t` = now − `TurnTime`:

**Waiting (state 1), `t > WatchWaitTime`: a bite.**
1. `UseItem > 0`: one bait is used (`0x1457AECF0`); without one the resting state becomes 0 and the text is `Bait Not found`.
2. `TurnTime` = now. The fish is drawn from `Level1_Fish` when the rod's `ItemLevel` is below 10, `Level2_Fish` below 20, `Level3_Fish` below 30, else `Level4_Fish`, evenly. `BeginPlay` (`0x1456734D0`) empties and fills them: `LevelN_Fish` = each fish of `LevelNDrop` `DropCount` (1 … 100) times, that `LevelNShuffle` (0 … 10) times over, **plus all of `LevelN-1_Fish`**, shuffled. `LevelNShuffle` is an int whose constructor default (`0x14566ED00`) is 1, and no area of the build sets it. So a rod catches the fish of its tier and of every lower one; 84 of the 148 areas have an empty tier that only this fills.
3. State 2; `Client_WacthFish(FishWatch 0, fish)`.

**Bitten (state 2), `t >` the fish's `WatchMin`: the pull.** State 1, `TurnTime` = now, then:
1. The next wait (switch `0x14BEEB790` = 1, `0x145735AA0`): `w / (1 + Σ percent / 100)`, 2 … 100 s, with `w = rand(MinWatchFishTime, MaxWatchFishTime)` in whole seconds and the percents of the class (`GATHERING_BONUS`), `premium.FishingSpeedRateBonus`, the gear (`0x1457812C0`: set bonus of gathering group 1 + of every group, limit 14) and the rod's `WachSpeedBonus`. The first wait after a slot is taken is `w` alone.
2. The catch: `(int)(rand[0,1) × 101) ≤ (int)(rate + rate × premium.FishingSuccessRateBonus / 100 + a profession skill's percent + the rod's RateBonus)`, `rate = (int)WatchRate`.
3. `Client_WacthFish(FishPull 2, fish)` or `(FishEscape 1, fish)`. An escape ends here.
4. Experience of `FishCraft`, while the total is below the last level's maximum: `FishExp`, plus `min(FishExp, trunc(FishExp × p / 100))` for the rod's `XpBonus`, the gear (`0x145781C00`, limit 13) and `premium.FishingXPBonus`, plus the title bonus 0x18; 0 … 5000; doubled on `rand(0, 10000) ≤ title(0x31) × 100 + m_GatheringDoubleXPRate + premium(0x1E) × 100`. At the maximum: `Client_CraftSytemXp(1, 0, total)`.
5. One fish, two on `rand(0, 10000) ≤ title(0x30) × 100 + m_GatheringDoubleDropRate + premium(0x1D) × 100`. For each: a slot for it and `FishWeight` of free weight, else resting state 0 and `Your Inventory is full or you have exceeded weight.`; the item (`EGiveItemType` 7); the weapons wear by 800 … 1000 damage (`ItemWoreOut(1, …)`); a hand whose item then has `Duration` 0 ends the fishing with `Your weapon is not allowed!`. `ItemWoreOut(1, …)` skips every item of kind 60 … 69 (its shield test, `docs/phase-3/formulas-skill-damage.md` §8.2), so a rod of kind 66 would not wear; all 29 rods of the build have kind 153 and do (corrected 2026-12-22).

**The rod.** The tick reads every number of the rod (level, waits, `RateBonus`, `XpBonus`, `WachSpeedBonus`) from the rod stored in the slot at the start; it never compares it with the hands, which it reads only for a broken item after a catch (read again 2026-12-22). Our server ends the fishing when the rod leaves the hands (`docs/phase-3/guessed-values.md`).

**The overlap** (`OnAreaBeginOverlap` → `0x145681D70`) is the engine's overlap with the area's spline mesh `FishAreaSplineBox`; the mesh is not among our exports, so its width is not known.

## Gathering: the request (`0x145686370`)

Switches first: `GatheringPunishment` (10) → the punishment notice; `0x14C48DF5E` or the profession's own switch set → code 15. Then the distance (≤ 2000 cm, 3D) → 6, `MaxPlayerPosses` reached → 5, already gathering → 7, the tools (`0x145674780`, `0x1457CB380`: not read); then stealth ends, the resting state becomes the node's and code 0 is sent. The codes are `EObjectErrorMessageType`, sent by `0x1455BFAF0` = `Client_ObjectEventLogMessage` (identified by the order of the function name globals: three before `Client_PossesFishMessage`, and by its enum's texts). The node's tick, its drops and its respawn were not read.

## The process speed (`Client_CraftingProcessSpeedChange`)

The body `0x14577E470` clamps `speedValue` to 100 … 150 and stores it at `+0xACA`, the byte that shortens the success time. Its server side is `0x1457825C0`, which does the same and sends the record; it has no native caller (a data reference only), so what grants the speed is not in the binary.

## Not read

- The gathering tick, tools and drops (above). The drop chances are in no client source (`content.gathering_item` is empty).
- The busy helpers `0x1456DC750` (gathering, from the client's text for code 10), `0x1455F1C10`, `+0xF41`, `+0xED5` are named from context.

# Item services beside the upgrade: the client's part (Phase 4 Task 11c)

Read on 2026-12-20 from the cooked Blueprints (kismet bytecode, `zendecoded/Content/MMO`) and the client binary (`RiseOnline-Win64-Shipping`, image base 0x140000000, Ghidra). It completes `RE-queue.md` Q-UP-1 to Q-UP-9. The server bodies of all these requests are stubs in the client (Q-UP-3, Q-UP-4), so their check order is ours; the register (`docs/phase-3/guessed-values.md`, rows "P4 T11c") names every guess. The server's side is `crates/ro-game/src/item/service/`.

## Where the client offers them

**No service stands at an NPC.** The windows open from the character bar and the main menu, so no request names an NPC and the server checks no distance.

| Window | Opened by | Request |
|---|---|---|
| `WBP_ItemProtection` | `CharacterBarButton` (ubergraph 0x6e5), `MainMenuGlobal` (0x1e1) | `Server_ProtectItem` |
| `WBP_ItemChangeModule` ("Cosmetics exchange") | `CosmeticsExchangeOpen` of the same two widgets | `Server_CrossExchange` |
| `Wb_ItemCombine` | `MainMenuGlobal` (0x1c6f) | `ServerChangeItem_v2` |
| `WBP_AwakeningLevel` | the answer `Client_CanAwakeLevelcHange`; asked for by `WBP_MasterHLM` (0x3167) | `Server_UpgradeAwakeLevel` |
| none | a button of the GM page `WBP_RAP_SelfPage` (0x61b1) | `Server_RecoverItem(0, 121210047, SoulBoundRecoverySystem)` |

## Cross exchange

**The player chooses the costume; nothing is drawn.** `Server_CrossExchange(ItemChangerAsset, ExchangeItemSlot.ItemID, CE_ItemSlot, ResultItem.ItemID)` (ubergraph 0xf73).

- The costume given is dragged from the inventory (`GameSlotDragDrop`, source type 0). It must be of `Kind` 252 and not `Countable`. `CE_ItemSlot` is its slot as a byte.
- `getMainIDToCrossExchangeItemModuleAsset` finds the group of the item; `loadCrossableItems` lists the group's items that differ from it and have `Race` 0 or `Race - 10` equal to the character's race.
- The list shows every candidate with the **duration, runes, rental time, expiration and flag of the costume given**, which is what K193 (3) rules for the server.
- `ProcessCostText` shows `ExchangePrice` of the group.

`OnCrossExchangeResult` (`SocialSystemComponent_C`, ubergraph 0xdb68) knows these codes:

| Code | Text |
|---:|---|
| 0 | `Cross Exchange process was successful.`, and the window is shown again (it reads the inventory anew, so the inventory records must come first) |
| 1 | `Please wait {delaysec} seconds. You can't use Cross Exchange quickly.`; the seconds come in `MainItemID` |
| 4 | `You can't use Cross Exchange. (Character is busy)` |
| 5 | `You can't Exchange this Item. (Can't equipable item)` |
| 6 | `You can't Exchange this Item. (must be premium)` |
| 10 | `Not enough Gold!` |
| 11 | `Not enough Battle Point!` |
| 2, 3, 7, 8, 9, 12 | `Cross Exchange was unsuccessful {errcode}`: the causes are not named |

## Item change (the Item Combine window)

**What it does that the cross exchange does not:** it uses up two to five items of a recipe (`content.item_change`, the client's `CHANGE_ITEM`), it may fail, and it costs no gold. The cross exchange swaps one costume for another, always succeeds and costs gold. The two share neither table nor request.

`ServerChangeItem_v2(Index, ConbineIndex, ChangeItemBonusArray Index, ChangeItemIsBonus(ids))` (ubergraph 0x19b1):

- `ItemSlotList`: the inventory slot of every item laid, in order. **Its element is an `i32`**: the registered parameter (inner at 0x149DD9C10) has the generator flag 3 (`Int`), as `ChangerIndex` (0x149DD9F18). The slot arrays of the upgrades have flag 0 (`Byte`). This corrects `re-upgrade.md`.
- `ChangerIndex`: the recipe. `ChangeItemFinder` (0x1455BD890) returns the key of the first recipe that contains every laid item; `ChangeItemSuccess` (0x1455BDDB0) then asks for the same number of items.
- `BonusItemSlot`, `isBonus`: the position of a Lucky Charm (379258000, `ChangeItemIsBonus` 0x1455D29A0) among the items, or -1. **No recipe of the build names a Lucky Charm and `BonusRate` is 0 in all 2,681 rows**, so a request the window lets through never has one.
- The window empties itself after sending. **No record answers the request** in the client: the player sees the new inventory.

`ServerChangeItem(Index, isBonus)`, the first version, has no sender in the Blueprints and names no slot. It is not served.

## Recovery

`Server_RecoverItem` is sent by one test button of a GM page, with fixed values. Its third parameter is the data asset, an object reference (exec thunk 0x145567510), not a serial. No record answers it. The server serves it to a full GM only, as the other requests of that page.

## Awake level: not coded

| Known | Evidence |
|---|---|
| `Client_CanAwakeLevelcHange(MaxAwakeLevel)` opens the window when the value is above 0; the window shows `{level} / {MaxAwakeLevel}` and enables the button while the level is below it | `MMOPlayerController_C` 0x12f82, `WBP_AwakeningLevel` 0x1197 to 0x153a |
| The shown costs and bonuses are the row of the next level (`RequiredItemList`, `BonusData`, the class list), only when it is active (levels 1 to 10) | 0x1544 to 0x15f1 |
| Levels 1 to 10 ask for Coin, Action Points and Skill Books (389044000) and **one "Level Up" (900010000)** | `DT_PlayerAwakening` |

**Missing**, so it stays `none` (R-PROTO-1):

1. ~~What the requirement "Level Up" 900010000 ×1 asks for.~~ **RESOLVED (B6):** 900010000 is a sentinel, not a bag item — it is the client face of `NeedMaxXP` (the XP bar must be full), rendered as the experience bar, not an item slot.
2. Whether the experience is taken, kept or set to 0 by the change, and whether the maximum of the old or of the new level counts. **Partially (B6):** the client requires full XP at `MainCharacterLevel` and does not itself alter XP/level; the after-effect is server-side in `Server_UpgradeAwakeLevel` @0x1455539C0 (still flagged).
3. ~~What `MaxAwakeLevel` is.~~ **RESOLVED (B6):** a byte the server sends via `Client_CanAwakeLevelcHange(MaxAwakeLevel)`; = the highest active awake level (max of `content.awake_level`, observed 10). Current = replicated `m_bAwakeLevel`.
4. Which records answer a change and a refusal (`ChangePlayerLvlClinet` carries an awake level; no refusal was found).

One official awake change, or the refusal of one, answers all four. Tracked as G-P4-70 (`docs/phase-1/gap-list.md`).

## RE peer, part B (2026-12-21)

Static kismet of the cooked widgets (`C:\riseonlinepoc\zendecoded\Content\MMO`). No PII, no official server address, no PAK key. Offsets are `mem 0x…` in-memory script offsets.

### B5 (A7 static side) — Awakening Level window: requirement, send, answers

Window = `Blueprints/UserInterface/AwakeningLevel/WBP_AwakeningLevel` (an aggregate "god widget"; the awakening-specific logic is below). Children: `WBP_AwakeningList` (the level/bonus table), `WBP_AwakeningBonusText`. Data table `DT_PlayerAwakening` + icons `DT_AwakeLevelIcons`.

**What it sends (verified):** the confirm button `BConfirmButton` (bound-event → ubergraph m0016a7) does `GetPlayerController → Cast<PlayerControllerNative> → Server_UpgradeAwakeLevel()` (ubergraph m00170c) — a **no-argument server RPC**. There is **no client-side requirement gate on the send**: pressing Confirm always fires `Server_UpgradeAwakeLevel()`; the level/item/XP checks are **server-authoritative**. (A confirm `DialogshowDialog` may precede on some paths.)

**Each answer (bound events → ubergraph entry):**
- `BConfirmButton` (5799 = 0x16A7) → `Server_UpgradeAwakeLevel()`.
- `BCancel` (5716) and `ButtonCloseStyle` (5794) → close the window.
- `BBack` (6939) → back / previous panel.
- `BLTable` (6855) → the awakening level/bonus table (`WBP_AwakeningList`).

**Which requirement it hides (verified):** the refresh `InitAwakeLevelData(MaxAwawkeningLevel)` reads `GetCharacterAwakeLevelData` → `Awk Level Output` (struct `CharacterAwakeLevel`: `AwakeCharacterLevel`, `MainCharacterLevel`, `NeedMaxXP`, `IsActive`, `IsResetQuest`, `RequiredItemList`, `BonusData`, and per-class `WarriorBonusData`/`RogueBonusData`/`MageBonusData`/`PriestBonusData`). The gate is **`Less_ByteByte(MMO_Native_Player.m_bAwakeLevel, MaxAwawkeningLevel)`** (mem 0x1495):
- While **current awake level `m_bAwakeLevel` < max** → the upgrade requirements/confirm are shown.
- At **`m_bAwakeLevel >= MaxAwakeningLevel`** → the awaken action/requirement block is **hidden** (nothing left to awaken; the `SetVisibility` toggles around the confirm at mem 0x1643/0x168c).
- The progress label is **`"Awakening Level : {currAwakeLevel} / {maxAwakeLevel}"`** (`currAwakeLevel = m_bAwakeLevel`, `maxAwakeLevel = MaxAwawkeningLevel`).

**Required items:** from `awkLevelOutput.RequiredItemList`; the window special-cases **`ItemNum == 900010000`** (the "Level Up" item from the queue/A7) as the awakening requirement item (mem 0x5c3), the others listed generically. Bonuses are shown per the character's class via the `WarriorBonusData`/`RogueBonusData`/`MageBonusData`/`PriestBonusData` switch.

**Server rule (from this read):** accept a no-arg `Server_UpgradeAwakeLevel` (PlayerControllerNative RPC); validate server-side that `m_bAwakeLevel < MaxAwakeLevel`, the `RequiredItemList` (incl. item 900010000) is satisfied and `NeedMaxXP` is met, then raise `m_bAwakeLevel` and push the new awake data. The client shows `curr/max` and hides the upgrade when at max.

### B6 (T26 item 3) — MaxAwakeLevel, item 900010000, and level/XP on awake (resolves "not coded" #1 and #3)

Native map (`data/ufunction-native-map.json`): `MMO_Native_Player.GetPlayerAwakeLevelBP` @0x145530BE0, `PlayerControllerNative.Client_CanAwakeLevelcHange` @0x145512810 (s2c, opens the window), `PlayerControllerNative.Server_UpgradeAwakeLevel` @0x1455539C0 (c2s), `PlayerControllerNative.Server_CanAwakeLevelChange` @0x145566DD0, `PlayerNamePlate.GetPlayerAwakeLevelIndex`/`SetAwakeLevelIconImage`/`SetIsShowAwakeLevelIcon`, DB `SqlLiteBlueprintFunctionLibrary.GetCharacterAwakeLevelData` @0x1455D9D50 / `SetCharacterAwakeLevelInfo` @0x1455EECB0.

**MaxAwakeLevel is a value, not a row count the client computes (resolves #3).** It is a **byte the server sends** to the client in `Client_CanAwakeLevelcHange(MaxAwakeLevel)` and the widget stores/forwards it as `MaxAwawkeningLevel` (byte) through `AwakeningInitLevelData`/`InitAwakeLevelData`. The client never counts the table — it trusts the sent byte. Server-side that byte is the **highest active awake level** (the max of `content.awake_level` where active; observed 10). The **current** awake level is `MMO_Native_Player.m_bAwakeLevel` (byte, server-owned; read by `GetPlayerAwakeLevelBP`, shown on the nameplate icon). Gate: `Less_ByteByte(m_bAwakeLevel, MaxAwawkeningLevel)`; the next level's row is `GetCharacterAwakeLevelData(m_bAwakeLevel + 1)`.

**Item 900010000 "Level Up" is a requirement sentinel, not a consumable (resolves #1).** In the `RequiredItemList` loop the widget explicitly tests `ItemNum == 900010000` (mem 0x5c3) and branches it **away from** the normal item path: real required items go through `InitItemInventory(ItemNum, …)` (rendered as an inventory item with icon + owned count), but the 900010000 entry does **not** — it is not treated as an inventory item to own/consume. Instead the window renders the **experience bar** for it (`PlayerExperienceWidgetData` → `ExpProgressBar.SetPercent` + the full/percent XP text, mem 0x17a4…0x18d1). So **900010000 means "the character must be at full XP"** — i.e. it is the client-side face of the row's `NeedMaxXP` flag (and the `MainCharacterLevel` it must be at), *not* an item in the bag. (This is why "the window hides exactly this entry" in the old note: it is shown as the XP bar, not as an item slot.)

**Level and experience on an awake (resolves #2 as far as the client shows).** The next-level row `CharacterAwakeLevel` carries `MainCharacterLevel` (the character level the awake is tied to), `NeedMaxXP` (must be at full XP — surfaced as the 900010000/XP-bar requirement), and `IsResetQuest` (whether the awake resets quests). The client's only precondition display is "be at `MainCharacterLevel` with full XP"; it sends the no-arg `Server_UpgradeAwakeLevel` and the server performs the change. **Whether XP is consumed/zeroed and whether the main level is set back on awake is server-side** — the client neither zeroes XP nor changes the main level itself; it only raises the displayed `m_bAwakeLevel` when the server pushes it. `IsResetQuest` indicates a quest reset accompanies the awake when set.

**B6a — `Server_UpgradeAwakeLevel` is a stub (2026-12-21 Ghidra).** The map address **0x1455539C0 is a UFunction exec-thunk** (31 bytes: advances the FFrame `param_2+0x20`, then tail-calls the controller's virtual at **`vtable+0xFF8`**) — i.e. **a stub, exactly like the anvil's executor**, not the real body. The real `_Implementation` (the server-side checks, the XP/main-level after-effect, and the `IsResetQuest` handling) is the virtual at `PlayerControllerNative`-vtable+0xFF8. **Flag:** resolving it needs the `PlayerControllerNative` C++ vtable base (the pawn vtable `0x149E99BE0` is known and let me resolve the pawn-side `OnRep_SocketRepID`, but the controller vtable base is not yet pinned); with it, `*(ctrl_vtable+0xFF8)` decompiles the awake impl. Next pass. So: the client side is fully RE'd (no-arg send, full-XP/level gate, the three tables); the XP/level reset semantics remain server-side in that virtual.

**Map to the three imported tables (peer's ask):**
| Client (`CharacterAwakeLevel` / `GetCharacterAwakeLevelData`) | Imported table |
|---|---|
| core per-level fields `AwakeCharacterLevel`, `MainCharacterLevel`, `NeedMaxXP`, `IsActive`, `IsResetQuest`; `MaxAwakeLevel` = max active level | `content.awake_level` (`docs/data/tables/awake_level.md`) |
| `BonusData` + per-class `WarriorBonusData`/`RogueBonusData`/`MageBonusData`/`PriestBonusData` | `content.awake_level_bonus` |
| `RequiredItemList` — real items **plus** the 900010000 "Level Up"/max-XP sentinel row | `content.awake_level_required_item` (the 900010000 row encodes the `NeedMaxXP` requirement, not a bag item) |

So the three tables fully back the window; the only non-table facts are server-authoritative: the XP/level after-effect of `Server_UpgradeAwakeLevel` and whether `MaxAwakeLevel` is ever force-capped below the table max (`level.ForcedMaxAwakeLevel` client var exists but the window uses the server-sent byte).

**A7 — LIVE READ (2026-12-21, local server, read-only).** Read `DT_PlayerAwakening` (`0x7FEC3DEC9EE0`) and the live pawn.

- **The table has 30 rows** — `Awake_I` … `Awake_XXX`, `DescriptionText` = "Awake Level 1" … "Awake Level 30". Row struct = `CharacterAwakeLevelDT{ StrProperty DescriptionText@8, StructProperty CharacterAwakeData@24 (`CharacterAwakeLevel`, 120 B) }`, stride 24.
- **`CharacterAwakeData` (120 B) decoded:** `+0 int AwakeCharacterLevel` (= 1…30, the row index), `+4 int MainCharacterLevel` (**= 0x55 = 85 for every row** → awakening is tied to character level 85), `+8 int64 NeedMaxXP` (an XP **threshold value**, not a bool: ~8.92e9 at level 1 and rising monotonically to level 30 — so the static "NeedMaxXP flag" is really the required accumulated XP amount), `+16 int IsActive`, `+20 int IsResetQuest`, then **six `TArray`s** = `RequiredItemList`, `BonusData`, `WarriorBonusData`, `RogueBonusData`, `MageBonusData`, `PriestBonusData`.
- **`MaxAwakeLevel = 10` CONFIRMED from the data (resolves #3 live):** exactly rows **Awake_I…Awake_X have `IsActive=1`** with populated bonus arrays; **Awake_XI…Awake_XXX have `IsActive=0`** and only the first array populated (header + a single 6-entry array, the rest empty) — they are defined-but-inactive placeholders. The server-sent `MaxAwakeLevel` byte = the highest active level = **10**, matching the static B6 inference.
- **`MaxAwakeLevel` is not a reflected UPROPERTY** — a `read_search_properties` for `MaxAwakeLevel` across 311k live objects returned **0 hits**, confirming B6: it is a native/server-pushed byte (via `Client_CanAwakeLevelcHange`), never a replicated field the client could read from reflection.
- **Pawn state:** `m_bAwakeLevel` @+4178 (0x1052) = **0** (the test character is not awakened), so `Less_ByteByte(0, 10)` → the window would show levels 1→10 as upgradeable.
- **Item 900010000:** consistent with the sentinel finding — it is referenced inside the rows' `RequiredItemList` arrays (not decoded to item-ids here) and is not a standalone bag item; the inner `RequiredItemList` item-ids per level remain an optional deeper decode (read each row's `+24` array).

Remaining A7 open: the real body of `Server_UpgradeAwakeLevel` (controller-vtable+0xFF8) still needs the `PlayerControllerNative` vtable base (B6a flag).
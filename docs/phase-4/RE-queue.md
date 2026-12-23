# Phase 4 RE queue (prepared ahead of the tasks)

The user asked for every RE need of Phase 4 to be collected up front and handed to the RE peer in one batch, so
that each task starts with its answers ready (2026-12-19). Items are in task order. The peer works top to
bottom, commits each answer to the doc named in "Goes to", and marks the item answered here (commit hash).

The answered batches so far are in `docs/phase-4/RE.md` (P4-RE-1..21), `re-ground-height.md`, `re-skill-points.md`,
`re-bags.md`, `re-player-trade.md`, `re-upgrade.md` and `re-mount-pet.md`. The Phase 3 list `docs/phase-3/RE.md`
(RE-1..24) stays authoritative for its ids; the ones Phase 4 needs are listed again below with their id.

Modes: **static** (Ghidra and cooked assets), **kismet** (the cooked Blueprint bytecode), **live** (the dumper on the
local client connected to our server), **capture** (an official capture by the user, T18; listed only so the peer
can say if RE can replace it).

## T4b — ground height

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q4-1 | How a monster spawned 1.5 to 13.7 m above the ground (21 Dorion spawners: `Ent`, `Wraith`, `Kabold14`, `bossPoint_C`) reaches the ground: the Z the official server sends in s2c 0x05 for them, whether the client or a spawner BP drops or snaps them, and the rule to implement (already asked) | capture + static + kismet + live | `re-ground-height.md` |
| Q4-2 | What s2c 0x05 selector 100 (monster placement, G-P3-23) carries and when the official server sends it | static + capture | `re-ground-height.md` |
| Q4-3 | Whether NPC movement records (UDP replicated movement or TCP) carry Z the client trusts, or the client re-floors moving NPCs (decides whether the server must send ground Z on every step) | static + live | `re-ground-height.md` |

## T7 — bags (the mapping is answered in `re-bags.md`)

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q7-1 | The reply and error records of each `ServerBagProcess` operation (0..4): which s2c answers, which refusal texts, the slot info sent back | static + kismet | `re-bags.md` |
| Q7-2 | Equipping and unequipping a bag itself (which equipment slot, what happens to the bag's 25 slots when it is removed with items inside) | static + kismet + live | `re-bags.md` |
| Q7-3 | Item use from a bag slot (RE-8): confirm it rides c2s 0x19 `CastItemMagic` and how the bag slot is addressed in that record | static | `re-bags.md` |

## T8 — bank (answered in `re-bank.md`; Q8-3 is open)

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q8-1 | The bank's open request (talking to the banker) and the s2c that fills the bank window (`UpdateInventoryBanka` ordering, the gold string format) | static + kismet | `RE.md` |
| Q8-2 | Split and merge in the bank (the user's rule: only in the bank): which record and fields carry the amount, and the client's checks | static + kismet | `RE.md` |
| Q8-3 | Whether the bank is per account or per character on the official server, and what a second character of the account sees while the first has the bank open | static + capture | `RE.md` |

## T9 — item-core gaps

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q9-1 | G-P3-29: who sets item flag 18 (`ITEM_FLAG_WAITINGPROCESS`) in the client and from which record | static | `RE.md` |
| Q9-2 | G-P3-124: does any client request drop or destroy an item to the ground (the destroy confirmation was client-side) | static + kismet | `RE.md` |

## T10 — player trade (shapes and enums answered)

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q10-1 | The order of the trade records from request to the final item handover, as far as the client's handlers dictate it (which record the client waits for before it enables each button) | kismet + static | `re-player-trade.md` |
| Q10-2 | The rank rule behind `Self/TargetVerifyRank` (refuse or warn) and the trade distance check | static + kismet | `re-player-trade.md` |
| Q10-3 | The gold field limits (i64 gold, the carry cap, the client's checks on the gold window) | static | `re-player-trade.md` |

## T11 — upgrade

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q11-1 | `ServerUprageItemBp.Type`: the anvil window sends 1 on upgrade and 2 on preview, against the `EUpgradeType` labels; settle with a live `read_function_props` | live | `re-upgrade.md` |
| Q11-2 | Where the upgrade rate and cost tables live (`ItemUpgradeTable`, `getItemUpgradeRate`, `CostPrice`): their data tables and formulas, so the server rolls against the same rows | static + live (data table read) | `re-upgrade.md` |
| Q11-3 | The fail outcome: which items are destroyed, downgraded or kept, the recipe fail item, and the protection item's effect (the client only receives the result, so name every client-visible field and what the client shows) | static + kismet | `re-upgrade.md` |
| Q11-4 | Jewelry and rewindable upgrades, awake (`Server_CanAwakeLevelChange`, `Server_UpgradeAwakeLevel`): the data rows, costs and limits | static + live | `re-upgrade.md` |
| Q11-5 | The upgrade-adjacent rows the plan gives to T11: recovery, cross exchange, item change (`ServerChangeItem`, `_v2`), their records and data | static + kismet | `re-upgrade.md` |

## T12 — set bonuses, runes, gear score

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q12-1 | The set applier `0x14577A550`: the set data table, how pieces are counted, what each bonus adds to the stat recalc | static + live | `re-sets-runes.md` (new) |
| Q12-2 | The rune lines `0x1457BD490`: the rune slot fields of `item_instance` (rune1..4 type, value, limited slot, flag, expiry) and how they enter the recalc | static | `re-sets-runes.md` |
| Q12-3 | The gear score formula and where the client shows it | static | `re-sets-runes.md` |
| Q12-4 | The title sources of the recalc and the low-HP set-item triggers (G-P3-130: `m_IncreaseHPRegenValue`, the two set-item skills, the "under N %" checks) | static | `re-sets-runes.md` |

## T13 — mounts and pets

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q13-1 | Which record a dismount sends (c2s 0x33 is dead in this build): a live hook on the thunk `0x14555E8E0`, or the record the mount UI really calls | live + static | `re-mount-pet.md` |
| Q13-2 | The `MAGIC_TYPE18` mount and pet summon actions: action ids, what the server must send (type-18 0x03 spawn, `OnSpawnMountActor`/`OnSpawnPetActor`), mount expiry and the dismount triggers (damage, zone change) | static + kismet | `re-mount-pet.md` |
| Q13-3 | Pets: `CharacterAnimals` field offsets (live `read_class`), `ServerPlayerAnimalExchange`, what a pet does (loot, buffs) | live + static | `re-mount-pet.md` |
| Q13-4 | The type-6 transform (G-P3-18): any row or record that drives it | static | `re-mount-pet.md` |

## T14 — premium

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q14-1 | `PREMIUM_MAININFO` layout (live `read_class`) and the record that sends the premium state at login | live + static | `re-premium.md` (new) |
| Q14-2 | The premium modifiers per `EPremiumType` (experience, drop, sell price, repair, clan premium) and where their values live (data table or compiled) | static + live | `re-premium.md` |

## T21b — skill and stat points (most answered in `re-skill-points.md`)

| Id | Question | Mode | Goes to |
|---|---|---|---|
| Q21-1 | The skill reset cost `FUN_1457caa90` and the stat reset cost `FUN_1457cae90`: their formulas and the free-reset condition | static | `re-skill-points.md` |
| Q21-2 | Item `0x304DE268` (the reset payment item): its name and how many a reset consumes | static + data | `re-skill-points.md` |
| Q21-3 | The `AllSkillPointChangeClinet.succes` codes (likely as the stat reset's 0/2/4/5) and the reply to `AllSkillPointPreset` | static | `re-skill-points.md` |

## T23 — combat-side waiting rows (Phase 3 ids)

| Id | Question | Mode | Goes to |
|---|---|---|---|
| G-P3-14 | The movement component's speed factor `+0x101c` with one known speed buff (combine rule) | live | `docs/phase-4/re-combat.md` (new) |
| G-P3-17 / RE (none) | The callers of `SetFrezePlayer` `0x1456B5F90` | static | `re-combat.md` |
| RE-9 (G-P3-45) | What sets `RemoteViewPitch16`, `IsNpcSleep`, `RemoteRole`/`Role`, `ReplicatedMovementMode` on a monster channel | static | `re-combat.md` |
| RE-3 (G-P3-66) | Equip slot residue: which tool kind takes which `CRAFTITEM_*` 24..30, `getCraftingEquipmentReqCharacterLevel`, costume slots | static + live | `re-combat.md` |
| RE-12 (G-P3-67) | `ComputeMaxHP`/`ComputeMaxMP` float width and order; the `m_bAuthority` HP cap | static | `re-combat.md` |
| RE-13 (G-P3-93) | The same-victim kill-limit text's send | static | `re-combat.md` |
| RE-14 (G-P3-112) | Type-4 buff types 10, 11, 16 | static + kismet | `re-combat.md` |
| RE-15 (G-P3-113) | A speed buff and a slow together; `Meditate`'s `Speed` | kismet | `re-combat.md` |
| RE-16 (G-P3-129) | The stand-up record (`MyCharacter` ubergraph offset 4577) | kismet | `re-combat.md` |
| RE-17 (G-P3-134) | The revive scroll carrier (live trace of `RecoveryIsInitItemRecovery`), observers' 0x03/0x09 on an in-place revive | live | `re-combat.md` |
| RE-19 (G-P3-145) | The `montage_type` and index of a ranged monster swing | static | `re-combat.md` |
| RE-20 (G-P3-146) | `MagicSendType` per skill: where the column lives, so it can be imported | static + data | `re-combat.md` |
| RE-21 (G-P3-111) | Where the attack buff's percent enters the damage | static | `re-combat.md` |
| RE-22 (G-P3-132) | The stealth carrier: s2c 0x84 sub 5 values or the `OnInitializeStealth` relay | static + kismet | `re-combat.md` |
| RE-23 (G-P3-87) | The meaning of the s2c 0x16 actor value pair | static + kismet | `re-combat.md` |
| RE-24 | The 0x30 refused-move reply | static + kismet | `re-combat.md` |

## Not for the peer (user captures, T18)

Upgrade success, fail and destroy sequences; a trade between two characters; bag and bank moves; a mount ride and
dismount; a premium account's experience and drop; the skill tree (free points, spending, both resets). The peer
says for each item above if its answer already makes the capture unnecessary.

## Answered — mapping (2026-12-19, RE peer)
Option (b): each item mapped to the doc + commit that already answers it; partials and live-gated noted.

**T4b:** Q4-1, Q4-2, Q4-3 — **answered in `re-ground-height.md`** (this branch): spawner `BP_SpawnerSlot_C` traces to the surface (navmesh reachable point + LineTrace→ImpactPoint Z), not the slot Z; official = UE dedicated server; client NPCs are simulated proxies that run `FindFloor` only while moving (idle holds the replicated Z → float). Rule: snap spawn Z to the nearest `.rozh` layer ≤ slot Z and send it in 0x05. Q4-2: 0x05 (selector 100) carries that floored `FVector` for the monster actor at spawn. **T18 ground capture not required.**

**T7 bags:** Q7-3 — **answered in `re-bags.md` (6e4459ad)**: bag-slot item use rides **c2s 0x19 `CastItemMagic`** (no dedicated opcode), slot addressed as (SourceBagTab, SourceSlotIndex). Q7-1/Q7-2 — **open** (reply/error texts per op, bag-equip-with-contents): need kismet; queued.

**T8 bank:** Q8-1 — **answered in `RE.md` (67062bfd)**: `UpdateInventoryBanka` = `{ItemsArray: TArray<InventorySlotInfo>, BankaGold: Str (decimal)}`; open gated by the banker NPC (type `+0xF04==0x1F`, ~1000 uu). Q8-2 — **answered (67062bfd)**: the bank impl merges stacks to 9999 and carries `Amount=param6`; split/merge happen inside `ServerBankaIslem`. Q8-3 (per-account vs per-char) — server/capture only.

**T10 trade:** Q10-3 — **answered in `re-player-trade.md` (8d4c4dee)** + `RE.md`: gold is **i64**, bank/gold cap **2,100,000,000**. Q10-2 — **partial** (`re-player-trade.md`/`RE.md`): VerifyRank = i32; the refuse-vs-warn rule is in the agree impl/BP (kismet). Q10-1 — open (button-enable ordering, kismet).

**T11 upgrade:** Q11-3 — **answered in `RE.md` (c0e3f2f2)**: the destroy/fail roll is **server-side** (official rolls vs the rate table); client-visible fields = `ClinetUprageItemSonuc{succes, itemslot, NewItemId, ScrollSlotArray, RuinSlot, ReTypeUpgrade}` + `ShowAnvilFx{Anvil, succes:u8}`. Q11-1/-2/-4/-5 — **partial/live** (enums + array inners in `RE.md 67062bfd`; rate tables + jewelry/awake data need a live data-table read).

**T21b:** Q21-3 — **answered in `re-skill-points.md` (547e0b32)**: `AllSkillPointChangeClinet.succes` mirrors the stat set {0 ok,2 cap,4 payment,5 disabled}. Q21-1/-2 — **partial (547e0b32)**: reset cost = `FUN_1457caa90` (skill)/`FUN_1457cae90` (stat), free-reset flag; payment item `0x304DE268` consumed ×1 (its display name needs the item table).

**T13 mount/pet:** Q13-2 — **partial in `re-mount-pet.md` (b9b662f1/da10bbfe)**: MAGIC_TYPE18 → 0x03 spawn + `OnSpawnMountActor`/`OnSpawnPetActor`; mount speed `DT_MountInfoDB.Speed`. Q13-1/-3/-4 — **live-gated** (dismount real record, `CharacterAnimals` offsets, type-6).

**T23 combat (mapped to Phase-3 docs):** RE-3 (G-P3-66 CRAFTITEM equip) → `docs/phase-3/task-e2e-a-shop-inventory-equip.md`. RE-21 (G-P3-111 attack-buff %) → `docs/phase-3/task-28-buffs.md`. RE-22 (G-P3-132 stealth) → `docs/phase-3/task-31-magic-types-6-18.md`. RE-19 (ranged montage) partially → `docs/phase-3/task-g-p3-70-montage.md` (basic-attack montage; ranged type byte still open). The rest of T23 — queued (fresh static/kismet/live).

### Remaining to RE (top-down, next): T7 Q7-1/Q7-2, T9, T10 Q10-1, T11 Q11-1/2/4/5, **T12 sets/runes (new re-sets-runes.md)**, T13 Q13-1/3/4, **T14 (new re-premium.md)**, T21 Q21-1/2, **T23 (new re-combat.md)**. Live-gated items (Q11-1 read_function_props, Q13-1/3, Q14-1 read_class, G-P3-14, RE-17) wait for the dumper to be injected in-world.

**T12 (partial):** Q12-1 set/item applier + Q12-2 rune applier — **answered in `re-sets-runes.md`** (`ApplyItemSetBonusToRecalc` @0x14577A550, set-bonus path = slotIndex 1000; `AddItemBonusByType` @0x1457BD490 type→offset map). Q12-3 gear score + Q12-4 low-HP/title + the set DataTable piece-count thresholds — open (gear-score static, set table needs a live/CUE4Parse data read).

**More static answers (2026-12-19):** Q7-1 + Q7-2 — **answered in `re-bags.md`** (ServerBagProcess_Impl @0x1457B52A0: ops/errors/reply `FUN_1454f0ca0`, InvToBag range tab*25 base 0, Opr3 = bag-expansion items 0x29B95xxx). Q12-3 — **answered in `re-sets-runes.md`** (gear score = itemRow[0xE0+type*4]+[0x60], sum via GetBestGearScoreInEquipments, runes via getRuneGearScore, OnRep_GearScore). Q21-1 + Q21-2 — **answered in `re-skill-points.md`** (cost (level*2.5)^3.2 gold ×1.6>59, free <45 or premium flag; item 0x304DE268 ×1, name server-side).

**T9 (2026-12-19):** Q9-1 + Q9-2 — **answered in `RE.md`**: flag 18 WAITINGPROCESS is server-set (client only displays it via slot bFlag writebacks); no client drop/destroy-to-ground RPC exists (removal = server RobItem*/ClearInventoryUser; destroy = client-confirm → server-immediate, no ground drop).

## Kismet batch (for the BP-disassembler agent, 2026-12-19)
Items that need cooked Blueprint bytecode (not native). Paths are under `C:\riseonlinepoc\pakunpack\Content\MMO`.

**Status (2026-12-19, disassembler agent):** 6 of 7 answered (1, 2, 3, 5, 6, 7); RE-14 (item 4) read, but no Blueprint consumes buff types 10/11/16, so it moves to a native Ghidra read or session A `#a8`. Open tails per item are listed in their target docs.

1. [x] **T10-Q10-1 — trade button-enable ordering.** **Answered in `re-player-trade.md`, section "T10-Q10-1" (kismet, 2026-12-19, a054855a):** one button per side, never disabled; `OnExchangeDecideClinetSend(Type 1)` checks the own button, `Type ≠ 1` the partner's; `OnReady*` unused for `TradeType` 0. Open: the partner `Type` value and the native decide wait (capture T18).
   - BP: `Blueprints/MMOPlayerCharacter.uasset` (+ `Blueprints/ModularPlayerCharacter.uasset`) — the Exchange events: `OnExchangeAgreeTradeClinetSend`, `OnClinetTradeItemSuccesOwner`, `OnClinetTradeItemSuccesTarget`, `OnTradeRecvGoldChangeSuccesClinet`, `OnReadyActivateClinetSend`, `OnReadyDecideClinetSend`, `OnExchangeDecideClinetSend`, `OnExchangeCancelClinetSend`, `ClinetTradeBaslatilmadi`.
   - Trade window widget is referenced as **`TradeUI`** (functions `TradeUIShowTrade`, `TradeUITradeItemAddSlot`, `TradeUITradeDecideUI`, `TradeUIInvtYenile`, `TradeUISlotDragOparation` — locate the widget asset under `Blueprints/UserInterface`).
   - **Read:** which `On*` event each UI button's `SetIsEnabled` waits on, i.e. the order request→agree→item/gold offer→ready(lock)→decide(confirm), and which event toggles the Lock and Confirm buttons.

2. [x] **T7-Q7-2 tail — bag unequip with items inside.** **Answered in `re-bags.md`, section "Q7-2 tail" (kismet + native, 2026-12-19, 7697772c):** `GetTabBagIndex`/`loadBagsItems` base 0 confirmed; bags = expansion items in equipment slots 19/20/23/36; the items stay in `BagsArray`, Opr 1 still takes them out, Opr 2 into an absent/expired bag is refused silently; `ServerBagProcess_Impl` has no Opr 4 branch and no BP sends it. Open: whether 0x29/0x00 refuses unequipping a non-empty bag, and the expiry sweep (Ghidra/capture).
   - BP: `Blueprints/Inventory/EquAndInventory.uasset`, `Blueprints/Inventory/Inventoryv2.uasset`, `Blueprints/UserInterface/UI_Kit/Widgets/Window/InventoryBags.uasset`.
   - **Read:** `GetTabBagIndex` (confirm base 0, already native-confirmed) and the un-equip-bag handler — where a removed bag's 25-slot tab contents go (moved to free inventory slots, or the unequip is blocked while non-empty). Look for `BagtoToInv`/`RobBagExpansionSlots` callers.

3. [x] **T23 RE-16 — stand-up record.** **Answered in `re-combat.md`, "Kismet batch" RE-16 (563f299a, 49e3fb1c):** stand-up = **c2s 0x18/0x03** (`SendPlayerChangeIdle(3)` from `ModularPlayerCharacter_C.IdleKalk`, wire `[0x18][3]` via 0x145668030); `MyCharacter` entry 4577 is an empty event.
   - BP: `Blueprints/MyCharacter.uasset`, **UberGraph offset 4577** (peer-given).
   - **Read:** the c2s record sent on stand-up (from sit) at that node + its params.

4. [ ] **T23 RE-14 — type-4 buff types 10, 11, 16.** **Kismet read done, stays open (`re-combat.md`, "Kismet batch" RE-14, 74167f55):** no Blueprint reads 10/11/16. The type-4 client path (`MMOCharacter_C.MultiCastType4Event` → `BUFF_TYPE_INSTANT_MAGIC`) handles only 20/21/23/43/171/215 plus the speed types, and carries no amount. Settle with a Ghidra read of the native server-side type-4 apply, or session A `#a8`.
   - BP: `Blueprints/MMOPlayerCharacter.uasset`/`ModularPlayerCharacter.uasset` — events `OnExecuteMagicTrigger`, `OnUpdateMagicTrigger`, `OnClearMagicTrigger` (the `MAGIC_TRIGGER` type-4 path).
   - **Read:** what buff types **10, 11, 16** apply (which stat/flag each sets; the native applier is `AddItemBonusByType`@0x1457BD490 — see `re-sets-runes.md` for the type→offset map; confirm which bonusType each buff maps to).

5. [x] **T23 RE-15 — speed buff + slow combine; Meditate.Speed.** **Answered in `re-combat.md`, "Kismet batch" RE-15 (da1e6630):** no fold. The last speed-type event assigns `+0x101c = Speed/100` (0 for 22 freeze / 47 stun), and the end of any speed type resets it to 1.0. Meditate (type 210, `Speed` 1) gives 0.01; the `Meditate` assets are `SkillQuest` data, with no Speed.
   - BP: `Quests/PlayerSkillQuest/LunaskarWarrior/Meditate.uasset` (+ `ProteanWarrior/Meditate.uasset`).
   - **Read:** the `Speed` value Meditate sets and how a speed buff and a slow combine on the movement speed-factor (native field `+0x101c`, see T23 G-P3-14 live item).

6. [x] **T23 RE-22 — stealth carrier.** **Answered in `re-combat.md`, "Kismet batch" RE-22 (02a5661c):** s2c 0x84/0x05 = `[actor][rep][u8 +0xEDC]` (writer `FUN_1457B2B00`, region broadcast). 0 = exit (sent by `RemoveStealth`), non-zero = enter; every BP test is `≠ 0` (via `OnStateChange(7)` → `SteahChange`). `OnInitializeStealth` 0/1 = icon, 2/3 = detection on/off (`DisableHiding`). The per-skill non-zero value stays guessed (capture).
   - BP: `Blueprints/ModularPlayerCharacter.uasset`/`MMOPlayerCharacter.uasset` — event `OnInitializeStealth` (+ `RemoveStealth`).
   - **Read:** the stealth-enter relay and which **s2c 0x84 sub-5** values drive enter/exit (native `RemoveStealth_body`@0x1457AC6F0 breaks it on damage/blink — confirm the sub-5 value set).

7. [x] **T23 RE-24 — 0x30 refused-move reply.** **Answered in `re-combat.md`, "Kismet batch" RE-24 (6ce6bc2d, ad2b1dde, 94953ff5):** the client does not move before the reply (c2s 0x30 via `MMO_ServerMoveInventoryStack_Impl`), so there is nothing to revert. `MoveItemFailed` ("Item couldn't move") is dead: no caller in BP or the exe. The refusal is either nothing or s2c 0x30/0x00 (bare refresh). Which one the official server sends is open (capture of a refused move).
   - BP: `Blueprints/Inventory/Inventoryv2.uasset`/`EquAndInventory.uasset` — the `MoveInventoryStack` / `MoveItemFailed` handler.
   - **Read:** which s2c the client treats as the refused-move revert (s2c 0x30/0x00 per R3-01, or `MoveItemFailed`) and its text.

**T11-Q11-5 + P4-RE-15 (2026-12-19):** **answered in `re-upgrade.md`** — ServerChangeItem_v2(TArray<u8> ItemSlotList,i32,i32,bool); Server_RecoverItem(i32,i32,u64 serial); **Server_ProtectItem(i32,i32,FString password) = password lock**; cross-exchange records + SQLite change-item tables. Remaining T11 live: Q11-1 (read_function_props Type), Q11-2/Q11-4 (data-table rates/jewelry/awake).

**T13-Q13-4 + T23 G-P3-17 (2026-12-19):** Q13-4 — **answered in `re-mount-pet.md`** (type-6 = Server_UpdateSkillType6@0x1455EDC90 → Client_UpdateSkillType6@0x1455D7E80 + OnTransformEvent). G-P3-17 — **answered in `re-combat.md`** (SetFrezePlayer(bFreeze,Duration:float,i32) via BP exec FrezePlayer, called from skill/stun BP). re-combat.md also maps RE-3/21/22/19 to phase-3 docs; remaining T23 statics (RE-12/9/13/23/20) + kismet + live listed there.

**T23 batch 2 + T12-Q12-4 (2026-12-19):** RE-13 (CollectionRace LastKillCounter same-enemy cap) + RE-20 (MagicSendType enum known, not a client-table column → server/live) — **in `re-combat.md`**. Q12-4 (m_IncreaseHPRegenValue/SuccessRate + set-skill arrays +0x13F8/+0x1408; threshold in set-skill trigger) — **in `re-sets-runes.md`**. Remaining static: RE-12 (ComputeMaxHP/MP), RE-9 (monster replication offsets), RE-23 (0x16 dispatch).

**T23 batch 3 (2026-12-19):** RE-12 — **answered in `re-combat.md`** (ComputeMaxHP/MP verified in phase-3; HP cap 16000/setting DAT_14beeb66c/670 gated by player+0x106c, override DAT_14c48dfec). RE-9 — **answered**: IsNpcSleep = Rise OnNpcSleep; RemoteViewPitch16/RemoteRole/ReplicatedMovementMode = stock UE AActor replication. **Only RE-23 (0x16 dispatch) remains static.** Kismet batch → disassembler agent; live batch (Q11-1/2/4, Q12 set table, Q13-1/3, T14, G-P3-14, RE-17) → dumper when in-world.

**RE-23 (2026-12-19):** **answered in `re-combat.md`** — s2c 0x16 = [op][u64 actorId][u8 flag][u32 skillId], an actor↔skill PvP state marker (skillId 0 = clear), decoded from the captured Death-Valley frames. **All T23 static items are now answered or routed (kismet/live).** Static pass of the whole RE-queue complete; only kismet-batch (disassembler agent) + live-batch (dumper, incl. T14 premium) remain.

**LIVE batch part 1 (2026-12-19, in-world):** Q14-1 — **answered in `re-premium.md`** (PREMIUM_MAININFO {Type u8 EPremiumType, ActiveServer u8, ExpirationDate DateTime}; PremiumInfoAll carrier). Q13-3 — **answered in `re-mount-pet.md`** (CharacterAnimals {ItemId,SkillId,Level,Type,UnixExprationTime,Flag}). Q11-1 — **answered in `re-upgrade.md`** (Type = raw u8, 1 upgrade/2 preview client convention). Q11-2 — upgrade rates are **SQLite-backed** (not UDataTable) → importer reads the SQLite ItemUpgrade rows. Q14-2 premium modifiers = SQLite/g_PREMIUM_ITEM_TSet (row dump flagged).

**LIVE batch part 2 (2026-12-19):** Q11-4 (jewelry/rewindable/awake) + Q12-1 tail (set thresholds) — **SQLite-backed** (SET_ITEM/SET_ITEMEXTRA + SQLite upgrade rows, already extracted) → importer reads the SQLite, not UDataTables (noted in `re-upgrade.md`/`re-sets-runes.md`). Q13-1 (dismount), RE-17 (revive trace), G-P3-14 (speed combine) — need a **hook/invoke or an active buff**, which read-only can't provide → routed to Kismet (Mount_Pets dismount, revive-scroll BP) / a user capture. **Live read-only batch complete**; these 3 are the only residuals and are not read-only-RE-able.

**LIVE batch part 3 (2026-12-19, in-world + speed buff):** G-P3-14 — **SOLVED in `re-combat.md`**: movement-component `+0x101c = SpeedPercend` (net float multiplier; +50% buff read 1.5), `+0x1018 = MaxPlayerWalkSpeed`=150; all speed modifiers aggregate into this one float. Only Q13-1 (dismount, needs the authorized write-hook) + RE-17 (not authorized, T18) remain.

**Q13-1 — SKIPPED by user (2026-12-19):** user declined the write/debugger-hook for now ("skip et şimdilik"). Dismount record stays routed to the **Mount_Pets Blueprint (Kismet batch)**; can be revisited with an authorized x64dbg breakpoint at 0x14555E8E0 next time. **LIVE read-only pass is COMPLETE** (all read-only items done: Q14-1, Q13-3, Q11-1/2/4, Q12-1-set, G-P3-14). Remaining = Kismet batch (incl. Mount_Pets dismount) + RE-17 (T18 capture, not authorized).

**RE-14 — RESOLVED static (2026-12-19):** decompiled `AddItemBonusByType`@0x1457BD490 — buff type 10→+0x1318, 11→+0x131c (i32 accumulators), 16→+0x14b4 (clamped-byte % stat); full bonusType→offset table in `re-combat.md`. Was the last open static item (kismet had routed it to a native read). **Static pass now fully exhausted — zero open static items.** Remaining = RE-17 (T18 capture) + any open kismet tails + optional live offset-naming.

**Task-4b verify (2026-12-19):** answered in `re-ground-height.md`. Column: POI Z is pre-floored (offset ~0, can't distinguish); decoded s2c 0x05 sub=3 = [handle u64][FVector f64][quat][scale]; decisive test routed to peer's capture pipeline on town NPCs 7111/7112/7114 (120 vs 90); structural lean = pawn_capsule_height (root/movement capsule); clean static → BP_NPC_Base_C (kismet). 0x05: official stream has only sub=3 placement, NO selector-100 observed. **(Superseded 2026-12-20, re-ground-height commits 819ac9b4: selector 100 IS on the wire — monster unstick/pet-teleport, 7 frames, not spawn; column settled = pawn_capsule_height, Gloomgongs 110/90 median 92.1 cm.)**

## T11a static answers (2026-12-20, static Ghidra + cooked assets)
Two questions from the upgrade-data review (peer T11a). Answered off the client binary (`RiseOnline-Win64-Shipping`, image base 0x140000000) + the cooked data assets. **Note:** per peer, `re-upgrade.md` is NOT edited here — it is being corrected on branch `phase-4/p4-t11` (RATE_INFO_UPGRADE = 0 rows in both dumps → anvil/accessory chances are NOT client-side, superseding the earlier Q11-2/Q11-4 "extracted" note; `DT_RewindableUpgradeTypes` is not empty). These T11a answers live here instead.

### Q-UP-1 — item protection (`WBP_ItemProtection`, `Server_ProtectItem`): cost + item?
**It is a password/binding lock — no gold fee and no consumed item.** `Server_ProtectItem` exec thunk @0x1455673C0 unpacks exactly **(i32 slot, i32, FString password)** and calls the impl at player-vtable `+0x11E0`. There is **no gold param and no item param** in the RPC. The reply `Client_ProtectionItemResult` @0x1455137D0 carries `OldItemFlag`→`NewItemFlag` (an `ItemFlag` toggle — the lock/binding bit). So the feature sets/clears a protection (password-lock) flag on the item in `slot`; it does not charge gold and does not need a separate protection item. This matches the imported client data having no fee. (Distinct from the anvil anti-destroy "protection item" scroll in Q11-3, which is a consumed item used during upgrade — that one IS an item; the `WBP_ItemProtection`/`Server_ProtectItem` password lock is not.)

### Q-UP-2 — `ItemChangerModule` (cross exchange) + `RecoverItemSystemModule` (recovery): premium / free weight / free slot, and unset-member defaults
Both are **native C++ `UObject` data-asset classes** under `/Script/RiseOnline` (not pure BP). The concrete `.uasset`s (`WBP_ItemChangeModule`, the `ItemChangeGroups/*` like `CloakExchange`/`WingExchange`, and `ItemRecoverModule/SoulBoundRecoverySystem`) are instances that override a few members and inherit the rest from the native CDO.

**Native CDO defaults (every member the instance leaves unset keeps these):**
- **`ItemChangerModule`** — UClass "ItemChangerModule", instance size **0x68**, native ctor `FUN_1454CA650` (vtable `&UNK_149e96c40`). Ctor sets: `+0x28` FString = **"Unknown Group"** (the group display name); `+0x38` i32 = **0**; `+0x3C` bool = **0**; `+0x40` (qword) = **0**; `+0x48` bool = **0**; `+0x50` (qword) = **0**; `+0x58` (qword) = **0**; `+0x60` bool = **0**.
- **`RecoverItemSystemModule`** — UClass "RecoverItemSystemModule", instance size **0x50**, native ctor `FUN_1454CB4F0` (vtable `&UNK_149e96ee0`). Ctor sets: `+0x28` FString = **"Unknown Group"**; `+0x38` bool = **0**; `+0x40` (qword) = **0**; `+0x48` (qword) = **0**.

**Premium / free weight / free slot:** the native ctors give **every numeric/bool member a 0/false default** (only the group-name FString is non-trivial). So **by default neither module requires premium, free weight, or a free slot** — any such requirement would have to be an opt-in flag set on a specific data-asset instance, not a class default. I could not, this pass, (a) put property **names** on the offsets above (needs the reflection property table / the peer's imported-asset property names — the class FName strings `ItemChangerModule`@0x149e9f858 / `RecoverItemSystemModule`@0x149e9f880 are reflection-only, no code xref), nor (b) read each instance's overridden values (the `data/raw/bps` JSON is a shallow index — e.g. it shows `SoulBoundRecoverySystem` overrides the group name to "SoulBound Recovery Items" but not the bool/int members; full per-instance values need a CUE4Parse read of the `.uexp`). **(a) is the peer's** (they have the member names in the imported assets and will map them to these offsets). The runtime free-slot/weight gate question is answered under Q-UP-3 below.

### Q-UP-3 — `Server_RecoverItem` (+0x11D8) and `ServerChangeItem_v2` (+0xF18): check order, refusals, costs, result item, free-slot/weight gate
**Both server `_Implementation`s are STUBS in the client build — there is no server-side logic to read.** Resolved the `MMO_Native_Player` C++ vtable (`&UNK_149e99be0`; verified: the vtable's `+0x250` slot = `UObject::ProcessEvent` `0x1427DFDE0`, used by the generated RPC send-wrappers) and read the `_Implementation` slots:
- **`ServerChangeItem_v2` `_Implementation` (vtable `+0xF18`, cleanly in-range of the 0x10a0-long primary vtable) = `0x1412B41B0`**, the shared **COMDAT-folded empty function** (`?apc_function@detail@asio@…` — the address many empty `{}` bodies fold to). So the cross-exchange / item-change server body is **not compiled into the client** — empty, exactly like the classic anvil `+0x1028` stub.
- **`Server_RecoverItem` `_Implementation` (vtable `+0x11D8`) = `0x145147710`** = a 3-instruction stub `CMP [this+0x1FC],2 / SETGE AL / RET` (returns a bool, ignores the `slot`/`i32`/`serial` args). No recovery logic, no cost, no item movement.

**Consequence:** the **check order, refusal records/codes, gold/item costs, where the result item goes, and what it keeps (expiry/runes/flag/count), plus any free-slot or weight gate are NOT determinable from the client** — that logic lives only in the real (separate) game server, which this client exe does not contain (unlike `ServerBagProcess_Impl`, which *is* compiled in). What the client *does* give: the RPC signatures (`ServerChangeItem_v2(TArray<u8> ItemSlotList,i32,i32,bool)`, `Server_RecoverItem(i32 slot,i32,u64 serial)`), the reply shapes (`Client_CrossExchangeResult.ResultCode` @0x1455D3BF0, `Client_ExchangeItemRunResult` @0x1455D4020), and the SQLite-backed recipe/data helpers already noted in `re-upgrade.md` (`SqlLiteBlueprintFunctionLibrary.ChangeItemFinder/ChangeItemIsBonus/ChangeItemSuccess/GetChangeItemData`, `LoadExchangeItemTable`, `getMainIDToCrossExchangeItemModuleAsset`; recovery keyed by item `serial`). **So the server rules must be designed server-side / from captures, not ported from the client.**

### Q-UP-4 — `Server_ProtectItem` (+0x11E0): password check, lock/unlock flag effect, client-side refusals
**The server `_Implementation` is also a stub.** The client-callable vtable entry is a real generated **send-wrapper** (`FindFunctionChecked(ServerProtectItem)` → `ProcessEvent` when remote; on authority it calls the `_Implementation` slot) — so the client *can* send the RPC — but that authority/`_Implementation` path resolves to **`Stub_ReturnTrue` `0x140F30870` (`return 1;`)**. So **how the password is checked, against what, and where it is stored are server-side only** (not in the client). From the reply shape, the lock's *effect* on success is an **`ItemFlag` toggle**: `Client_ProtectionItemResult` @0x1455137D0 carries `OldItemFlag`→`NewItemFlag`, i.e. locking sets a protection/binding bit in the item's flag and unlocking clears it (no gold, no consumed item — see Q-UP-1).
- **Which operations the client refuses on a locked item:** that is a **Blueprint/UI check** (the inventory/trade/sell/drop widgets testing the item's protection `ItemFlag` bit before allowing the action) — a kismet read not done this pass; routed. The native side only toggles the flag; the enforcement of "can't trade/drop/sell a locked item" is client BP + server authority, neither of which is a readable body here (BP = kismet; server = not in client).

**Net for T11b:** recover / cross-exchange / item-change / password-protect are **client-stubbed** — port their rules from the server design + the SQLite recipe tables + captures, not from the client exe. The client contributes only the RPC signatures, the reply/result-code shapes, and the protect = ItemFlag-lock semantics above.

### Q-UP-5 — client-widget refusals on a protected (locked) item (kismet, 2026-12-20)
Static kismet read of the cooked Blueprints via the `C:\rizeonline-private\kismet` disassembler. Key disassembly lines spot-verified directly (anvil gate, tooltip badge, equip confirm) and the cited FText keys confirmed present in the matching `.uexp`.

**CORRECTION to the Q-UP-4 guess:** the password-lock marker is **`ItemFlag >= 100`** (value **100** = plain protected; **112 / 113** = sealed+bound protected variants), **NOT** the reflection enum's `LOCKALL`=17. Proven by the item tooltip: `ItemToolTipPopup` ubergraph (d162c88) `GreaterEqual_ByteByte(self.Flag, 100)` → (d162d8e) `AddText("** Protected Item **")` key `3BD0515540D6843B0BF7BBB91D75817D`. The sequential reflection enum (0..30, `LOCKALL`=17) governs the **bind/seal** states only — values **12 `SOULBOUND` / 13 `SOULBOUNDLOCK`** are bind-on-equip/upgrade semantics — while the **password protection uses the 100-family** (100/112/113). (Flag is delivered to the client by `WBP_ItemProtection:ProtectionResult(ItemNum, ItemSlot, OldFlag, NewFlag)`; the client stores `NewFlag` and only **reads** it. So the earlier "ItemFlag toggle" in Q-UP-4 is right in kind; the locked **value is 100**, not a bit.)

**There is NO central client gate.** `CheckTradeBlock` is only a delegate-binding stub (`persist.K2Node_Event_CheckTradeBlock = CheckTradeBlock` in `WBP_ItemProtection:AnvilUprageUIShowAnvilUI`) with no flag→operation body; no `CheckTradeBlock`/`FlagControl`/`CanTrade` mapping function exists. Client-side lock enforcement is **sparse and per-operation**, and almost everything is left to the server.

| Operation | asset : function | ItemFlag test | refusal / message (verbatim) + FText key | verified |
|---|---|---|---|---|
| Inventory move (drag) | `.../ItemProtection/WBP_ItemProtection:GameSlotDragDrop`; `Inventory/Inventoryv2` | **none** (flag only passed through to `UpdateItem(...)`) | — server-enforced | subagent |
| Drop / garbage | `Inventory/ItemDeleteSlot` | **none** (no `ItemFlag` ref) | — server-enforced | subagent |
| Sell to NPC | `NPCSelling/NpcSellTablo:IsOkeyShopItem` | **none** on flag (defers to server `IsSellinSucces`) | only gold/weight/full logs | subagent |
| Player trade | `Inventory/EquAndInventory:TradeUISlotDragOparation` → ubergraph case 591; `ModularPlayerCharacter` OnExchange | **none found** (EquAndInventory has zero `ItemFlag` refs/texts) | — server-enforced | subagent (case 591 not byte-traced) |
| Player stall / Pazar | `SellingPazar/SellingPazar`, `SelfPazar` | **none** (flag passed through) | — server-enforced | subagent |
| Auction / offline store | `OfflineStore/OfflineStore`, `OfflineStore/AuctionHouse` | **none** | — server-enforced | subagent |
| Bank deposit | `UserInterface/Banka/BankaUI` | **none** (no `ItemFlag` ref) | — server-enforced | subagent |
| Mail / send | — not found — | — | no mail/post/cargo widget exists under `Blueprints` (likely no in-game mail, or server-only) | subagent |
| **Upgrade (anvil)** | `UserInterface/ItemUprage/AnvilUprageUI:PutItemSlot` (d039c0b) | **`ItemFlag == 100`** → reject from anvil slot | **"You cannot upgrade a locked item."** key `00A8F61E43696ED10F5110ADB560E426` (d039c72, red) | **verified directly** |
| **Upgrade (relic)** | `UserInterface/ItemUprage/RelicUpgradeUI:PutItemSlot` | **`ItemFlag == 100`** → reject | **"You cannot upgrade a locked item."** key `D6D77E4E45EBB59FA3BFBD8EFB77E4EB` | subagent |
| Dismantle | `Emre/ExchangeItem/WBP_DismantleItem` | **none** (flag passed through) | — server-enforced | subagent |
| **Equip** | `Inventory/Equipmentv2:IsCheckBound` (also `Inventoryv2:IsCheckBound`) | `ItemFlag == 12 OR 13 OR 112 OR 113` — **confirmation, not refusal**; skipped if `ItemRentalTime>0` | dialog Ok/Cancel: **"It will be binded to your character if you equip."** (d00258a) | **verified directly** |
| Use (right-click/consume) | `WBP_ItemProtection:GameSlotRightClick` → ubergraph case 8582 | **none** (no `>=100`/`==100` compare, no lock text) | — no client lock gate | subagent (Med-High) |

**Anvil own pre-checks** (`AnvilUprageUI`, mirrored in `RelicUpgradeUI`): (1) **lock gate** `ItemFlag == 100` → reject + "You cannot upgrade a locked item." (the only true client flag-refusal); (2) **bind-on-upgrade confirm** `ItemFlag == 13` (d02088a) → dialog **"It will be binded to your character if you upgrade it successfully."** key `61FC77664C13FC85E176A8A05558C2A2` (warning, not a block); (3) the general `Can Upgrade or Preview Item` precheck gates only on `bIsMacroDetected` (anti-macro) + `IsItemUprageItem` + slot/array counts — **no `ItemFlag` test** (no compares to 15/16/17/20).

**Cross-exchange pre-check** (`Emre/ItemChangerModule/WBP_ItemChangeModule`, `Emre/ExchangeItem/WBP_ExchangeItem`, `WBP_ItemProtection:CanExchangeItem`): **no `ItemFlag`/lock gate.** `CanExchangeItem` tests only `ItemID > 0`; the exchange widgets pass `ItemFlag` through to `UpdateItem(...)`.

**Takeaway for the server design:** the client only *displays* the lock (tooltip "Protected Item", `ItemFlag>=100`) and blocks exactly one action locally (loading a locked item into the anvil). **Every other lock refusal — move, drop, sell, trade, stall, auction, bank, dismantle, cross-exchange, use — must be enforced server-side**; the client will happily *send* those requests for a locked item. Equip is a client bind-on-equip *confirmation* for the soulbound family (12/13/112/113), not a lock refusal. (Residual: trade ubergraph case 591 not byte-traced, but its widget has no flag refs; mail widget not present in the client.)

### Q-UP-6 — which item results from refinement / restoration / accessory degrade / enchant (static, for T11b)
**There is NO original→result mapping table and NO result-item column.** Client DB (`sqlite_master_game_db.sql`): `ITEMBASE(Num, Ext, strName, strDesc, IconID, TextureID, Kind, Race, Slot, Class, strName/Desc/FilesYeni)` and `ITEMEXT_{class}(Num, ItemType, ItemClass, ItemSetID, GiveItem, ItemSetExtraID)` — no "next/upgrade/result item" column (`GiveItem` is unrelated: box-open/bind). `RATE_INFO_UPGRADE` holds only success *rates*, keyed by `(ItemType, ItemClass, ItemGrade, ItemSubGrade, ReqItem[scroll], ServerID)` — no result id. So the result Num is not stored as a direct map.

**Item identity is name + grade.** `ITEMBASE.strName` carries the grade `(+n)` and, for *regenerated* classes (5/35/38/41), the sub-grade `(+n.m)`. The client reads them with `getItemNameToGrade(itemTable, Num, &ItemSubGrade)` (verified in `AnvilUprageUI:"Can Upgrade or Preview Item"` d00750e and `"Update Item Upgrade Infos"` d04977c, feeding `getItemUpgradeRate(...)`). An upgrade's result = the item sharing the **same base name at the next grade / sub-grade** — which lands in a different `Num` range (refined/regenerated items are numbered separately, e.g. `110410047 → 1110810001`) and yields the "2–3 candidates by name" the peer saw; they disambiguate on **`ItemClass` (quality) + `Kind` + sub-grade** (the same tuple `RATE_INFO_UPGRADE` keys on). There is no offset and no table — it is the naming convention plus class/kind.

**The client never computes the result — the server sends it.** Per operation, by `EUpgradeType` (= `ReTypeUpgrade`): `EquipmentUpgrade`, `AccessoryUpgrade`, `RuinUpgrade`, `RewindibleUpgrade`, `UpgradeTypeMax`. The client receives the result id and just does `GetItemTable(resultId)` for the icon:
- **Refinement → `EquipmentUpgrade`**: s2c preview `ClinetUprageItemPreview` → `AnvilUprageUIUpragePreviewItem(NewItemID, Ruin, ReType)`; final `ClinetUprageItemSonuc{NewItemId, ...}`. The anvil preview icon = `GetItemTable(NewItemID)` where `NewItemID` came from the server, **not** computed locally.
- **Accessory degrade → `AccessoryUpgrade`**: s2c `Client_JewelryUpgradeResult(resultItemID, resultItemDuration)` → `OnJewelryUpgradeResult`. On failure/degrade the server sends the lower-grade `resultItemID`.
- **Restoration → `RewindibleUpgrade`**: s2c `Client_RewindableUpgradeResult(resultITemID)` → `OnRewindableUpgradeResult` (items of `EItemClassQuality::RewindableEquipment`; scroll `EGameUpgradeScrollType::RewindableClassScroll`).

**Enchant → `RuinUpgrade`.** "Ruin" is a transliteration of **"Rune"**. **(PARTLY SUPERSEDED by Q-UP-8, 2026-12-20 — the "NOT a new Num" claim below is not supported by the client; the anvil preview binds the enchant result's item identity to `GetItemTable(NewItemID)`, so enchant CAN change the `Num`. See Q-UP-8.)** `InventorySlotInfo` carries a `Ruin` field = `ItemRuinSlot` = **4 × `RuinSlotDetails{isSlotEmpty, isSlotOpen, SlotType, SlotValue, LimitedSlot, RuinFlag, RuinExpirationTime}`** (seen in `MMOPlayerCharacter` slot construction and carried through `UpdateItem(ItemID, Amount, Duration, RuinString, RentalTime, ExpirationTime, ItemFlag, ...)`). An **enchant scroll ("per stat", per `upgrade_rate.md`) writes `SlotType`/`SlotValue` into one of the 4 rune slots on the item instance — the item `Num` is unchanged.** (These 4 instance rune slots are the same rolled-bonus entries the native combat RE found at item-instance `+0x19/+0x1a/+0x1c/+0x20` per slot feeding `AddItemBonusByType` — see `re-sets-runes.md`.) So enchant persists as an instance field, unlike refinement/accessory/restoration which change the item `Num`.

**Scrolls** are kind 98, `Num` range `379016000..379270000` (33 scrolls: upgrade, enchant (per-stat), accessory, refinement, relic, arcstone, elite — `upgrade_rate.md` §2d). `379256000`/`379261000` are two of these; their exact names weren't resolvable from `pak_mmo_datatables.jsonl` this pass (ITEMBASE rows live in the RAM-dumped `ITEMBASE.strName`, not that jsonl), and the preview `NewItemID` for a given (item, scroll) is server-computed regardless. Refinement boosters: `379258000` Lucky Charm, `810420000` Guaranteed refinement scroll (`upgrade_rate.md` §2d).

**For T11b (server must implement the mapping; it is not in the client):**
- Refinement/accessory/restoration result `Num` = resolve by **name+grade**: from the input item's `strName` base + `ItemClass` + `Kind` + current `grade`/`subGrade` (via the `getItemNameToGrade` convention), pick the item with the same base name at grade `n+1` (Equipment), the paired jewelry `Num` (Accessory), or the restored `Num` (Rewindible). No lookup table exists — it is the naming convention + class/kind identity. Use `EUpgradeType` to choose the path; `RATE_INFO_UPGRADE` only decides success.
- Enchant: **do not change `Num`** — write the per-stat value into one of the item instance's 4 Rune/`Ruin` slots (`ItemRuinSlot.SlotN = {SlotType, SlotValue, LimitedSlot, RuinFlag, RuinExpirationTime, ...}`).
- (Bonus, relevant to Q-UP-3 cross-exchange: the cross-exchange **recipe + result items ARE in the client DB** after all — table `CHANGE_ITEM{RequiredID1..10/RequiredCount1..10, GiveItem1..10/GiveItemCount1..10, Rate, BonusRate, Status, RecoverItemNum/Count, ZoneID, Nation, LevelMin/Max}`. So cross-exchange results come from `CHANGE_ITEM.GiveItemN`, even though the `ServerChangeItem_v2` *handler* body was stubbed in the client.)

### Q-UP-7 — item protection kismet (`WBP_ItemProtection`): `RequiredItemID`, the cost line, lock/unlock paths, password, result codes (kismet, 2026-12-20)
Static kismet read of `Blueprints/UserInterface/Emre/ItemProtection/WBP_ItemProtection` (the keypad/OTP widget; disassembler at `C:\rizeonline-private\kismet`). All disassembly lines below read directly; all FText keys and labels confirmed in the `.uexp`.

**`RequiredItemID` = the protected item's OWN ItemID — not a separate fee/required item.** The only send is one line:
`ExecuteUbergraph d017835: AsMMOPlayer_Controller.Server_ProtectItem(CanExchangeItem_Index_1, CanExchangeItem_ItemID_1, self.passwordValue)`. `CanExchangeItem` (E83) returns `ItemID = self.ExchangeItemSlot.ItemID` and `Index = self.ExchangeItemSlot.Index` — i.e. the item sitting in the protection slot. So param 2 (named `RequiredItemID` in the client's RPC signature) is just the target item's own `Num`, identifying *which* item to lock; there is no second/consumed item. (Confirms Q-UP-1: no fee item, no gold param.)

**The "Protection Cost:" / "1.000.000" line is STATIC designer text — nobody fills it.** Both strings (`Protection Cost:`, `1.000.000`, plus window title `Item Protection`) exist only as design-time `Text` widgets in the `.uexp`; grep of the bytecode for `cost` / `1\.000\.000` / `Protection Cost` returns **zero** hits — no constant assignment, no table lookup, no s2c handler writes them. So the cost line is a **hardcoded cosmetic placeholder**; it is not a constant computed in BP, not from a table, not from an s2c record. Any real charge is server-side only (the RPC sends no gold — Q-UP-1).

**Lock and unlock share ONE path; the password (OTP) is required in both.** There is a single `Server_ProtectItem` RPC and a single combined confirm dialog — title `Protect / Unprotect Item` (key `2F73AE304CC94B9C224CAFB41A8990B1`), body `The item protect or unprotect. Will you continue?`. The server decides lock-vs-unlock from the item's current flag; the client always sends `self.passwordValue`. So there are **no separate lock/unlock RPCs or paths**, and the password is asked for both ways.

**Password field = an OTP.** The field label is `OTP Password :`; the value is built digit-by-digit by the `btnKey_0..9`/`btnKey_Del`/`btnKey_Clear` keypad (`InputPasswordPart`). Client-side **reuse guard**: before showing the confirm, if `passwordValue == LastpasswordValue` (the last-used OTP) → error **"OTP key can only be used once. Please wait until the new OTP key is generated."** (key `1E7975C94A568E2E329DF69B65D78BF9`). A failed slot/item check shows **"Item do not match!"** (key `9A15B2BE41B6E7025587D9B133B36AFB`).

**The reply handler distinguishes exactly TWO outcomes — by the flag changing, not a numeric code.** Reply `ItemProtectionProtectionResult(ItemNum, ItemSlot, OldFlag, NewFlag)` (E320) → `ProtectionResult(...)` (E482) → ubergraph `NotEqual_IntInt(OldFlag, NewFlag)` (d016f33):
- **`OldFlag != NewFlag`** → green log **"Protect item operation completed successfully."**, then `ResultItem.UpdateItem(... Conv_IntToByte(NewFlag) ...)` writes the new flag into the displayed slot, clears the slot + password field, and sets `LastpasswordValue = passwordValue` (arming the reuse guard).
- **`OldFlag == NewFlag`** → red log **"Protect item operation failed."**
There is **no result-code enum**: success is signalled purely by the server returning a `NewFlag` different from `OldFlag` (the 100-family protection value from Q-UP-5). `ResultCode`-style discrimination does not exist on this reply.

### Q-UP-8 — enchant result/preview: does the client read `NewItemId`, `Ruin`, or both? (kismet, 2026-12-20)
Static kismet read of `Blueprints/UserInterface/ItemUprage/AnvilUprageUI` (the real anvil widget; the aggregate `WBP_ItemProtection` forwarders are no-ops).

**The client reads/plumbs BOTH — there is no enchant-specific branch that reads only one.**
- **Preview** `UpragePreviewItem(NewItemID, Duration, Ruin, ReType)` (E679) → ubergraph 0x1522: `GetItemTable(NewItemID)`, then `SwitchString(ReType)` over `'0'`/`'1'`/`'2'` (= `EquipmentUpgrade`/`AccessoryUpgrade`/**`RuinUpgrade`**). `'1'` → `UprageItemSlot` path; `'0'`,`'2'`,default → `UprageItemPreview` path. **Both** branches call `UprageItem*.UpdateItem(NewItemID, 1, GetItemTable.Duration, Ruin, 0,0,0,0,{0|3})` and set `self.NewItemID = NewItemID` + `self.ItemRuin = Ruin`. So for `RuinUpgrade` (ReType 2 = enchant) the preview uses **`NewItemID` as the item identity (via `GetItemTable`) AND carries `Ruin`** as the rune string — it is **not** treated specially.
- **Result** `UpgradeResultCallback(NewItemNum, ResultCode, RuinDetails)` (E677) carries both `NewItemNum` and `RuinDetails`, but a whole-asset grep shows **neither field is read anywhere** — the callback only re-enables the Confirm/Preview buttons and runs `CheckScrollInfo`. The upgraded item is refreshed by reloading the authoritative inventory (`LoadInventoryPlayer`), so the client applies **neither** field locally on the final result; the item change is server-authoritative.

**Evidence that decides it (corrects Q-UP-6):** because the anvil preview binds the previewed item's identity to `GetItemTable(NewItemID)` **even on the `RuinUpgrade` branch**, a client enchant preview will render a *different item* whenever the server sends a different `NewItemID`. That is consistent with T11a's table observation (the enchant stats exist as separate item `Num`s — 22/24 pairs) and inconsistent with "enchant never changes the `Num`". So the deciding lean is that **enchant resolves via `NewItemId` (a new item `Num`)**, with `Ruin` carried alongside (the rune string preserved/updated) — **not** a pure rune-slot write with unchanged `Num` as Q-UP-6 stated. Caveat: the client cannot itself prove `NewItemID != inputNum` for enchant (that value is server-computed); it only proves the client *uses* `NewItemID` as the identity, which supports a `Num` change.

**Not to be conflated:** the separate `RuneUpgradeSystem`/`RuneDialog` (reply `RuneUpgradeSystemOnRecivePacket(Succes, ErrorCode, SuccesUpgrade)` — no item `Num`) is a **different feature** (physical rune-item socketing/leveling into the 4 instance rune slots), not the anvil enchant scroll. The `ItemRuinSlot`/`RuinSlotDetails` instance fields from Q-UP-6 are that system's; the per-stat *enchant scroll* (379222000, `RuinUpgrade`) rides the anvil `NewItemID` path above.

### Q-UP-9 — the OTP reuse guard lifecycle, password-field constraints, raw-text compare (kismet, 2026-12-20)
Static kismet read of `Blueprints/UserInterface/Emre/ItemProtection/WBP_ItemProtection`. Follow-up to Q-UP-7 because the server design chose ONE FIXED per-account lock password (not a one-time key). All lines read directly.

**1. `LastpasswordValue` lifecycle — and YES, the guard blocks the 2nd op with a fixed password.**
- **Written in exactly ONE place:** `self.LastpasswordValue = self.passwordValue` (ubergraph d01736b) — inside the **success** branch of the reply handler (`OldFlag != NewFlag`), i.e. *after* a successful protect/unprotect. **Not** at send, **not** on the fail reply, nowhere else.
- **Read in exactly ONE place:** the pre-confirm guard `EqualEqual_StrStr(self.passwordValue, self.LastpasswordValue)` (d01642a). If equal → error **"OTP key can only be used once. Please wait until the new OTP key is generated."** and the confirm dialog is **not** shown and `Server_ProtectItem` is **never** sent; if not equal → show the "Protect / Unprotect Item" dialog whose OK runs the send.
- **Never cleared/reset:** whole-asset grep finds only those 2 sites. `Show` (open) resets `passwordValue=''` and `txtPassword` but **does not** touch `LastpasswordValue`; `Hide` (close) only does `SetVisibility` (ubergraph 0xd93); `Construct` builds the keypad list and does not touch it.
- **Instance var, and the instance persists on close.** `LastpasswordValue` is a widget instance variable (`self.`). The widget is a **cached HUD widget** (`GetorCreateCachedWidget` under `ExampleLayout1.ItemProtectionOverlay`); `Hide()` only hides it — the instance is **not** destroyed. So `LastpasswordValue` **survives window close→reopen** for the whole session. It returns to its default (`''`) only when the widget instance is recreated — **relog / HUD (ExampleLayout1) rebuild / level reload**. No in-widget action clears it.
- **Consequence:** with a fixed password the guard **will** refuse the second and later ops. After the first successful lock/unlock, `LastpasswordValue` = the fixed password; the next time the user enters the **same** fixed password, `passwordValue == LastpasswordValue` → the OTP error fires and nothing is sent. Reopening the window does not help. Net: the client permits **exactly one** protect/unprotect per widget lifetime (≈ per login) for a fixed password; only a relog re-enables one more. This guard is **purely client-side** (the server never receives `LastpasswordValue`), so to support a fixed per-account password the client gate must be neutralized (client patch removing the `passwordValue==LastpasswordValue` check), or accept one-op-per-login, or keep an OTP model. *(Design decision — flagged, not decided here.)*

**2. What the password field accepts.**
- **On-screen numeric keypad only.** Input flows through `InputPasswordPart(pwPartition)` driven by `btnKey_0..9` + `btnKey_Del` + `btnKey_Clear`. `Show` calls `InitRandomizeButtons` = `Array_Shuffle(buttonList)` + relabel each button with its new index — the digit layout is **scrambled every open** (anti-screen-logging OTP pad). `txtPassword` is **display-only** (only ever `SetText` with a masked string, `{prefix as '*'}{last char}`); there is **no editable text box**, so the user cannot type free text.
- **Digits 0-9 only** (keypad). No letters/symbols possible.
- **Max length = 10:** a digit is appended only while `Len(passwordValue) < 10` (d01cc9a); at 10 further presses are ignored. `Del`=backspace one (`Left(pw, Len-1)`, internal code 100); `Clear`=`passwordValue=''` (code 101).
- **No trimming / no normalization:** the digit is appended raw via `Concat_StrStr(passwordValue, digit)`.
- **Empty is NOT explicitly refused:** there is no `Len>0` / non-empty check before send. (Only incidental: on a *fresh* widget both values are `''`, so pressing Protect with no digits hits the guard `'' == ''` → the OTP error; but after any prior success `LastpasswordValue` is non-empty, so an empty `passwordValue` would pass the guard and **be sent**. Do not rely on the client to block empty — the server must.)

**3. The compare is on raw text (and byte-exact).** `EqualEqual_StrStr(self.passwordValue, self.LastpasswordValue)` compares the raw stored strings, and `Server_ProtectItem(..., self.passwordValue)` sends that exact raw string — no trim, no case-fold, no normalization. `EqualEqual_StrStr` is the **case-sensitive** kismet string-equals (the case-insensitive variant `..StriStri` is used elsewhere in this widget, e.g. the ReType switch — so this compare is deliberately case-sensitive). Input is digits-only so case never arises, but the rule is: identical client text ⇒ identical wire value, and any client-visible difference ⇒ a different string to the server.

---

## Q-UP-10 — `AnvilUprageUI`: the upgrade RPC's `Type` argument (Preview vs Confirm), callers, auto-preview

Asset: `Content/MMO/Blueprints/UserInterface/ItemUprage/AnvilUprageUI` (`.uasset`/`.uexp`), decoded via the kismet disassembler. All offsets are `m<hex>` in-memory script offsets; ubergraph entrypoints that forwarders jump to are quoted in **decimal** as the client stores them.

**TL;DR — your notes are correct: the Blueprint sends `Type = 2` for a preview and `Type = 1` for the real upgrade, and nothing else. `2` is always the safe/non-committal value; `1` is the only value that commits.** The one subtlety is *where* the value comes from (a widget var with exactly two write sites) and a hardcoded `2` fallback. Item placement does **not** auto-send.

### The actual server RPC and its two call sites
The RPC your server sees as `ServerUprageItemBp` is, on the client, the interface call **`SendItemUprage(Type, Index, ScrollSlotArray, Anvil, PriceType, MaxValue, ValueUpgrade)`** on `ModularCharacterInterface_C` (cast from `MMO_Native_Player`). Whole-asset grep: **`SendItemUprage` has exactly two call sites, both inside the local helper `SendUpragePacket(Type /*byte*/, out Succes)`** (E585) — there is no other caller anywhere in the asset.

- `SendUpragePacket` m0x2a7 (**Branch A** — taken when the main `UprageItemSlot` is **not** empty):
  `SendItemUprage(Type, Conv_IntToByte(UprageItemSlot.Index), ScrollSlotArray, SeciliAnvil, PriceType, MaxValue, ValueUpgrade)` → **`Type` is forwarded verbatim** from the helper's parameter.
- `SendUpragePacket` m0x531 (**Branch B** — main slot empty, `PreviewUpgradeSlot.ItemID != 0`):
  `SendItemUprage(2, Conv_IntToByte(PreviewUpgradeSlot.Index), …)` → **hardcoded literal `2`** (preview), regardless of the parameter. (Both branches also require `GetSrollSlotArray` length > 0 and `IsUprageSlot(index)`, and disable `BConfirmButton`+`BPreview` before sending.)

So the only `Type` the server can receive is **the helper's parameter** (Branch A) or **literal `2`** (Branch B). The helper's parameter is always `self.UprageType` (see below).

### Where `Type` comes from: `self.UprageType` has exactly TWO write sites
Grep of the whole asset for writes to `UprageType`:
- `ExecuteUbergraph … m0x1132  self.UprageType = 2`
- `ExecuteUbergraph … m0x139e  self.UprageType = 1`

**There is no third assignment** — `UprageType` is only ever `1` or `2`. Every `SendUpragePacket(self.UprageType, …)` call (5 sites in the ubergraph: m0x718, m0x739, m0x117d, m0x13f7, m0x22dd) therefore carries whichever of those two was last set.

### Button → dialog → `Type`, end to end
**Preview → `Type = 2` (immediate, NO dialog):**
`BPreview.OnClicked` (bound event E102) → `ExecuteUbergraph_AnvilUprageUI(8183)` → calls `Can Upgrade or Preview Item` (E106, the gate). If the gate returns true → `goto 0x1132` → `self.UprageType = 2` → `SendUpragePacket(self.UprageType)` → `SendItemUprage(2, …)`. If the gate is false it jumps to a chat/error path and sends nothing. **No confirmation dialog on preview** — one click sends `Type 2`.

**Confirm/real upgrade → `Type = 1` (behind a confirmation dialog):**
The confirm/upgrade button is bound as **`hoveredButton2`** (E104; the widget's internal name for the Confirm button) → `ExecuteUbergraph_AnvilUprageUI(6383 = 0x18EF)`:
1. `UprageItemPreview.IsEmtySlot` + `Can Upgrade or Preview Item` gate (false → error path, no send).
2. If `UprageItemSlot.ItemFlag == 13` the dialog body gets the bind warning *"It will be binded to your character if you upgrade it successfully."* (key `61FC77664C13FC85E176A8A05558C2A2`).
3. `ResolveDialog_UprageOkeyPanel(true,…)` + `DialogshowDialog(0, text('Upgrade','48AC472046BBA6A0C0F2F2AFA5201B92',''), 0)` — the modal **"Upgrade"** confirm dialog (cached widget `UprageOkeyPanel` = `widgetsDialog/dialog.dialog_C`).
4. The dialog's **answer** fires a callback custom event (`CloseType`; `EqualEqual_StrStr(CloseType,'Esc')` distinguishes cancel). On the **OK/confirm** answer it runs `MMOPlayer_Character.InventoryYenile()` then **`UpgradeItemKontrol(out CheckUpgrade)`** (a final client re-check). If `CheckUpgrade` is true → `goto 0x139e` → `self.UprageType = 1` → (after an `if Is CheckedAnim` animation gate) → `SendUpragePacket(self.UprageType)` → `SendItemUprage(1, …)`. **Esc / cancel → no send.**

Net: **Preview button = `Type 2`, Confirm button (`hoveredButton2`) after the "Upgrade" dialog's OK = `Type 1`.** The semantics are self-labelling: the *Preview* button and the *PreviewUpgradeSlot* branch both produce `2`; only the confirm button, past a bind-warning dialog and a re-check, produces `1`. Treat **`Type 2` as the non-committal preview and `Type 1` as the only item-consuming commit** on the server side.

### Other values / other callers / retry / accessory & relic
- **No other `Type` values.** Only `1` and `2` are ever produced (two `UprageType` writes + one hardcoded `2`). No `0`, no `3`, no computed value.
- **No retry / auto-repeat caller.** `SendItemUprage` is reachable only through `SendUpragePacket`. The extra `SendUpragePacket` sites (m0x718/m0x739 reached via `CallSendUpgradePacket` ← `SequenceEvent__ENTRYPOINT`; m0x22dd in an image-update flow) all pass `self.UprageType` — i.e. a re-fire can only resend the last chosen `1` or `2`, never a new value. No loop was found that repeats the commit.
- **Accessory / Relic are NOT callers of this RPC.** `AnvilUprageUI` is an aggregate "god widget" (it also carries `AuctionHouse*`, `ClanBuildings*`, `Bags*`, `AccessoryUprageUI*`, `RelicUpgradeUI*` … prefixed functions), but those prefixed functions here are **no-op forwarders**, and `SendItemUprage` is not among them. Accessory and Relic upgrades live in their own assets with their own result callbacks (`AccessoryUprageUIJewelryUpgradeResultCallback`, `RelicUpgradeUIRewindableItemResultCallback`) and do not route through `SendItemUprage`/`SendUpragePacket`. (Equipment refinement/accessory/enchant selection via `EUpgradeType` is a *separate* dimension carried in the slot/packet, not this `Type` byte.)

### Does laying an item or a scroll in auto-send a preview? — NO
The slot "item placed" bound events (`InventorySlotSolo*` and `PreviewUpgradeSlot` `UpdateClick`, E91-E97) forward into the ubergraph at **0x3488**, whose body is purely local UI: `PanelOverlay`/`FirstRichTextBlock` visibility + **`ScrollInfos(ItemID)`** + **`CheckScrollInfo()`** (client-side display of the item/scroll info and expected-rate panel). **No `SendUpragePacket` / `SendItemUprage` on placement.** The server preview packet (`Type 2`) is sent **only** when the user explicitly clicks `BPreview` (or when a commit is attempted from the preview slot, Branch B). So the client never silently probes the server when an item/scroll is dropped in.

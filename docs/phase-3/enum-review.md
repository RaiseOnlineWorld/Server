# Phase 3 enum and struct review (Task 2, K124)

This review covers the client enums, structs, classes and data tables of the Phase 3 systems. Those systems are combat, magic, buffs, death and revive, experience and points, regeneration and sitting, NPCs and AI, and the four item systems K129 moved in: inventory, equipment, the NPC shop, and drop and loot. It runs at the start of the phase (K124). This is the **document part only**: under K132 Q11 no Phase 3 code starts before the Phase 2 acceptance, so the catalog links, the tests in `tools/ro-codegen/tests/enum_links.rs` (exact values) and codegen come later. This document does not change the catalog. The "Action" column tells the later code step what to do.

Scope: every catalog record with `phase = 3` (39 TCP sub-records, 140 RPCs, NMT `DestructionInfo`) and the K129 move list (plan, "K112 matrix rows Phase 3 owns"). It also covers the Phase 1 and Phase 2 records that Phase 3 sends with new values: the 0x03 actor list, 0x09 state delta, `InitNpcClinet` and the `NPC_C` class.

Sources:
- the catalog: `catalog/enums/rise/{combat_skill,item,npc_world,trade_economy,character}.toml`, `catalog/enums/blueprint.toml`, `catalog/udp/packet.toml`, `catalog/tcp/opcodes/*.toml`, `catalog/udp/{rpcs,classes}/*.toml`, `catalog/udp/structs.toml`;
- the client dump `RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (prototype `docs/`). Each member's `enum` key and each parameter type below comes from this dump;
- the SDK header `RiseOnline-Win64-Shipping_SDK-Ingame.h` and the unpacked enum assets (prototype `zendecoded/`, `pakunpack/`);
- `docs/data/tables/*.md` of the Phase 3 systems, `docs/phase-2/enum-review.md` (format), and `docs/phase-1/blockers.md` G-P1-04;
- gaps G-P3-02, G-P3-03, G-P3-19, G-X-02;
- for comparison only, never for values (K9, K40): HDKO `game/common/constants/*.h`, `game/unit/{Monster.h,Unit.h}` and `docs/server/MagicEngine-implementation.md`.

**Actions:**
- `keep`: linked in the catalog; this review confirms the link.
- `link`: the code step adds the enum, with meaning and status as given.
- `candidate`: do not link yet; the named evidence decides.
- `none`: no client enum fits; the values stay in the field's `meaning`.
- `open`: a code whose enum, if it has one, is not known; the named R3 request answers.

**Width rule for the code step.** A TCP `enum` keeps the field's type and width. It only makes a value outside the enum a decode error (`InvalidEnum`). A UDP `enum:` type changes the type and the **bit width**: the width then follows the enum (the catalog's `bits`), not 8. So a UDP member or parameter is linked only when the client property is itself enum-backed: an `EnumProperty`, or a `ByteProperty` whose `Enum` pointer is set.
- The dump records that pointer for members (the `enum` key) but never for parameters (G-X-02). A parameter needs the live read of G-P1-04 (UE5CEDumper `read_function_props` on our own client).
- A plain-byte or `IntProperty` member whose values follow an enum keeps its type. The enum is named in `meaning` only. Game code may still use the Rust enum.

## 1. Wire fields that carry a code

### 1a. TCP records

| Record | Field | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| 0x84/0x00–0x09 (10 records) | `replication_type` | `ReplicationType` (0 PlayerRep, 1 AIRep, 2 OtherRep; 3 DisableRep is never registered) | the resolver `MMOClient_ResolveActorByRegistry` 0x14565FE00 switches on 0/1/2; SDK `MMORelplicationComponet.RepType @0xC0` | verified | keep (a spawned monster is 1) |
| 0x84/0x02 | `res_hp_type` | `PlayerResHpType` (0 standing, 1 sitting, 2 dead, 3–10 gathering) | dump member `m_bResHpType` is an `EnumProperty` of this enum | verified | keep: the sitting carrier candidate (Task 29, R3-10) and the death state (Task 26) |
| 0x84/0x06 | `merchant_state` | `MerchantState` | dump member typed | verified | keep (Phase 3 sends 0) |
| 0x84/0x05 | `invisibility_type` | — | `m_bInvisibilityType` is a plain `ByteProperty` in all 13 dump classes; `NPC_C` RepLayout `u8`. HDKO has `EInvisibilityType` (0 none, 1 dispel on move, 2 dispel on attack) | — | none (values from R3-07, MAGIC_TYPE9, Task 31) |
| 0x84/0x08 | `team_id` | — | plain byte `TeamID` | — | none (arena teams, Phase 7; 0 in Phase 3) |
| 0x84/0x09 | `ai_hp_turn` | — | plain byte `AIHpTurn`; meaning open | — | none (meaning: R3-05) |
| 0x06 | `target_registry` | `ReplicationType` | "2nd argument of 0x14565FE00" (same resolver). The attacker is always looked up in registry 0 (players) | verified | **link** |
| 0x14 | `actor_type` | `ReplicationType` | the byte at offset 9 is the 2nd argument of 0x14565FE00 | verified | **link** |
| 0x16 s2c | `actor_type` | `ReplicationType` | the byte at offset 9 is the 2nd argument of 0x14565FE00 | verified | **link** |
| 0x19 s2c | `actor_type` | `ReplicationType` | `FUN_14565fe00(container, actorType, attackerId)` | verified | **link** |
| 0x21 s2c | `caster_realm` | `ReplicationType` | 0x145640510: `FUN_14565FE00(table, realm, id)` | verified | **link** |
| 0x21/0x01 c2s | `target_realm` | `ReplicationType` | read from `*(target+0xD60)+0xC0`: SDK `MMO_Native_Player.PawnReplicationComponet @0xD60`, `MMORelplicationComponet.RepType @0xC0` (the id read from +0xC8 is `IRep`) | verified | **link** (decode refuses values above 3; 3 DisableRep addresses no actor, so the target check refuses it) |
| 0x19 s2c `secondary_target_registry`; 0x21 s2c `target_realm`; 0x23 `actor_realm`; 0x25/0x02 and 0x25/0x03 `actor_realm`; 0x26 `actor_realm` (6 fields) | the selector | `ReplicationType` | each note calls the byte the actor-table key, but none names the resolver call | — | candidate: link once Task 16 re-reads each call site, or R3-06/R3-07 confirm |
| 0x15/0x01–0x03 | `actor_registry` | — | inverted: 0 selects registry 1, any other value registry 0; not `ReplicationType` values | — | none |
| 0x15/0x01–0x03 | `scope` | — | 0 = the local player, else resolve `actor_id` | — | none |
| 0x15/0x01, 0x15/0x02 | `event_flag` (and `attached_value`) | ? | passed to the Blueprint (BP) event only | guessed | open (R3-06; Task 4 counts the captured values) |
| 0x06 | `attack_kind` | — | the client's switch: 1 melee event, 2 bow event, any other value no event. HDKO's `EAttackType` (1 normal, 2 magic) splits differently | — | none |
| 0x06 | `is_unlock_value` | ? | an `int32` in the UFunction, one byte on the wire | guessed | open (R3-06) |
| 0x14 | `effect_flag` | ? | the classifier byte of the BP event. Lead: `MagicOpcodeBluePrint` (1 casting, 2 flying, 3 effecting, 4 fail …, the KO magic-process phases), which no member or parameter uses, so its carrier is unknown | — | open (R3-06; Task 4 tabulates the 85 captured frames) |
| 0x18 s2c | `combat_flag` | — | answered by R3-06: it is the 0x18 sub byte, 1 = start attacking, 0 = stop (mirrors c2s 0x18/0x01 and 0x18/0x00; G-P3-11, verified byte-exact) | verified | none (a flag, not a code) |
| 0x19 c2s | `cast_mode` | `MagicSendType` (1 Target, 2 TargetLocation, 3 BosYolla, 4 PartyId) | R3-06: mode 1 (targeted, single target) is captured next to mode 2 (ground x/y/z), so both values are members. The peer corrected the layout: byte 1 `caster_type`, byte 2 `cast_mode` (e8066bb1). The mode-1 layout is Task 16's | verified | **linked (Task 2)**; enum link only |
| 0x19 c2s | `caster_type` | ? | observed 1 and 3; R3-06 says only that it is a caster type, not a sub-opcode | — | open (R3-06) |
| 0x19 s2c | `hit_type` | ? | last argument of `MMOClient_ApplyDamage`. HDKO's KO result byte `EAttackResult` (0 fail, 1 success, 2 target dead, 4 magic target dead) is a check list only | — | open (R3-06) |
| 0x20 | `failed_type` | `SkillFailedType` (0 UnknowFailed, 1 RangeFailed) or `SkillHata` (0 RangeError … 7 RequiredLevelError) | `OnMagicAtackSucces.FailedType` is a `ByteProperty` parameter; parameters carry no enum in the dump | verified (R3-06: s2c 0x20 carries `failed_type` = `SkillFailedType` {0, 1}; `SkillHata` is a client-side reason with no wire carrier) | candidate: outside Task 2's 14 links; a TCP `enum` would make a value above 1 a decode error and only 0 is captured, so Task 25 decides |
| 0x23 | `magic_type4_kind` | — (partial: `Type4SpeedType`) | equals MAGIC_TYPE4 `BuffType` in 30 of 30 observed skills (`tables/magic_type_4.md`). There are 92 distinct buff types; `Type4SpeedType` names five (6, 22, 40, 47, 210), so a link would refuse the other 87 | observed | none; Task 28 uses `Type4SpeedType` as named constants |
| 0x81/0x02 | `trigger_clear_type` | ? | the `ByteProperty` of `OnClearMagicTrigger` | — | open (R3-07) |
| 0x81/0x04 | `trigger_exec_type` | `EMagicTriggerExecutionTypes` | by name: `TriggerExecType` ↔ `MAGIC_TRIGGER.ExecuteType`, whose content values 1, 2, 4, 100 are all members (`tables/magic_trigger.md`) | — | candidate (R3-07: does the server copy `ExecuteType`?) |
| 0x26 | `montage_type` | — | 5 and 6 select the montage lists at +0x378 and +0x388 | — | none (other values: R3-05) |
| 0x10 | `bp_selector` | ? | the BP selector byte | — | open (R3-06/R3-09) |
| 0x16 s2c | `actor_state_value` | ? | a `u32` state value | — | open (R3-07) |
| 0x03/0x0a c2s | `selector` | ? | "registry table selector / full-vs-short gate"; not shown to be the resolver key | — | open (R3-05) |
| 0x29/0x00, 0x29/0x01 c2s | `equip_slot_type`, `equip_type` | `EquipmentType` | live | verified | keep |
| 0x29/0x01 s2c `inventory_slot_item.item_flag`, `equipped_item.item_flag`; 0x29/0x03 `returned_item.item_flag`; 0x30/0x01 `new_slot_item_flag`, `old_slot_item_flag` (5 fields) | `bFlag` | `ItemFlag` | 380 captured item records hold 12 distinct values, all `ItemFlag` members (0–22, sealed forms 100–122; `tables/item_instance.md`). The client member `InventorySlotInfo.bFlag` is a plain byte | observed | **link** (TCP keeps `u8`; see 2a for the UDP member) |
| 0x29, 0x30 nested `ruin_slot1..4` | `slot_type`, `limited_slot`, `ruin_flag` | `ERuinType`, `ERuinLimitedSlotType`, `ERuinFlagType` | catalog | verified | keep |
| 0x34/0x00, 0x34/0x01 | `slot_type` | — | 1 InventoryArray, 2 EquipmentArray; the client ignores other values. `GameSlotType`, `ItemSlotType` and `EItemDeleteType` (1 = Bank) do not fit | — | none |

Phase 1 and Phase 2 records that Phase 3 sends with new values:

| Record | Field | Finding | Action |
|---|---|---|---|
| 0x03 actor list entries | `unit_type` (`UnitType`), `nation` (`Nation`), `player_class` (`EPlayerClass`), `res_hp_type` | linked in Phase 1. Which value a spawned monster carries (`UnitMonster` 2 or `UnitNPC` 1) is R3-05's question | keep |
| 0x09 `actor_state_delta` | `state_tag`, `state_value`, `table_selector` | `state_tag`: no client enum; 3 = abnormal type is the only captured tag. HDKO's KO state-change tags (1 posture, 3 abnormal/size, 7 stealth; `Magic.h:1056-1125`) are a check list for R3-07/R3-10. `state_value` with tag 3 is a `PlayerAbnormalType` (1 normal, 4 blinking; K111); the enum depends on the tag, so it is not a catalog link. `table_selector` is "arg2 to the lookup": a `ReplicationType` candidate, as in 1a | Task 16 with R3-07, R3-10 |
| 0x02/0x01, 0x02/0x02 (Phase 2) | `actor_kind` | its note names the same resolver (0x14565FE00), so by the argument of 1a it is `ReplicationType`. The Phase 2 review listed `UnitType` as a candidate by value only. Monster movement may use it (R3-05). Reported to the controller; not changed here | Phase 2 owner / Task 16 |

### 1b. UDP RPC parameters

`NPC_C` copies follow the `ModularPlayerCharacter_C` rows.

| RPC | Parameter | Enum | Evidence | Status | Action |
|---|---|---|---|---|---|
| `AddDeleteItemLogCPP` | `DeleteType`, `DeleteOperationType` | `EItemDeleteType` (3 bits), `EItemDeleteOperationType` (5 bits) | dump | verified | keep |
| `ServerBagProcess`, `ClinetBagProcess` | `Opr` | `MMOBagInvOpr` (3 bits) | dump | verified | keep |
| `ClinetNativeDeatNotice` | `NoticeType`; `bpp__DeatNation__pf`, `bpp__KillerNation__pf` | `EDeathNoticeType`; `Nation` | dump | verified | keep |
| `ClinetDeatNotice` | `DeatNation`, `KillerNation` (`EnumProperty`) | `Nation` (3 bits) | twin RPC: the native `ClinetNativeDeatNotice`'s `bpp__DeatNation__pf` and `bpp__KillerNation__pf` are the nativized names of these Blueprint parameters, in the same order, and they are typed `Nation` | verified (twin; R3-11 live read confirms `Nation`) | **linked (Task 2)** (`enum:Nation`, 3 bits) |
| `ClinetDeatNotice` | `DeadNoticeType` (`EnumProperty`) | `EDeathNoticeType` (3 bits) | R3-11 live read: an `EnumProperty` of `EDeathNoticeType`; the twin's `NoticeType` has the same enum | verified | **linked (Task 2)** |
| `Client_ResetPointCallback` | `ePointType` | `EPointResetType` (2 bits) | dump | verified | keep |
| `Server_SetDisabledSkillUsage` | `skillType` | `EDisabledSkillTypes` (3 bits) | dump | verified | keep |
| `ClassChangeClinet` | `NewClass` | `EPlayerClass` (8 bits) | dump | verified | keep |
| `SSC.Server_GmChangeNation` | `NewNation` | `Nation` | dump (Phase 2 review) | verified | keep |
| `EquipItemRepair` | `equipSlotIndex` (`EnumProperty`) | `EquipmentType` (8 bits) | the repair widget's `WBP_RepairDamageView_C.SlotCheck` is `EquipmentType`; the 0x29 slot codes are `EquipmentType`. Alternatives: `EquipmentSlotType` (0–14, the KO slot names), `EEquipmentSlotDef` | verified | **linked (Task 2)**: R3-11 live read names `EquipmentType` (1 byte) |
| `PointChangeServer`, `PointChangeClinet` | `Type` (catalog `TypeValue`) | `PlayerStatType` (0 STR, 1 STA, 2 DEX, 3 INT, 4 CHA) | the stat-point widget `StatPointStat_C.StatType` is `PlayerStatType` | — | none on the wire (R3-11: a raw `ByteProperty`, 8 bits; the enum applies client-side; keep `u8`, name the enum in `meaning`) |
| `SkillPointChangeServer`, `SkillPointChangeClinet` | `Type` | `SkillPointCategory` (0 free, 5–7 the trees, 8 master) | the widgets `SkilPointStat_C.Type` and `SkillMenusuUI_C."Skill Type"` are `SkillPointCategory` | — | none on the wire (R3-11: a raw `ByteProperty`, 8 bits; the enum applies client-side; keep `u8`, name the enum in `meaning`) |
| `ChangePlayerClass`, `SendSkillPoint` | `Class` | `EPlayerClass` | `ClassChangeClinet.NewClass` and the pawn member `PlayerClass` are `EPlayerClass` | — | none on the wire (R3-11: a raw `ByteProperty`, 8 bits; the enum applies client-side; keep `u8`, name the enum in `meaning`) |
| `ChangeGoldClinetSend` | `Type` | `EGoldLogType`-like (0 Gain, 1 Loss, 2 Default); R3-11: a raw `ByteProperty`, 8 bits, the enum applies client-side | by name only; HDKO's KO gold-change byte (1 gain, 2 lose, 3 spend, 4 receive, 5 event; `HdkoExt.h:455`) is numbered differently | — | none on the wire (R3-11: raw 8 bits; meaning only) |
| `AllPointChangeClinet`, `AllSkillPointChangeClinet` | `succes` (`u8`) | ? | a result byte | — | open (R3-09) |
| `BuyingError`, `SellingError` | `ErrorLog` (`i32`) | `BuyingErrorCode`, `SellingErrorCode` (catalog `enums/rise/shop_errors.toml`, 32 bits) | the client's own check codes: `IsBuyingSucces` 0x145798D70 (decompiled, Task 23), `IsSellinSucces` 0x14579ADA0 (`fpl` §6.2) | — | resolved for the client's checks (Task 23); the wire use is a register row until a refusal is captured |
| `LootError` | `Failed` | — | an `FText`, not `ELootErrorCodes` (R3-04). `ELootErrorCodes` belongs to `ServerLootItemGet.LotStatus` | — | none (Task 30; the wire form of `FText` is G-X-01) |
| `SSC.Server_ExchangeItemRun`, `SSC.Client_ExchangeItemRunResult` | `RequiredSlot`, `ResultCode` (`u8`) | ? | the chest-opening pair candidate | — | open (R3-04) |
| `SSC.Server_GmGiveRewardEx` | `iRewardType` (`u8`) | ? | the Phase 2 review's candidate, unchanged; values unknown | — | open (Task 32 plus a live read) |
| `SSC.Server_SocialCommand_ReloadMagic` | `ReloadType` (`i32`) | ? | — | — | open (Task 32) |
| `PC.ServerPlayerAnFx` | `BaseType`, `Type` (`u8`) | ? | — | — | open (R3-06 plus a live read) |
| `SSC.Server_GmGiveRewardItem` | `ItemFlag` (`i32`) | `ItemFlag` (meaning only) | by name: the same value space as `bFlag`. An `IntProperty`, so no UDP link | — | none (meaning) |
| `SSC.Server_GmChangeClass`, `SSC.Server_GmChangeRace` | `ClassIndex`, `RaceIndex` (`i32`) | `EPlayerClass` or `ClassType`; `ClassRace` (meaning only) | parameter names; `IntProperty` | — | none (meaning; Task 32 fixes which class enum) |
| `SSC.Client_GetTargetAttackRateDeffence`, `SSC.SetTargetAttackRateDeffence` | `byFamily`, `byRank` (`i32`) | `MonstersFamilyGroup`, `EMonsterRankTypes` (meaning only) | the source members `NpcTable.m_byFamilyType` and `m_byRank` are plain bytes; family values 9, 180 and 252 are not in the enum (`tables/npc_template.md`) | — | none (meaning) |
| `SSC.Server_RecastSavedMagic` | `BuffType` (`i32`) | — | the MAGIC_TYPE4 `BuffType` space, as 0x23 | — | none (Task 28) |
| `PC.InitNpcClinet` (Phase 1) | `NpcType`, `BoxDropType` (`u8`) | — | plain `uint8`, 8 bits (G-P1-04) | verified | none (monster values: R3-05; see 4.3) |

### 1c. Replicated properties of `NPC_C` (`BP_NPC_Base_C` inherits them; Task 17)

| Property | Enum | Action |
|---|---|---|
| `m_bResHpType`, `ArenaIs`, `m_bMerchantState` | `PlayerResHpType`, `ArenaType`, `MerchantState` (members typed in the dump) | keep |
| `m_bInvisibilityType`, `m_BoxDropType`, `TeamID`, `AIHpTurn` | plain bytes in the dump (no `enum`) | none |
| `Hostility` | a Blueprint enum member of every pawn class, but not in the `NPC_C` RepLayout: the client computes it | none on the wire (see 3) |
| actor channel close reason | `EChannelCloseReason` (0 Destroyed, 3 Relevancy), `catalog/udp/packet.toml` | keep (Review focus 4: a monster that dies or leaves) |

### 1d. Byte parameters and G-X-02

The dump writes no `Enum` pointer for a `ByteProperty` parameter. A code-carrying `u8` parameter is therefore 8 bits only if the live read finds no `Enum`. If it finds one, the width follows that enum. So every Phase 3 code-carrying `u8` parameter needs **one live-read batch before Tasks 16 and 17** (G-P1-04 procedure, our own client, read-only). The batch:
- `PointChangeServer.Type`, `PointChangeClinet.Type`;
- `SkillPointChangeServer.Type`, `SkillPointChangeClinet.Type`;
- `ChangePlayerClass.Class`, `SendSkillPoint.Class`;
- `ChangeGoldClinetSend.Type`;
- `AllPointChangeClinet.succes`, `AllSkillPointChangeClinet.succes`;
- `Client_ExchangeItemRunResult.ResultCode`, `Server_ExchangeItemRun.RequiredSlot`, `Server_GmGiveRewardEx.iRewardType`;
- `ServerPlayerAnFx.BaseType`, `ServerPlayerAnFx.Type`;
- the `EnumProperty` parameters `ClinetDeatNotice.DeadNoticeType` and `EquipItemRepair.equipSlotIndex`.

The quantity parameters keep 8 bits (no enum is expected); the same batch confirms each `Enum` is null. They are:
- levels: `NewPlayerLvel`, `NewPlayerAwakeLvel`, `NewValue`, `NewAwakeValue`, `Level`, `AwakeLevel`, `MaxAwakeLevel`, GM `NewLevel`, `NewAwakeLevel`;
- points: `newSkillPointFree`, `NewSkillPoint`, `FreeSkillPoint`, `newTypeValue`, `UseablePoints`, `Cat1Points` … `CatMasterPoints`;
- stats and gauges: the `SendMyInfo` stats, `byAngerGauge`.

### Summary of section 1

- **Links made in Task 2 (14 + 2):** 6 `ReplicationType` selectors, `cast_mode` (`MagicSendType`), 5 TCP `item_flag` fields (`ItemFlag`), and 2 `ClinetDeatNotice` nations; plus the two R3-11 `EnumProperty` parameters, `DeadNoticeType` (`EDeathNoticeType`) and `equipSlotIndex` (`EquipmentType`). Every `ByteProperty` parameter stays a raw `u8` with no enum (R3-11).
- **Already linked and confirmed:** 25 fields, plus the rune members of the item records and three `NPC_C` properties.
- **Candidates left:** 6 `ReplicationType` selectors (0x19 `secondary_target_registry`, 0x21 s2c `target_realm`, 0x23, 0x25/0x02, 0x25/0x03, 0x26 `actor_realm`), `failed_type` (`SkillFailedType` {0, 1} per R3-06, a `ByteProperty` on the wire so a meaning only; no catalog change) and `trigger_exec_type`. **Task 16 linked** the s2c 0x21 `target_realm` and the 0x25/0x02 and 0x25/0x03 `actor_realm` to `ReplicationType` (the R3-06 handler pass reads the resolver call), `failed_type` to `SkillFailedType` (R3-06: the wire refusal reason, 0 in every capture; the enum gives the values a name, the width stays one byte), both 0x19 phase bytes to `MagicOpcodeBluePrint` (study S18) and the target registries of the c2s 0x06 request and the c2s 0x19 mode 1 cast to `ReplicationType` (by position and the captured value 1; no sender decompiled). The 0x19 secondary target and the 0x23 and 0x26 realms stay candidates. The 7 `Type`/`Class` parameters became `none` (raw `u8`, R3-11).
- **Open (21):** codes whose enum, if any, the R3 requests answer.
- Everything else is `none`.

## 2. Structs, classes and data tables

### 2a. Inventory and equipment

| Item | Members carrying codes and their state | Owner |
|---|---|---|
| `InventorySlotInfo` (UDP struct, K85; and its nested TCP copies in 0x29 and 0x30) | `bFlag`: `ItemFlag` values, but a plain `ByteProperty`. TCP copies: **link** (1a). UDP member: no link (an `enum:` type would change 8 bits to the enum's width). `SlotNumber`: an index (bag ranges: R3-01). `SerialNum`: 0 for plain stacks (`tables/item_instance.md`; G-P4-07 → R3-01). `RemainingRentalTime`: open (item_instance Q3). `Duration` = durability (R3-02) | Tasks 15, 19 |
| `ItemRuinSlot` → `RuinSlotDetails` | `SlotType`, `LimitedSlot`, `RuinFlag`: linked (`ERuinType`/6 bits, `ERuinLimitedSlotType`/3, `ERuinFlagType`/2). `isSlotEmpty` and `isSlotOpen` semantics are open (item_instance) | Task 19 |
| `ITEMTABLE` / `content.item` (ITEMEXT) and `content.item_base` | `Kind`: mostly `EItemClass`, 20 values outside it, no enum bound. `slot`: **not** `EquipmentType`, an observed mapping (`tables/item.md` §4; codes 113–119 = gathering tools; D-3, R3-02). `Class`: `ClassType` except 0 = any (`item_base`). `ItemClass`: `EItemClassQuality` (verified). `ItemType`: no enum. The struct's RPC `Client_GetItemDataOnServer` is phase 4 | Tasks 13, 22 |
| `PlayerInfoDb` (TCP 0x31, Phase 1): combat members | `PlayerClass` (`i32`): `EPlayerClass` candidate (the pawn member `PlayerClass` is `EPlayerClass`). `Race` (`i32`): `ClassRace` candidate (pawn `m_bRace`). `gender`: `ECharacterGender` candidate. `Nation`, `Authority`, `PRoomType`: linked. `Skill_Po0` … `Skill_Po10`: indexed slots; `SkillPointCategory` (0, 5–8) fits as an index, guessed, R3-09. `health`, `mana`, `Level`, `experience` (string), the stats, `Points`, `ActionPoints`, `AwakeLevel`, `GearScore`: values. `PrimaryRank`/`SecondaryRank`/`VerifyRank`: Phase 7 | Task 27 (re-check the 0x31 links with Task 16) |
| 0x34 durability records | `slot_type` 1/2: none (1a) | Task 22 |

### 2b. NPC shop and gold

| Item | State | Owner |
|---|---|---|
| `BuyingPacket` (SDK: `ItemId`, `Count`) and `SellinPacket` (the SDK's spelling: `ItemId`, `slot`, `Count`, `ItemRuinSlot`) | no code members. Not catalog structs yet; the arrays of `SendServerShopBuying` and `SendServerShopSelling` are `unresolved:ArrayProperty`, and the element type is R3-03's question (G-P4-13). The SDK also holds them as `BuyingCacheArray` and `SellingCacheArray` | Tasks 17, 23 |
| `SELLINGITEM` (DataTable) / `content.npc_shop_item` | `SellingGroup`, `ItemNum`, `BuyPrice`, `SellPrice`: no codes | Task 13 |
| `ChangeGoldClinetSend` | `Type` candidate (1b) | Task 23 |
| `game.economy_log` (K133) | `reason` = `EGoldLogType`/`EGoldLossType` (gold), `EItemDeleteType` (item removal), or a server reason from 1000. **Finding:** `EGiveItemType` (0 MonsterDrop, 1 GMCommand, 2 NPCShop, 16 FreeShopReward, …) already names the item-gain reasons that `economy_log.md` treats as server-only. Its decision 4 says "no new vocabulary where Rise already has one" | Task 9 (check before the migration) |

### 2c. Drop and loot

| Item | State | Owner |
|---|---|---|
| `KMONSTERITEMTABLE` (`Client_GetItemDropInfoOnServer`, K129) / `content.monster_drop_slot` | `sIndex` drop table id; `iItem[]`: an item id or a small group id (as HDKO's `iItem < 100000000` = group, `Session.h:131`); `sPercent[]` chance (unit: R3-04/Task 13); `RuinType[]`: `IntProperty`, `ERuinType` by name only, guessed (`monster_drop_slot.rune_type`) | Tasks 13, 30 |
| `OpenLootContainer` | `Name` (`FText`, G-X-01), `ItemsArray` element type unresolved, `IsSpecial` bool: R3-04 | Task 30 |
| `EXCHANGE_ITEM_GROUP` (`Client_ExchangeItemRunResult`) | `Nation`, `ItemFlag`, `LevelMin`/`LevelMax`: plain bytes in the dump (`Nation`/`ItemFlag` meanings only); `RuinType` `i32`. Whether the pair is the chest opening is R3-04's question | Task 8 / 30 |
| `npc_stat.box_drop_type` | plain byte (G-P1-04, G-P3-19; see 4.3) | Task 30 |

### 2d. Magic

All `MAGIC_*` members are `IntProperty` except `MAGIC_TABLE.ItemGroup` and `MAGIC_TYPE1.Type` (plain bytes). So no UDP link is possible; the enums below go into `meaning`.

The RPCs that carry these structs (`SSC.Client_UpdateSkill*`, `SSC.Server_UpdateSkill*`, `SSC.*MagicTrigger`) look like the in-game GM content editors. K132 Q9 puts those in Phase 8; Task 8 decides.

| Struct / table | Code members | Owner |
|---|---|---|
| `MAGIC_TABLE` / `content.magic` | `Moral` = `SkillMoral` (all 13 values members, verified); `Etc` = `EMagicEtcTypes` (verified); `ItemGroup` = `EItemClass`/10 (guessed); `Type1`/`Type2` = the number of the effect table (no client enum; HDKO `EMagicType` 1–9, Rise adds 18); `UseStanding`: R3-06 | Task 25 |
| `MAGIC_TRIGGER` / `content.magic_trigger` | `BaseType` = `EMagicTriggerBaseType`, `ChargeType` = `EMagicTriggerChargeType`, `ExecuteType` = `EMagicTriggerExecutionTypes` (all content values are members, verified) | Task 25 |
| `MAGIC_TYPE1` | `Type` (catalog `TypeValue`, a plain byte): no enum (R3-06); `ComboType` open | Task 25 |
| `MAGIC_TYPE2`, `MAGIC_TYPE3` | `HitType`, `NeedArrow`; `DirectType`, `Attribute`: no client enum (the `tables/magic_type_2.md`/`_3.md` open questions; HDKO's `directType` meanings are a check list) | Task 25 |
| `MAGIC_TYPE4` | `BuffType`: no full enum (`Type4SpeedType` subset, 1a 0x23) | Task 28 |
| `MAGIC_TYPE5` … `MAGIC_TYPE9`, `MAGIC_TYPE18` | `TypeValue`, `Class`, `Nation` (`Nation` values in `magic_type_6`), `ValidGroup`, `NationChange`, `TargetChange`, `StateChange`, `WarpType`, `skillType`: no client enum (each table's open questions; R3-07) | Task 31 |
| `SKILLSHOTCUT` | `Colum`, `slot`: indices (Phase 2 Task 11) | — |

### 2e. NPCs, AI and spawns

| Struct / table | Code members | Owner |
|---|---|---|
| `NpcTable` (MonsterInfoDb) / `content.npc_template`, `content.npc_stat` | all byte members are plain (`enum` absent in the dump). `m_tNpcType`: observed 16, 21, 22, 31 (HDKO's KO `ENpcType` 21 merchant, 22 tinker, 31 warehouse: comparison only). `m_byFamilyType`: `MonstersFamilyGroup` by value, with 9/180/252 outside. `m_byRank`: `EMonsterRankTypes` by value (0, 255 observed). `m_byActType`, `m_byGroup`, `m_byDirectAttack`, `m_byMagicAttack`, `m_byGroupSpecial`, `m_Summoned`: meaning open (R3-05, G-P3-02). `m_sQuestTaskupType`: Phase 5. Speeds, ranges and times: units are G-P3-02 (R3-05) | Tasks 14, 21 |
| `NpcTablePos` | `ID`, `m_sSid`, `Count`, position, `MapName`: no codes | Task 14 |
| `SpawnMosterSlotInfo` | `ZoneID`, `SlotName`, `MapName`, `Radius`, `MonsterId`, `Count`, `RegTime`, `DisappearTime`, position, `MaxRegTime`: no codes; time units R3-05 | Tasks 14, 18 |
| AI config structs (`Struct_BasicBehavior`, `Struct_ActorTrigger`, `Struct_ActorDistanceTrigger`, `Struct_TagTrigger`, `IdleSettings`, `PatrolSettings`, `AIAgreeModeTringerList`) / `content.npc_ai_*`, `npc_agree_*` | the members are typed `Enum_BehaviorType`, `Enum_ScanType`, `Enum_MessageTag`, `Enum_IdleType`, `Enum_PatrolType`, `TagTrigerGroup`, `TagTrigerMoveType`, `AgreeTringerInfo`, `AIAgreeModeAtack`. Content only, never on the wire; see 4.1 | Task 21 |
| `BP_NPC_Base_C` (class) | replicated codes as `NPC_C` (1c) | Task 17 |
| `npc_server_template`, `spawn_point.object_type` | `EventObjeType` (4.2) | Phase 7 (D-10) |

## 3. Phase 3 enums no field uses yet

"Client use" is what the dump's members show; "—" means no member or parameter anywhere.

| Enum | Values | Client use | Likely owner | Note |
|---|---|---|---|---|
| `MagicOpcodeBluePrint` | 1 MAGIC_CASTING … 13 MAGIC_CANCEL2 | — | Task 25 (cast phases) | the KO magic-process sub-opcodes, same names and values as HDKO's `EMagicOpcode` (HDKO adds 14, the cooldown restore). Rise splits the flow into 0x19/0x20/0x21/0x23/0x25; lead for 0x14 `effect_flag` |
| `MagicSendType` | 1 Target, 2 TargetLocation, 3 BosYolla, 4 PartyId | — | Task 25 | candidate for 0x19 `cast_mode` |
| `SkillFailedType`, `SkillHata` | 0–1; 0–7 | — | Task 25 | candidates for 0x20 `failed_type` |
| `SkillMoral` | 1 SELF … 240 EXTEND_DURATION | content `magic.target_type` | Task 25 (target validation) | same as HDKO's `ESkillMoral` |
| `EMagicEtcTypes`, `EMagicTriggerBaseType`, `EMagicTriggerChargeType`, `EMagicTriggerExecutionTypes` | — | content; `MAGIC_CHARGEINFO.BaseType` | Task 25 | `ExecutionTypes` is a candidate for 0x81/0x04 |
| `Type4SpeedType` | 6, 22, 40, 47, 210 | — | Task 28 (K96 speed sources, G-P3-14…18) | named constants of MAGIC_TYPE4 `BuffType` |
| `UserStatus`, `UserStatusBehaviour` | 0 DOT … 4 BLACK; 0 CURE … 3 INFLICT | — | Tasks 28, 31 (R3-07: the carrier) | the KO user-status update (HDKO `Core.h:97`); no Rise field identified |
| `PlayerAbnormalType` | 0 INVISIBLE, 1 NORMAL, 2 GIANT, 3 DWARF, 4 BLINKING, 6 GIANT_TARGET | — | Tasks 28, 31 | the values of 0x09 tag 3 (K111); size buffs and invisibility reuse it |
| `SteahSkillInitTye` | 0 SteahInit … 3 SteahDisableRemove | — | Task 31 (MAGIC_TYPE9) | — |
| `EClassReduceTypes` | 0 None, 1 ShieldReduce | content `class_reduce` | Task 24 (PvP class reduction, Q1) | — |
| `SkillPointCategory`, `PlayerStatType` | — | widgets | Task 27 | candidates (1b) |
| `EAbilityPageModulator`, `AbilityType` | — | `Ability.Type` (client) | — | client ability pages and UI; no field |
| `EExpChangeProcessTye`, `EBPChangeProcessTye` | 0 None, 1 Monster … | client log structs `LogPlayerExpChange`, `LogPlayerBPChange` | Task 27 (if experience reasons are logged) | `ChangeExpClinet`/`UpdateExpClinet` carry no type; HDKO's KO `EExpChangeType` (1/2/4) is a different byte |
| `EActionState` | 0 BASIC … 7 SITDOWN | — | Tasks 24, 29 (server-side state) | same names as HDKO's `EStateAction` (KO PSA_*) |
| `NativeSitSate`, `RestState`, `ChangeIdleType` | — | `SitStateEnum` of the anim instance; —; — | Task 29 (R3-10) | sitting reaches observers as 0x84/0x02 `PlayerResHpType` 1 or a 0x09 tag (R3-10); `ChangeIdleType` (2 SitDown, 3 SitUP) is a lead for the c2s carrier |
| `ELootErrorCodes` | 0 LootError … 7 LootPartyAll | — | Task 30 (solo); party loot Phase 6 | the KO loot result opcodes, same meanings as HDKO's `ELootOpcode` 0–7; `LootError` carries text |
| `EGiveItemType` | 0 MonsterDrop … 29 | `PlayerGiveItemDrop.OperationType` (log) | Task 9 (`economy_log`), Task 30 | see 2b |
| `EGoldLogType`, `EGoldLossType` | — | `LogGoldPacket` (log) | Tasks 9, 23 | `economy_log.reason` (K133) |
| `EItemClass`, `EItemClassQuality`, `ItemQuality` | — | `ItemQuality`: UI item data | Tasks 13, 22 | content columns (2a); `ItemQuality` is display only |
| `EquipmentSlotType`, `EEquipmentSlotDef` | KO slot names 0–14; slot defs | —; `DeathMatchEventEquipment` | Task 22 (`EquipItemRepair` candidate); Phase 7 (death match) | `EquipmentType` is the wire enum |
| `ESetItemGroupType`, `TriggerSetItemType`, `SkinUsedBonusType`, `EPremiumType`, `PremiumPropertyOpCodes` | — | — / UI | Phase 4 | set bonuses, skins, premium (D-9) |
| `EAIBehaviorType`, `EAIScanType` | 0 Idle … 12 SleepNpc, 13 NONE; 0 Tag … 4 Dost, 5 NONE | — | Task 21 | native twins of the Blueprint enums (4.1) |
| `Enum_BehaviorType`, `Enum_ScanType`, `Enum_IdleType`, `Enum_PatrolType`, `Enum_MessageTag`, `TagTrigerGroup`, `TagTrigerMoveType`, `AgreeTringerInfo`, `AIAgreeModeAtack` | — | AI config structs | Task 21 | content only |
| `EChaseGiveUpReason` | 0 Unreachable, 1 LeashBreak | — | Task 21 (leash; D-5) | HDKO's `EMonsterState::Returning` is the KO counterpart |
| `EMonsterRankTypes`, `MonstersFamilyGroup` | — | — | Tasks 21, 24 | content `npc_rank` (0/255 observed; ranks 1–8 name immunities: unsleeping, no percent damage, no debuff, no type 1–4 skills, no basic attack), `family_type`; the family bonuses of `SET_ITEMS` are Phase 4 |
| `Hostility` | 0 Friendly … 4 Dead | pawn member (not replicated) | Task 24 | the client derives it; the server's rule is nation, zone and PvP (Q1) |
| `SpecialAreaInfo`, `SpecialRegionInfo`, `ESpecialAreaType` | — | `SpecialAreaInfoData.AreaInfoFlag` | Tasks 24, 26 | content `map_region` (attack disabled, safety area) |
| `MMOObjeType`, `MMOObjeSpawnType`, `MMOObjeStatus` | — | gathering actors | Phase 4 (gathering) | not Phase 3 |
| `RiseMonomentType` | — | — | Phase 7 | monuments (`AIAgreeModeAtack` 14–18 spawn on them) |
| `ItemSlotType`, `GameSlotType`, `SlotToolTip`, `TypeSkillSlot` | — | UI widgets (drag and drop, tooltips, auto-attack bar) | — | client UI only |
| `NativeWeaponState`, `PlayerIdle`, `PlayerBowStatus`, `ECharacterWeaponType` | — | pawn and anim members | — | the client derives them from the equipment |

## 4. Open enum questions handed to Tasks 6 and 7

**4.1 `Enum_ScanType` vs `EAIScanType` (G-P3-02).** The catalog took the Blueprint enum's display names from its asset in Phase 0 (`blueprint.toml` source):

| Value | Name | Asset entry |
|---|---|---|
| 0 | Tag | NewEnumerator0 |
| 1 | TagDusman | NewEnumerator5 |
| 2 | TagDost | NewEnumerator6 |
| 3 | Dusman | NewEnumerator7 |
| 4 | Dost | NewEnumerator8 |

These are the names and order of `EAIScanType` 0–4; `EAIScanType` adds 5 NONE. "Dusman" is Turkish for enemy, "Dost" for friend.

No member or parameter uses `EAIScanType`. The content columns hold `Enum_ScanType` values, and our server's AI (Task 21) is written from their names. So the order question is settled for the server. What is left for R3-05 is only whether the client's native AI converts the values in some other way, which matters for nothing the server sends.

The same display names give `Enum_IdleType` (Stationary, RandomLocation, RandomWork, RandomTalking), `Enum_PatrolType` (Sigle, Lop, BackFront) and `Enum_MessageTag` (Talk, Lure, Threat, Damage, Help). `tables/npc_ai_setting.md` (`idle_type`, `patrol_type`), `npc_ai_trigger.md` (`message_tag`, `scan_type`) and `npc_ai_behavior.md` (`scan_type`) still say "meaning unresolved"; Task 14 corrects them.

**4.2 `EventObjeType` (G-P3-03).** It is not in the catalog or the dump. The user enum asset exists: `zendecoded/MMO/Blueprints/EventActor/EventObjeType.uasset` and `.uexp`, also under `pakunpack/`.
- It has **7** entries, `NewEnumerator0` … `NewEnumerator6`, plus `_MAX`. `spawn_point.md` lists six.
- Its display names, in the order the asset holds them: BuyukKristal, Ball, TeamAKristal, TeamBKristal, TeamAKule, TeamBKule, Door.
- The code step adds it to `blueprint.toml` with the importer that produced the other display names, which also confirms the entry-to-name pairing. Only after that can `spawn_point.object_type` hold values instead of member names.
- Owner: Phase 7 (D-10: no event actor spawns in Phase 3). Task 8 records the move.

**4.3 `BoxDropType` (G-P3-19).** No client enum. The member `m_BoxDropType` is a plain `ByteProperty` in all 13 dump classes (`OnRep_BoxDropType`). The `NPC_C` RepLayout writes it as `u8`. No enum asset of that name exists in the unpacked content, and Ghidra has none (G-P1-04).
- The residual live read of the `InitNpcClinet` parameter's `Enum` pointer is still owed. A non-null result would change the width.
- What the values mean (loot box kinds) and which values monsters carry are R3-04 and R3-05's questions; the value lives in `npc_stat.box_drop_type`.
- The read belongs to the 1d batch.

**4.4 Batch for the RE tasks:**
- the 1d live reads;
- the six `ReplicationType` candidate selectors and the Phase 2 0x02 `actor_kind` (1a);
- the two `EnumProperty` parameters (`ClinetDeatNotice.DeadNoticeType`, `EquipItemRepair.equipSlotIndex`), which block the encode;
- for Task 4, the captured values of 0x14 `effect_flag`, 0x15 `event_flag`, 0x19 `caster_type`/`hit_type`, 0x18 `combat_flag` and 0x23 `magic_type4_kind`.

## 5. HDKO check list (comparison only, K40)

| KO concept | HDKO | Rise |
|---|---|---|
| Magic effect types | `EMagicType` 1–9 (10 has no table) | `MAGIC_TYPE1`–`9` plus `MAGIC_TYPE18`; no client enum for the type number |
| Magic process phases | `EMagicOpcode` 1–14 | `MagicOpcodeBluePrint` 1–13, same names; no wire field (3) |
| Cast failures | `ESkillMagicFailMsg` −100 … −104 in `sData[3]` | `SkillFailedType`, `SkillHata` (0x20 candidates) |
| Skill moral | `ESkillMoral` | `SkillMoral`, same names and values |
| Type-4 buff kinds | `ESkillMagicType4` `BUFFTYPE_*` | MAGIC_TYPE4 `BuffType`; `Type4SpeedType` subset |
| Invisibility | `EInvisibilityType` 0/1/2 | none (plain byte, 0x84/0x05) |
| State change tags | 1 posture, 3 abnormal, 7 stealth (`Magic.h:1056-1125`) | 0x09 `state_tag` (3 captured) |
| Monster AI states | `EMonsterState` Idle/Chase/Attack/Returning; `ENpcBrainRole` | `Enum_BehaviorType`/`EAIBehaviorType` (13 states), `EChaseGiveUpReason` |
| NPC types | `ENpcType` (21 merchant, 22 tinker, 31 warehouse, …) | `npc_type` plain byte (16, 21, 22, 31 observed) |
| Equipment slots | `EEquipSlot` 0–13 | `EquipmentType` 0–13 same order; `EquipmentSlotType` the KO names |
| Drop groups | `iItem < 100000000` = item group (`Session.h:131`) | small `iItem` = group (`monster_drop_slot.md`); no enum on either side |
| Loot results | `ELootOpcode` 0–7 | `ELootErrorCodes` 0–7, same meanings; no Rise wire field |
| Gold change | `EGoldChangeOp` 1–5 | `ChangeGoldClinetSend.Type` (values open); `EGoldLogType` |
| Action state | `EStateAction` PSA_* | `EActionState` STATE_ACTION_*, same names |
| Revive | `ERegeneType` 1 bind point, 2 life stone | separate RPCs (`RegeneServer`, `HizliKalk`, `Server_ClientReviveReady`); no type byte (R3-08) |

# Phase 3 formulas: experience, death, level-up, regeneration, loot and prices (client bodies, K141)

Port specification for the "Batch C" functions of `blockers.md` ("Client-side combat functions (formulas)"). Every formula below was read from the shipping client executable (build 2026-12-04, image base 0x140000000, Ghidra program `RiseOnline-Win64-Shipping-140000000.exe`) by address. An implementer writes the Rust code from this document; nothing here is taken from HDKO or KO (K40, K138, K141).

Binding: `docs/rules/code-and-architecture-rules.md` (R-PROTO-1, R-PROTO-10, R-RUST-3), decision log K33, K40, K125, K139, K141.

## 0. Read this first

### 0.1 Result per item

| # | Item | Status | One-line result |
|---|---|---|---|
| 1 | Experience on a kill | **stub + gate skeleton** | `ExpChangeServer`, `ExpChangeCPPNewWithLog`, `MakeRecvUserExpServer` are empty stubs. `RecvUserExpServer` keeps its eligibility gates (the level rule is there) but the amount, share and multiplier arithmetic is stripped |
| 2 | Death penalty | **not in the client** | `ExpLoseMMOObjectNative` is the loss of *crafting* experience, not the death penalty. `Regene` is a stub. The death handler keeps kill-credit gates only |
| 3 | Level-up effects | **verified from body + 2 captured vectors** (points); level-up body itself is a stub | free stat points = `3·L + 7` (L ≤ 60) or `5·L − 113` (L > 60); free skill points = `2·L − 18` (L ≥ 10) |
| 4 | Regeneration | **verified from body**; tick driver not in the client | `HPTimeChange` body is complete: standing MP, standing HP (flag or item proc only), sitting HP and MP, the low-mana rule, item procs, low-HP set-item triggers |
| 5 | Loot | **verified from body** (owner, box type, gold, 12 slots, group lottery, drop caps, rune slots); box life and rights duration are Blueprint | `GiveNpcHaveItem` → drop generator 0x1457921B0 is complete. `RobItem*` is inventory removal, not loot |
| 6 | Sell and buy price | **verified from body** (sell, sell check, repair, reset cost); `ServerSellinItemNative` is a stub | sell unit = `BuyPrice / 5` plus `ItemSellPercent` % with premium; `SellPrice == 1` sells at `BuyPrice` |
| 7 | Random generator | **verified from body** | Unreal `FRandomStream` (LCG `seed·0x0BB38435 + 0x3619636B`), two streams per actor |

### 0.2 How the client build treats server functions

A native UFunction entry (`natmap`) is an exec thunk that unpacks the Blueprint stack and calls the C++ body. Three outcomes were found:

1. **Full body** (helpers the client also uses, or shared code): the arithmetic is there.
2. **Stripped to a shared stub.** The thunk calls one of four tiny functions that many unrelated functions share (identical code folding). They are *not* real callees:

| Address | Code | Meaning |
|---|---|---|
| 0x1412B41B0 | `ret` | empty `void` body (Ghidra labels it `?apc_function@detail@asio@@YAX_K@Z`; the label is wrong) |
| 0x1412B4150 | `xor al,al; ret` | `return false` (an earlier pass named it `MMONativePlayer_ScheduleSkillApplyTask`; it is a stub, see 0.5) |
| 0x1412B4120 | `xor eax,eax; ret` | `return 0` |
| 0x140F30870 | `mov al,1; ret` | `return true` |

3. **Partly stripped**: the gates that guard a kept call survive, the arithmetic between them is gone (`RecvUserExpServer`, `OnDeathNative_Implementation`).

### 0.3 Conventions

- `self+0xNNNN` is a byte offset on `MMO_Native_Player` (players, NPCs and monsters are all this class; its vtable is at 0x149E99BE0, and the implementation address of slot +0xD80 occurs once in the image, so no native subclass overrides it).
- A name in `code font` after an offset is the **reflected property name** from the client object dump (`C:/riseonlinepoc/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, class `MMO_Native_Player`, 509 properties). An offset without a reflected property is marked **OPEN** unless its meaning is fixed by a writer that was read (then the writer is named).
- `/` on integers is C signed division, truncating toward zero, unless "unsigned" is written. `trunc_i32(x)` is `cvttsd2si` / `cvttss2si` (truncate toward zero). `f32` and `f64` are stated per operation; a constant is given as decimal and as its bit pattern where it matters.
- `L` = `self+0x1051` `m_bLevel` (u8). `hp` = `+0x1054`, `MaxHp` = `+0x1058`, `mana` = `+0x1060`, `MaxMana` = `+0x1064` (i32 each).
- `m_unitType` (`+0xF00`, enum `UnitType`): 0 `UnitPlayer`, 1 `UnitNPC`, 2 `UnitMonster`, 3 `UnitPet`, 4 `UnitOflinePazar`, 5 `UnitNone`. "is a player" below means `m_unitType == 0`.
- `isDead(u)` = vtable slot 0x1060 = 0x14558B650 = `GetHealth() <= 0`.
- `distance(a, b)` = `MMONativePlayer_GetActorDistance` (0x145608F40), f32, in the unit of the attack-range check (`blockers.md` Batch A).
- `HasActivePremium(u)` = 0x14568C440: `m_bPremiumType (+0x106E) != 0` and `m_iPremiumTime (+0x1070, Unix s) > now`; if the time has passed it switches to the first entry of `PremiumInfoAll` (`+0x1078`, 16-byte entries: `Type` u8 @0, `ActiveServer` u8 @1, `ExpirationDate` @8) whose `ActiveServer` is 0 or the server number (settings `0x14BEEB514`, default 1) and whose expiry is in the future; if none, it clears both fields and returns false.
- `PremiumRow(u)` = the `PREMIUM_ITEM` row keyed by `m_bPremiumType` (`content.premium_type`).
- `ExternalBonus(u, type, value)` = `getExternalBonusValue(BonusGroup = 7, BonusType, MainValue, AcceptDebuffBonus)` = 0x1457C84D0 (body not read here): the title bonuses (king, achievement, battle-point rank, clan rank, grand master) for one `EExternalBonusTypes` value.

### 0.4 Static settings block

Many gates read a block of server settings at 0x14BEEB500–0x14BEEB940 (and 0x14BEEC41C). The block has no reflected names. The values below are the **initial values in the executable**; the official server may send others, so each is `guessed` as an official value and belongs in `content.mechanic_setting` (R-PROTO-10). Names in the left column are descriptions of the use, not Rise names.

| Address | Type | Initial value | Used by |
|---|---|---|---|
| 0x14BEEB510 | i32 | 255 | owner selection: key base for a solo damager (`255 + 100 + player id`) |
| 0x14BEEB57C | f32 | 0.3 (0x3E99999A) | `GetPartyCoinDrop`; gold mode 1 |
| 0x14BEEB660 | i32 | **85** | highest character level: awake switch in `InitMaxExpValue`, stat reset refusal, master-skill gates (agrees with K139) |
| 0x14BEEB698 | u8 | 1 | enables `m_IncreaseDropRateItem` in the drop chance |
| 0x14BEEB69D / 0x14BEEB69E | u8 | 1 / 1 | enable the item HP-regen proc / MP-regen proc |
| 0x14BEEB6A3 / 0x14BEEB6A5 | u8 | 1 / 1 | enable the 10 % / 20 % low-HP set-item triggers |
| 0x14BEEB6A8 / 0x14BEEB6AC | i32 | 5000 / 10000 | chance of the 20 % / 10 % trigger, of 10000 |
| 0x14BEEB6B8 | i32 | **3** | gold mode (1, 2 or 3) |
| 0x14BEEB754 | i32 | 50 | most rewarded kills of the same enemy player in a row (0 = no limit) |
| 0x14BEEB7EC / 0x14BEEB7F0 | i32 | 2000 / 4000 | box-type roll thresholds (5.2) |
| 0x14BEEB7FD | u8 | 1 | enables the premium-only drop gate (`DropPremiumLimit`) |
| 0x14BEEB934 | u8 | 0 | non-zero disables regeneration |
| 0x14BEEC41C | i32 | 36000 | drop gate on a per-player counter (5.3 gate 3) |

### 0.5 Relation to the two sibling documents

`formulas-attack-defence.md` and `formulas-skill-damage.md` were written in parallel from the same executable. Three readings were reached independently here and agree with them (the shared stub 0x1412B4150 is `return false`, not a task scheduler; 0x1457C84D0 sums the external title bonuses for one `EExternalBonusTypes` value; the combat offsets have reflected names such as `m_sTotalHit` `+0x1504` and `m_sTotalAc` `+0x1518`). They are recorded there (`formulas-attack-defence.md` §1.8 and its correction table) and are not repeated.

What this document adds for them:

1. **How a monster's combat fields are filled** (9.2): `InitMonsterInfo` writes `m_sTotalHit` = `NpcTable.m_sDamage`, `m_sTotalAc` = `NpcTable.m_sDefense`, `m_fTotalHitrate` = `m_sHitRate`, `m_fTotalEvasionrate` = `m_sEvadeRate`, the six resistances and the seven weapon resistances from the same-named columns. `m_sAttack` is not copied.
2. **How the random streams are seeded** (7), which `formulas-skill-damage.md` §3 lists as open.
3. The `EExternalBonusTypes` values used here: 22 `EarnedDropGold`, 23 `MonsterXp`, 24 `GatheringXp`, 25 `CraftingXp`.

---

## 1. Experience on a kill

### 1.1 Functions

| UFunction (parameters from the dump) | Thunk | Body | Result |
|---|---|---|---|
| `ExpChangeServer(iExp: i64, bIsBonusReward: bool, isSitting: bool, logProcessType: EExpChangeProcessTye, pTarget)` | 0x14551F6D0 | 0x1412B41B0 | **stub** (`ret`) |
| `ExpChangeCPPNewWithLog(bIsLog, OperationType, pTarget, OperationName, ProcessSerial, iExp: i64, bIsBonusReward, isSitting)` | 0x14551F2A0 | 0x1412B41B0 | **stub** |
| `MakeRecvUserExpServer(iNpcExp: i32, iNpcLoyalty: i32, iNpcActionPoints: i32)` | 0x14550CF00 | 0x1412B41B0 | **stub** |
| `RecvUserExpServer(pNpc, iDamage: i32, iTotalDamage: i32, iNpcExp: i32, iNpcLoyalty: i32, iNpcActionPoint: i32)` | 0x145559040 | 0x1457ABA90 | **partial**: gates only |
| `LevelChangeJump(Level: u8)` | 0x145549080 | 0x1412B41B0 | **stub** |
| `InitMaxExpValue(PlayerLevel: u8, PlayerAwakeLevel: u8)` | 0x1455405C0 | 0x145797690 | verified |
| `ChangeExpClinet(iExp: i64)` (s2c) | 0x14550D3A0 | vtable+0xCB0 = 0x14577C500 | verified: only raises the Blueprint event `OnChangeExpClinet(iExpValue)`; no native state change |
| `UpdateExpClinet(iExp: i64)` (s2c) | 0x145576DB0 | vtable+0xCA8 = 0x1457C4820 | verified: **sets** the experience |
| `ChangePlayerLvlClinet(Level, AwakeLevel, newPoints, newSkillPointFree, exp, newExp)` (s2c) | — | 0x14577C790 | verified |

### 1.2 What `RecvUserExpServer` still shows (0x1457ABA90)

`self` is the receiving player; it is called once per damager with that damager's own damage and the monster's total damage.

```
fn recv_user_exp(self, npc, damage: i32, total_damage: i32, npc_exp: i32, npc_loyalty: i32, npc_action_point: i32):
    if npc is null or not valid: return
    if !(npc_exp > 0 || npc_loyalty > 0 || npc_action_point > 0): return
    if !(damage > 0 && total_damage > 0): return
    if self.m_unitType != 0: return                               // players only
    if self.PartID (+0x1008, i32) < 0:                            // not in a party
        if distance(self, npc) > 50.0: return                     // f32 constant 50.0
        isDead(self)                                              // result unused: everything after it is stripped
    else:
        members = party_members(self)                             // 0x14578C330
        for m in members:                                         // pass 1 (stripped body: count / level sum)
            if m valid && !isDead(m) && (npc.m_sMaxXPDropLevel < 1 || m.m_bLevel <= npc.m_sMaxXPDropLevel):
                distance(m, npc)                                  // result unused: the range test and the sums are stripped
        for m in members:                                         // pass 2 (stripped body: the payout)
            if !isDead(m) && (npc.m_sMaxXPDropLevel < 1 || m.m_bLevel <= npc.m_sMaxXPDropLevel):
                distance(m, npc)
```

Verified from this body:

- **The level-difference rule is a column of the monster.** `npc+0x1398` is `m_sMaxXPDropLevel`, filled from `NpcTable.m_sMaxXPDropLevel` (9.2) = `content.npc_stat.maximum_experience_drop_level`. A member takes part only if the column is below 1 **or** the member's level is not above it. This changes that column's status from "guessed (name)" to verified in meaning. It is the rule that gives a level 57 or 82 character nothing from a low monster: with the column set to any value from 1 to 56, the level 57 character is excluded. The solo branch shows no such test because the code after `isDead` is stripped; the party branch keeps it because it guards a kept call.
- A solo player must stand within **50.0** of the monster. In a party there is no range test on the caller; each member is tested on its own (the compare after the kept `distance` call is stripped, so the party range is **OPEN**; every other reward range in the client is 50.0, see 5).
- The parameters are `i32`. The table columns `m_iExp`, `m_iLoyalty` are `f32`. The conversion is done by the stripped caller. The monster's money goes float → i32 by **truncation** in `InitMonsterInfo` (9.2); the same for experience is likely but **OPEN** (not in the client).
- Dead members get nothing.

Not in the client (**OPEN**, with the read each needs):

| Point | Next read |
|---|---|
| Share per damager (`damage` against `total_damage`), solo amount | a kill by two solo characters with known damage, reading both `ChangeExpClinet` deltas |
| Party pool, per-member share, party range | a party kill capture (Phase 6 observation) |
| Level bonus or malus between player and monster other than the column | kills of three monsters with different level distance by one character |
| Multiplier order (premium, clan, title, item, rune, event) | one kill with and without a premium, same monster |
| Effect of `isSitting` and `bIsBonusReward` on `ExpChangeServer` | a kill credited while sitting (party member) |
| Value of `maximum_experience_drop_level` per monster | the lowest-level character that still gets experience from that monster; or the GM drop window |

### 1.3 Multiplier inputs that exist (names only; arithmetic stripped)

`m_bDisableExpGain` (`+0xFA5`, set by `Server_SetDisableXPGain`), `m_sExpGainAmount` (`+0x1558`), `m_bItemExpGainAmount` (`+0x14B5`), `m_TotalXPBonus` (`+0x14A4`), `m_IncreaseXPPartyMemberRate` (`+0x13F0`), `ClanBonuses.XPBonusValue` / `XPBonusPercent` (`+0x1E30`, `+0x1E34`), `ExternalBonus` type 23 `MonsterXp`, rune slot type `EXPBONUS` (17), and the premium percentage by level:

`GetPremiumProperty(u, 6)` (0x14578CD20, verified) = `sPercent` of the first `PREMIUM_ITEM_EXP` row with `Type == m_bPremiumType` and `MinLevel <= L <= MaxLevel`, else 0; 0 without an active premium. Rows (`content.premium_exp`): type 2 gives 300 (L 1–30), 250 (31–50), 200 (51–60), 150 (61–75), 70 (76–85).

The only experience bonus arithmetic that survived is the **crafting** one. It shows Rise's stacking style (every bonus is a percentage of the **base**, added; nothing compounds). It is not the monster formula.

```
fn final_earn_exp_by_crafting(u, n_exp: i64) -> i64:                 // getFinalEarnExpByCrafting 0x14557E890 -> 0x1457CA030
    total = n_exp
    p = HasActivePremium(u) ? (u16) PremiumRow(u).CraftingMixExpBonusPercent : 0
    if p != 0: total = (p * n_exp) / 100 + n_exp                      // i64 signed division
    e = ExternalBonus(u, 25 /*CraftingXp*/, (i32) n_exp);  if e != 0: total += e      // a flat amount
    s = u.u16[+0x12AA];  if s > 100: total += ((s - 100) * n_exp) / 100               // out-parameter name: stcSkillBonus
    r = u.i32[+0xB8C];   if r > 0:   total += (r * n_exp) / 100                       // out-parameter name: stcRuneBonus
    g = game_state.i32[+0x3B4]; if g > 0: total += (g * n_exp) / 100                  // out-parameter name: stcServerBonus
    return total
```

### 1.4 The experience counter and the level table (verified)

- Current experience: `self+0x10C8` (u64; written by `UpdateExpClinet` and `ChangePlayerLvlClinet`). Level maximum: `self+0x11F8` (u64; the client's own log text calls it `m_iMaxExp`). Texts `ExpText` (`+0x11E8`), `MaxExpText` (`+0x1200`) are `%llu` renderings.
- **`UpdateExpClinet(iExp)` carries the absolute new experience; `ChangeExpClinet(iExp)` carries a signed delta** that only feeds the Blueprint event (floating text, log). This settles the open point of R3-09.
- `InitMaxExpValue(level, awake)` (0x145797690):

```
if level == settings.max_level (85) && awake != 0:
    row = GetCharacterAwakeLevelData(awake)            // content.awake_level
    if row found && row.MainCharacterLevel == level && row.AwakeCharacterLevel == awake: max = row.NeedMaxXP
if max not set:
    max = wtoll(LEVEL_UP[self.m_bLevel].MaxExp)        // content.level_exp, keyed by the actor's level field
if max == 0: log "PROBLEM!! InitMaxExpValue(%d,%d) ..." and keep 0
self.m_iMaxExp = max
```

- **At the last level** the level stays 85 and progression continues on the **awake level** (`m_bAwakeLevel`, `+0x1052`): the maximum then comes from `content.awake_level.need_maximum_experience`. With awake level 0 at level 85 the maximum is `LEVEL_UP[85]`. Rows 86–100 of `LEVEL_UP` would be read only by a character whose level field exceeds 85, which the cap prevents.
- `ChangePlayerLvlClinet` (0x14577C790) writes, in this order: `m_bLevel`, `m_bAwakeLevel`, `sPoints` (`+0x1284`, i32) = `newPoints`, the free skill points (`+0x30DC`, u8) = `newSkillPointFree`, experience (`+0x10C8`) = `exp`, `ExpText`, then `InitMaxExpValue`, then the Blueprint event. All values are **absolute** (totals after the level-up), none is a delta. It does not touch HP or MP.
- The level-up loop itself (subtracting `MaxExp`, carrying the rest) is server code and is **not in the client**: `LevelChangeJump` is a stub. `content.level_exp` documents that the counter restarts per level (captured: 16,994,247 of 53,177,947 at level 57).

Worked examples (real rows):

| Input | Output |
|---|---|
| level 57, awake 0 | `m_iMaxExp` = 53,177,947 (`LEVEL_UP[57]`) |
| level 82, awake 0 | 5,532,899,200 |
| level 85, awake 0 | 7,987,211,031 (`LEVEL_UP[85]`) |
| level 85, awake 1 | 8,865,804,244 (`awake_level` row 1) |

Replaces: nothing guessed was in use for the amount. It confirms `npc_stat.maximum_experience_drop_level` and corrects the reading "zero experience needs the on-screen option" of R3-09 (`m_bDisableExpGain` exists, but the column rule is enough).

---

## 2. Death penalty

**Status: not in the client.**

- **`ExpLoseMMOObjectNative(CraftType: CraftSytemType, newExp: i64, OperationName)`** (0x14551F890 → 0x145785600) is the loss of **crafting / gathering experience**, not the death penalty:

```
if CraftType < PlayerCraftArray.Num:                      // +0x1DF0, 24-byte PlayerCraftInfo {cType @0, cXP: i64 @8, TimeDuration: i64 @16}
    e = PlayerCraftArray[CraftType]
    e.cXP = (newExp <= e.cXP) ? e.cXP - newExp : 0        // floor 0
    notify the HUD (CraftType, -newExp, e.cXP)
```

- **`ExpChangeMMOObjectNative(CraftType, newExp, OperationName)`** (0x14551F570 → 0x145785540): if the actor is valid, `isCloseSavedb (+0xDAD) == 0`, `IsGameStarPlayer (+0xF40) != 0` and `CraftType < Num`: `cXP += newExp` (no cap here), sets two dirty bytes (`+0xA9C`, `+0xCB4`), notifies the HUD.
- `Regene(regene_type, MagicId)` (0x145559590) is a stub (`return true`).
- That a loss exists is shown only by data: `PREMIUM_ITEM.ExpRestorePercent` (`GetPremiumProperty(u, 0)`; 50 for types 1, 2, 3, 5, 200, 201; 80 for type 4; 90 for type 6; 0 without premium). What it restores, when, and the loss itself are **OPEN**.
- `ZoneInfo` (`m_bZone`, `+0xF48`) has the flags a rule could use (`ZF_WarZone`, `ZF_PkZone`, `ZF_PkEventZone`, `ZF_EventZone`, `m_PvpCoinDrop`); no body reads them for an experience loss.

What the death handler keeps (`OnDeathNative_Implementation(self = victim, pAttacker, DamegeHigger)`, vtable+0xE28 = 0x1457A2840) is kill credit, not a penalty:

- If the victim is not a player and `DamegeHigger` is valid, the rewarded actor is `DamegeHigger` (the loot owner of 5.1), else `pAttacker`.
- Victim is a player, attacker is a player: `attacker+0x1DE8` holds the last victim's player id (`+0xDD0`), `attacker+0x1DEC` the count of consecutive kills of that same victim (1 on a new victim). If the setting 0x14BEEB754 (50) is non-zero and the count exceeds it, the attacker gets the text "You didn't get any kill rewards, you just reached the limit of killing the same enemy periodically." and no reward. Otherwise party members of the attacker within **60** of the victim and alive take part in the (stripped) reward; the range is **100** in a dungeon room (`CurrentRomType (+0xFA4) == 4`; the code also asks for the actor's `Role` byte `+0x168 == 3`, which always holds on a server), and two attacker counters rise (`+0xF30`; `+0xF38` when `QuestAreaType == 1`). The victim's counters `+0xF34` (and `+0xF3C` in such an area) rise in both cases. The four counters have no reflected name (**OPEN**).
- Victim is a monster: `m_sQuestTaskupType` (`+0x13A0`) 0 `DefaultTaskUp` credits the party of `DamegeHigger` (same 60 / 100 range, alive); 1 `EveryDamagedUser` credits every damager of the damage list and their party members in range.

Next read for the penalty: one PvE death and one PvP death of a character with known experience, reading `ChangeExpClinet` / `UpdateExpClinet` after the death and after each revive option; the same with a premium.

Replaces: no guessed formula was registered. `hdko-npc-ai.md` §6 "credit goes to the last hitter" is superseded by 5.1 (Rise credits by the damage list).

---

## 3. Level-up effects

**Status: point totals verified from the reset bodies and confirmed by both captured characters; the level-up function itself is a stub** (`LevelChangeJump`), so whether HP and MP are refilled is not in the client: the official recording of 2026-12-22 shows HP filled to the old maximum and one level per gain; MP is **OPEN** (the client's level-up record handler does not touch them, 1.4).

### 3.1 Free stat points (from `AllPointChange`, 0x145509A30 → 0x145776F20)

```
sPoints: i32 = L * 2 + 7 + L                 // = 3·L + 7
if L > 60: sPoints = L * 4 - 113 + L         // = 5·L − 113    (0x3C < L; -0x71)
```

So a character has 10 points at level 1, gains **3 per level up to level 60** and **5 per level above 60**. A full reset sets the five base stats (`m_bStrStats … m_bChaStats`, `+0x12CC … +0x12D0`, u8) to the class values and `sPoints` to this total:

| Class category (`g_CLASS_CATEGORY_TABLE[class % 100]` @0x149E9AE27) | STR | STA | DEX | INT | CHA | Sum |
|---|---|---|---|---|---|---|
| 1 (warrior line) | 70 | 70 | 60 | 50 | 40 | 290 |
| 2 (rogue line) | 60 | 55 | 70 | 55 | 50 | 290 |
| 3 (mage line) | 50 | 40 | 50 | 80 | 70 | 290 |
| 4 (priest line) | 50 | 60 | 55 | 75 | 50 | 290 |

(The stores are `0x323C4646`+`0x28`, `0x3746373C`+`0x32`, `0x50322832`+`0x46`, `0x4B373C32`+`0x32`, little-endian from `+0x12CC`. The decompiler's alternative category values 5–12 never occur in the table.)

**Test vectors (captured, `observation-offline.md` §1.1; both class 112, category 4):**

| Character | Base stats captured | Points spent above the class values | Formula |
|---|---|---|---|
| P57 | 228, 60, 55, 75, 50 | 228 − 50 = **178** | 3·57 + 7 = **178** ✓ |
| P82 | 255, 152, 55, 75, 50 | (255 − 50) + (152 − 60) = **297** | 5·82 − 113 = **297** ✓ |

The untouched stats equal the class values exactly (DEX 55, INT 75, CHA 50). More values: level 1 → 10, 10 → 37, 60 → 187, 61 → 192, 85 → 312.

Gates of the reset, in order (result code sent with `AllPointChangeClinet(succes, newTotalPoint, byStr, bySta, byDex, byInt, byCha)`): reset disabled for the character (`+0x2D89`) or globally, death-match or snow-war mode → 5; any equipped item (40 equipment slots) whose table row has a non-zero `ReqStr`, `ReqSta`, `ReqDex`, `ReqIntel` or `ReqCha` → 1; `L > settings.max_level` → 2; payment refused → 4; success → 0.

### 3.2 Free skill points (from `AllSkillPointChange`, 0x145509CE0 → 0x145777380)

```
if L < 10: all ten skill-point bytes (+0x30DC … +0x30E5) = 0
else:      free (+0x30DC, u8) = L * 2 - 18          // = 2·(L − 9), u8 arithmetic
           the eight category bytes +0x30DD … +0x30E4 = 0
```

So **2 skill points per level from level 10**: level 10 → 2, 57 → 96, 82 → 146, 85 → 152. The reset runs only if some category holds points or the free byte is 0, and (unless free) the payment succeeds; it also clears the id of every `SkillShortCut` entry.

**Correction (2026-12-14, G-P3-73, the accessors; `blockers.md` G-P3-73).** The skill points are one `u8` array of 11 entries: `GetSkillPoint(index)` `0x1455386D0` returns `pawn[0x30DC + index]` for `index < 11` and `SetSkillPoint` `0x1455716F0` writes it, so the array is `+0x30DC … +0x30E6`: index 0 the unspent points (`+0x30DC` above), indices 5 to 8 the categories of `SkillPointCategory` (`+0x30E1 … +0x30E4`; `+0x30E3` index 7, `+0x30E4` index 8, the counters of `HpChange`'s passives, `fsd` §7.4). The character's `skill_point{index}` is the entry of that index. The "eight category bytes `+0x30DD … +0x30E4`" above were read one entry off; which entries this body clears was not read again.

### 3.3 Cost of a reset (same for both; 0x1457CAE90 stats, 0x1457CAA90 skills)

```
if L < 45: return 0
if HasActivePremium(u) && PremiumRow(u).FreeStatRedistribution == 1: return 0      // FreeSkillRedistribution for skills
for e in u.PremiumInfoAll: if PREMIUM_ITEM[e.Type].FreeStatRedistribution == 1: return 0
c: i32 = trunc_i32(powf((f32)L * 2.5f, 3.2f))          // 3.2f = 0x404CCCCD
if L >= 60: c = trunc_i32((f32)c * 1.6f)
return max(c, 0)
```

Examples (computed with a double `pow`; the port must use `f32::powf` and may differ by 1): L 44 → 0; L 45 → 3,661,745; L 59 → 8,712,335; L 60 → 14,709,981; L 82 → 39,969,844. The payment step (0x1457CCC30) first looks for inventory item 810410600 (0x304DE268) with a usable flag and consumes one instead of gold; the gold deduction itself is stripped (**OPEN**: whether the server takes exactly `c`).

Replaces: the open point "points per level" of R3-09 (`blockers.md`).

---

## 4. Regeneration

**Status: verified from the body.** `HPTimeChange()` (thunk 0x14553F480 → body 0x145794D80) is one regeneration tick for one player. `IsHPRegeneration` is unrelated to it (4.4).

### 4.1 The tick

```
fn hp_time_change(u):
    if u not valid || u.isCloseSavedb (+0xDAD) || a global shutdown flag is set: return
    u.qword[+0x15C0] = now                                  // last-tick stamp; SetHPLastTimeNormalNow (0x1457BD460) writes the same field
    if isDead(u): return
    if settings.byte[0x14BEEB934] != 0 || g_bSnowWarModeActive: return

    mp_pct: i32 = 100;  hp_pct: i32 = 100;  hp_proc = false

    // (1) item HP-regeneration proc
    if u.m_IncreaseHPRegenSuccessRate (+0x13D0) > 0 && u.m_IncreaseHPRegen (+0x13D4) > 0 && settings.byte[0x14BEEB69D] != 0:
        if RandRange(u.stream_a, 1, 10000) <= u.m_IncreaseHPRegenSuccessRate:
            hp_proc = true;  hp_pct = u.m_IncreaseHPRegen + 100

    low_hp_triggers(u)                                      // 4.3

    // (2) item MP-regeneration proc
    if u.m_IncreaseMPRegenSuccessRate (+0x13DC) > 0 && u.m_IncreaseMPRegen (+0x13E0) > 0 && settings.byte[0x14BEEB69E] != 0:
        if RandRange(u.stream_a, 1, 10000) <= u.m_IncreaseMPRegenSuccessRate:
            mp_pct = u.m_IncreaseMPRegen + 100

    // (3) low-mana rule; it overwrites (2)
    if u.PlayerClass (+0x1296) in {110, 210, 255} && u.mana < (u.MaxMana * 30) / 100:
        mp_pct = 120
    mp_pct += u.m_bManaRecPercent (+0x1570)

    match u.m_bResHpType (+0xEF0):
      0 /* STANDING */:
        if u.i32[+0xEFC] == 0 && u.MaxMana != u.mana:
            MSpChange(u, (trunc_i32((L * (1.0/300.0) + 0.2) * L + 3.2) * mp_pct) / 100)        // f64
        if u.OturmadanDoldur (+0xEF9) || hp_proc:
            HpChange(u, ((trunc_i32((L * (1.0/30.0) + 1.0) * L) + 3) * hp_pct) / 100)          // f64
      1 /* SITDOWN */:
        if u.m_bAuthority (+0x106C) == 0:
            HpChange(u, u.MaxHp);  MSpChange(u, u.MaxMana)
        else:
            if u.MaxHp != u.hp:
                HpChange(u, trunc_i32(((L * (1.0/30.0) + 1.0) * L + 3.0 + (f64)u.u16[+0x12A6])
                                      * (f64)hp_pct * 0.01 * (f64)u.i32[+0xAD8]) / 100)
            if u.MaxMana == u.mana: return
            MSpChange(u, ((((u.u16[+0x12A8] + 3 + (u.MaxMana * 5) / (L + 29)) * mp_pct) / 100) * u.i32[+0xADC]) / 100)
      _ : nothing            // DEAD 2, IS_MINING 3, IS_WOOD 4, IS_FISH 5, IS_FARM 6–10
```

Exact types and constants: `L` is zero-extended to i32 and converted to **f64**; the constants are f64 `1/300` = 0x3F6B4E81B4E81B4F (0.0033333333333333335), `0.2` = 0x3FC999999999999A, `3.2` = 0x400999999999999A, `1/30` = 0x3FA1111111111111, `1.0`, `3.0`, `0.01` = 0x3F847AE147AE147B. Each product follows the order written (multiply by the constant, add, multiply by `L`, add). All `/ 100` are i32 signed divisions after the truncation; `(MaxMana * 5) / (L + 29)` is an i32 signed division. The standing HP form adds the 3 **after** truncation; the sitting HP form adds 3.0 **before** it.

`MSpChange(u, amount)` (0x14577C690): nothing if `amount == 0`; `new = mana + amount`; below 0 → 0; above `MaxMana` → `MaxMana`; if the stored value changed, the mana update is sent. `HpChange(u, amount, attacker = null, …)` (0x1457A61B0, the general HP function, owned by the attack document): for a positive amount it refuses a dead unit, caps the amount at 200,000, turns the heal into damage if `m_bIsUndead` (`+0x1578`), and clamps the result to `MaxHp`.

### 4.2 Fields

| Offset | Name | Meaning in the tick |
|---|---|---|
| `+0xEF0` | `m_bResHpType` (`PlayerResHpType`) | 0 standing, 1 sitting; any other stance stops regeneration |
| `+0xEF9` | `OturmadanDoldur` (bool; "fill without sitting") | allows standing HP regeneration |
| `+0xEFC` | **OPEN** (i32, no reflected name; no writer read) | non-zero stops standing MP regeneration |
| `+0x106C` | `m_bAuthority` (u8) | 0 = full refill when sitting (the same value makes `HpChange` ignore damage) |
| `+0x12A6`, `+0x12A8` | **OPEN** (u16 each, no reflected name, no writer found) | flat bonus to sitting HP / sitting MP |
| `+0xAD8`, `+0xADC` | **OPEN name** (i32 each); meaning fixed by use: percentage applied to sitting HP / sitting MP | constructor writes 100 to both (`mov r14d, 0x64` @0x14576C2C3); the only other writer (0x1456224E2, player branch) writes 100 again. Treat as 100 |
| `+0x13CC…+0x13E0` | `m_IncreaseHPRegenValue`, `…HPRegenSuccessRate`, `…HPRegen`, `…MPRegenValue`, `…MPRegenSuccessRate`, `…MPRegen` | item terms; the names match the `SET_ITEMS` columns `IncHPRegenValue`, `IncHPRegenSuccessRate`, `IncHPRegenRate` (the code that fills them was not read) |
| `+0x1570` | `m_bManaRecPercent` | added to the MP percentage |
| `+0x15C0` | last-tick stamp (qword; writers: this function and `SetHPLastTimeNormalNow`) | **never read** by any code in the client |

### 4.3 Low-HP set-item triggers (0x145794790, called inside the tick)

`now` = Unix seconds (i32 @0x14C48CD88). Nothing happens if the unit is dead or `m_isBlinking (+0xED6) == 4`.

```
fired = false
// 20 % block
if now - u.i32[+0xEC8] >= 60 && settings.byte[0x14BEEB6A5] != 0
   && (u.m_iHpRegenSetItem20Skill (+0x144C) > 0 || u.m_IncreaseHPRegenValue (+0x13CC) > 0)
   && u.m_LastHPUnderPercent20Time (+0x1448) > 0 && now - u.m_LastHPUnderPercent20Time > 3:
    c = settings.i32[0x14BEEB6A8]                                  // 5000
    if c == 10000 || RandRange(u.stream_a, 0, 10000) < c:          // strict <, range 0..10000
        if u.m_IncreaseHPRegenValue > 0: HpChange(u, u.m_IncreaseHPRegenValue, attacker = u)      // text "… HP recovered due to your health being below 20% for more than 3 seconds."
        if u.m_iHpRegenSetItem20Skill > 0: ExecuteSkill(u, u.m_iHpRegenSetItem20Skill, target = u)
        fired = true;  u.m_LastHPUnderPercent20Time = 0
    u.i32[+0xEC8] = now                                            // stamped whether or not the roll passed
// 10 % block
if now - u.i32[+0xECC] >= 30 && !fired && settings.byte[0x14BEEB6A3] != 0
   && u.m_iHpRegenSetItem10Skill (+0x1454) > 0
   && u.m_LastHPUnderPercent10Time (+0x1450) > 0 && now - u.m_LastHPUnderPercent10Time > 3:
    c = settings.i32[0x14BEEB6AC]                                  // 10000
    if c == 10000 || RandRange(u.stream_a, 0, 10000) <= c:         // <= here
        ExecuteSkill(u, u.m_iHpRegenSetItem10Skill, target = u);  u.m_LastHPUnderPercent10Time = 0
    u.i32[+0xECC] = now
```

The two "under N %" stamps are written by `HpChange` when HP crosses 20 % / 10 % of the maximum (set to `now` when it falls below and the stamp is 0; cleared when it is back above); that code runs only for class numbers ending in 06, 08, 10, 12 at level 60 or more and with an attacker. `+0xEC8` and `+0xECC` have no reflected name (meaning fixed by this function: last attempt times).

### 4.4 The gate, the interval and what blocks it

- **`IsHPRegeneration()`** (0x145543630, inline) returns `self.i32[+0xF14] in {180, 181, 251, 252}`. `+0xF14` is the NPC **family type** (`NpcTable.m_byFamilyType`, 9.2). It is a property of four NPC families, not a stance gate of a player and not used by `HPTimeChange`. The same families 180, 181, 252 are the ones that never drop a box (5.1).
- **Interval: not in the client.** `HPTimeChange` has no native caller (only its exec thunk), the vtable slot of `OnNativeTick` (+0xE68) is the empty stub, no extracted Blueprint name table references `HPTimeChange`, and the stamp `+0x15C0` is never read. The driver is server code. The interval stays the observed value (about 5 s, `guessed-values.md`). **OPEN**; next read: more ticks in a capture, sitting included.
- Blocks, all verified: dead; the settings byte 0x14BEEB934; snow-war mode; a stance other than standing or sitting; for standing MP the field `+0xEFC`; full MP or HP (the write is skipped). **Combat does not block the tick.** Damage ends sitting instead: `HpChange` sets `m_bResHpType` from 1 or 2 back to 0 when a damage is applied (attack document).

### 4.5 Worked examples (test vectors)

| Case | Inputs | Result |
|---|---|---|
| Standing MP, captured P57 | L 57, pct 100 | (57·(1/300) + 0.2)·57 + 3.2 = 25.43 → **25** ✓ (captured +25) |
| Standing MP, captured P82 | L 82, pct 100 | 42.0133 → **42** ✓ (captured +42) |
| Standing MP, low-mana rule | L 60, class 110, mana < 30 % | 27.2 → 27; 27·120/100 = **32** |
| Standing MP, other levels | L 1 / 10 / 85 | **3** / **5** / **44** |
| Standing HP, no flag, no proc | any | **no HP change** ✓ (captured: none) |
| Standing HP with `OturmadanDoldur` | L 57 | trunc(165.3) + 3 = **168** |
| Standing HP with proc `m_IncreaseHPRegen` 20 | L 57 | 168·120/100 = **201** |
| Sitting HP | L 57, bonus 0, rates 100 | trunc(168.3 · 100 · 0.01 · 100) / 100 = **168**; L 82 → **309** |
| Sitting MP | L 57, `MaxMana` 1914 | (0 + 3 + 9570/86 = 111) = 114 → **114** |
| Sitting MP | L 82, `MaxMana` 3336 | 3 + 16680/111 = 153 → **153**; with pct 120 → **183** |

The captured standing formula `((L·(1 + L/60.0) + 1)·0.2) + 3` is algebraically the same expression; the port uses the body's order of operations.

Replaces: `guessed-values.md` rows "MP regeneration while standing" (now verified from the body for every class, with the percentage terms) and "No HP regeneration while standing" (verified, with the two exceptions); `hdko-magic-engine.md` §8 Task 29 (the mage low-mana rule is Rise's: classes 110, 210, 255, below 30 %, 120 %). The row "Regeneration tick interval 5 s" stays guessed.

---

## 5. Loot

**Status: verified from the bodies**, except what the `DropBox_C` Blueprint does (5.5).

### 5.1 The death of a monster and the loot owner

`ChangeHp(SetHp, pTarget, isRemoveStealth, IsDot, IsPvpZehir)` (0x14577C5F0) calls the player `HpChange` for a player and **0x1457A0400** for anything else. That function:

1. Clamps the amount to ±200,000, applies it (floor 0, ceiling `MaxHp`).
2. For a damaging player attacker: weapon wear (`ItemWoreOut(attacker, 1, −amount)`, skipped for a DoT) and **adds the damage to the damage list** (0x145774810): `npc.i32[+0x1190]` (total) += damage; the entry of that attacker in the map at `+0x1140` (20-byte entries: weak reference @0, damage i32 @8) += damage, created if absent.
3. At HP ≤ 0, once (an atomic flag at `+0x32B0`): picks the **loot owner** (below), then, if `npc.i32[+0xF2C] >= 0`, an owner exists and the family (`+0xF14`) is not 180, 181 or 252, generates the drops (5.3) and raises the Blueprint event `OnNpcDropBoxSpawn(BoxType = npc.i32[+0xF2C], Itembox, DropItems, DropLocation, pBoxPlayer = owner, LootPlayerList)`; then `OnDeathNative(pAttacker, DamegeHigger = owner)`.

`+0xF2C` is written from **`NpcTable.m_iItem`** (9.2) and is used as the **box mode**, not as a drop-table key:

| `m_iItem` | Behaviour |
|---|---|
| < 0 | no drops |
| 0 | one roll for the owner; `LootPlayerList` = the owner alone, or the members of the owner's party; `DropItems` = the roll |
| > 0 | one separate roll **per player** found around the corpse (0x14578D330, radius argument 60000.0f); the rolls go into `Itembox` (map: player id `+0xDD0` → list), which the box holds as `PlayerSpecialItem` |

Box location: the monster's location moved toward the owner by `PawnBoundSize (+0xCC8, f32) + 50.0`, and +25.0 in height when the ground probe (0x145786610) fails.

**Owner selection** (0x145787800, `(npc, last_attacker)`), under the damage-list lock. The mode is `m_BoxDropType` (`+0xF0C`, 5.2); it is forced to 0 unless the runtime flag 0x14C48DF4C and `npc.byte[+0xF88]` are both non-zero.

| Mode | Rule |
|---|---|
| 0 | Solo damager (`PartID < 0`): candidate with its own damage, **no range test**. Party damager: only if `distance(npc, member) <= 50.0`; its damage is added to its party's sum. The winner is the largest value among solo damages and party sums (`>=`, so a later equal entry wins); for a party the owner is the member with the largest own damage |
| 1 | Every damager within 50.0 is grouped (party id, or `255 + 100 + player id` when solo). The owner is drawn **uniformly** among all members of all groups: index = `trunc_i32(frac(npc.stream_a) × count)` |
| 2 | As 1, but a solo damager, and a group, counts only with damage ≥ `(max(AIHpTurnMax (+0x1042), 1) × MaxHp × 5) / 100` |
| 4 | By clan (`ClanID`, `+0xFFC`, ≥ 0), damagers within 50.0: the clan with the largest damage sum wins; owner = its member with the largest own damage |
| 5 | As 4, and a damager counts only if `last_attacker` is invalid or of the same nation |
| 6 | The last attacker |
| 8 | Lottery over 10,000 cells: for each member of each group (as mode 1), cells = `max(1, trunc_i32((f32)damage × (f32)(max(AIHpTurnMax, 1) × MaxHp) × 0.01f))`, filled until 10,000 cells or 254 candidates; then up to 5 draws `cell = trunc_i32(frac(npc.stream_a) × filled)`, the first drawn candidate that is valid and within 50.0 wins; else the last attacker. **As written the cell count multiplies damage by the total HP** (it is not a share), so the first candidate normally fills the whole table; copy it as written and flag it (`guessed` intent) |
| 3, 7 | no case: the owner stays empty |

Nothing here looks at who dealt the last hit except modes 5, 6 and the fallback of 8.

### 5.2 Box drop type (0x145798030, called by `InitMonsterInfo` and `SetNpcTable`)

```
m_BoxDropType (+0xF0C, u8) = 0
if runtime flag 0x14C48DF4C != 0:
    match npc.i32[+0xF1C]:                               // = NpcTable.m_byTitle (9.2)
      0, 1, 2, 4, 5, 6, 8: m_BoxDropType = that value
      3: r = RandRange(npc.stream_b, 1, 10000)
         m_BoxDropType = (r <= 2000) ? 0 : ((r > 2000 + 4000) ? 2 : 1)          // settings 0x14BEEB7EC, 0x14BEEB7F0
      7: m_BoxDropType = RandRange(npc.stream_b, 1, 2)
```

So `content.npc_stat.box_drop_type` is derived from `title` at spawn; the value sent in `InitNpcClinet` is this result.

### 5.3 The drop generator (`GiveNpcHaveItem(HiggerPlayer, DropList)` 0x14553E2C0 → 0x1457921B0)

Signature: `(npc, looter, out: TArray<NpcItemDropList>)`. `NpcItemDropList` (84 bytes): `ItemId` i32 @0, `Count` i32 @4, `Drutaion` i32 @8 (duration), `ItemExpiration` i32 @0xC, `ItemFlage` u8 @0x10, `DropRuins` (`ItemRuinSlot`, 4 × 16-byte `RuinSlotDetails`) @0x14.

The function keeps **one mutable record `cur`** of that type, zero at the start, and pushes copies of it. A field that a later slot does not set keeps the value of an earlier slot (written out below).

**Gates, in order**

1. `looter` null or invalid → return. Global flag word 0x14C48DF38 bit 18 set → return.
2. Premium-only monster: if settings byte 0x14BEEB7FD ≠ 0 and `npc.DropPremiumLimit` (`+0xFA8`, array of u8 premium types) is not empty: return unless `HasActivePremium(looter)` and some entry of `looter.PremiumInfoAll` has a `Type` in that list.
3. If settings 0x14BEEC41C (36000) > 0 and `npc.CurrentRomType (+0xFA4) == 5` (None) and `looter.byte[+0x2C85] == 1` and `looter.i32[+0x2C80] > 36000` → return. Both looter fields have no reflected name; inferred by Phase 4 Task 33: `+0x2C85` the player helper runs, `+0x2C80` the seconds it ran today (the helper window shows them as "{n} / 10:00:00" under Drops).
4. **Reseed the looter's stream A**: `s = A ^ B ^ C ^ D` of a new GUID; `looter.stream_a.InitialSeed = looter.stream_a.Seed = s`.
5. `drop_pct: u16` = `HasActivePremium(looter) ? PremiumRow(looter).DropPercent : 0`.
6. `members` = the looter's party members if `looter.PartID >= 0`, else empty. If the runtime flag 0x14C48DFDA is set and the party is not empty: over the members that are valid, alive and within 50.0 of the monster, `sum += their DropPercent (0 without premium)`, `n += 1`; if `n > 1`: `drop_pct = sum / n` (unsigned).

**Gold** (skipped when flag bit 29 is set)

```
money: i32 = npc.i32[+0xF28]                                // = trunc_i32(NpcTable.m_iMoney), 9.2
if money > 0
   && (npc.m_sMaxGoldDropLevel (+0x1394) < 1 || looter.L <= npc.m_sMaxGoldDropLevel)
   && looter.L <= npc.L + 30:                               // unsigned compare of the two level bytes
    gold: i32 = 0
    match settings.i32[0x14BEEB6B8]:                        // initial value 3
      1: gold = (money * RandRange(npc.stream_b, 70, 100)) / 100
         extra_max = (gold < 51) ? 5 : (money * 5) / 100
         gold += RandRange(npc.stream_b, 1, extra_max)
         if gold > 0 && members not empty:
             (sum_levels, n) = eligible(members)
             if sum_levels != 0 && n != 0: gold += trunc_i32((f32)gold * 0.3f * (f32)n)
      2: gold = (RandRange(npc.stream_b, 70, 100) * money) / 100
         if gold % 10 == 0: gold += RandRange(npc.stream_b, 1, 9)
      3: gold = (RandRange(npc.stream_b, 70, 100) * money) / 100
         if gold > 0:
             if gold > 10: gold += RandRange(npc.stream_b, 1, 9)
             if members not empty:
                 (sum_levels, n) = eligible(members)
                 if sum_levels != 0 && n != 0:
                     f: f32 = {2: 0.56, 3: 0.41, 4: 0.36, 5: 0.31, 6: 0.29, 7: 0.27, 8: 0.24}[n] else 0.0
                     gold += trunc_i32((f32)gold * f * (f32)n)
    gold = min(gold, 32500)                                 // 0x7EF4
    cur.ItemId = 900000000;  cur.Count = max(gold, 0);  push(cur)        // pushed even when Count is 0
```

`eligible(members)`: members that are non-null, valid, within **50.0 of the looter**, alive, with `m_bMerchantState (+0x1D20) == 0`, `byte[+0xF41] == 0` (**OPEN** name) and for which predicate 0x1455F1C10 is false (**OPEN**, not read); `sum_levels` (i16) adds their levels, `n` (u8) counts them. The level sum is only tested against zero.

`GetPartyCoinDrop(iGold, sumOfLevels, PartyUserCount)` (0x145530260 → 0x14578C2E0) is the mode-1 bonus as a helper: returns `iGold` unchanged if `iGold < 1`, `PartID < 0`, `sumOfLevels == 0` or `PartyUserCount == 0`; else `trunc_i32((f32)iGold * 0.3f * (f32)PartyUserCount + (f32)iGold)`.

Facts: the base is the monster's `money` column truncated to an integer; the spread is **70 %–100 %** plus 1–9; a player more than **30 levels above the monster** gets no gold entry at all; the amount is the pool for the whole party (the split among members is done by the consumer and is not in this function: **OPEN**); the pool is capped at **32,500**.

**Items** (skipped when flag bit 30 is set). Table: `KMONSTERITEMTABLE` found by **`npc.i32[+0xF10]` = `NpcTable.m_sSid`** (9.2), i.e. the drop table is keyed by the monster number. Native row: `iItem[12]` i32 @+4, `sPercent[12]` u16 @+0x34, `RuinType[12]` i32 @+0x4C. `event_pct: u8` = the global drop event percent (byte 0x14C48DEF1, `MMOServerGlobalSetting.GetGlobalDropEventPercent`).

```
for slot in 0..12:
    item = row.iItem[slot];  pct = row.sPercent[slot]
    if item == 0 || pct == 0: continue
    s = step(npc.stream_b)                                              // exactly one draw per live slot, before anything else
    chance: i32 = pct
    if event_pct != 0:                       chance = (event_pct * pct) / 100 + pct          // unsigned division
    if drop_pct != 0:                        chance += (drop_pct * pct) / 100
    if looter.m_IncreaseDropRateItem (+0x13A4) > 0 && settings.byte[0x14BEEB698] != 0:
                                             chance += (looter.m_IncreaseDropRateItem * pct) / 100
    if looter.i32[+0xB9C] > 0:               chance += (pct * looter.i32[+0xB9C]) / 100      // +0xB9C = rune drop-rate bonus, next subsection
    roll = trunc_i32(frac(s) * 10000.0f) + 1                            // 1..10000
    if roll > chance: continue
    if item <= 1_000_000:  group_pick(item)                             // 0xF4241 is the first direct item number
    else:                  direct_item(item, slot)
```

Every bonus is a percentage of the **table chance**, added (no compounding). The scale is **10000 = 100 %** (settles E-13 of `economy-client-evidence.md`).

#### looter+0xB9C (drop chance bonus), identified

**Meaning.** `+0xB9C` (i32) is the player's sum of **`ERuinType::BOOSTDROPRATE` (41)** bonuses: in practice the drop-rate runes in the sockets of the equipped items. It has no reflected name: the SDK lists `+0xB28 … +0xB9F` of `MMO_Native_Player` as padding, between `CacheForLogInventoryArray` (+0xB18) and `TownLocation` (+0xBA0). So it cannot be replicated, and no catalog field carries it. Read 0x145792D22: `mov eax, [r12+0xB9C]` (r12 = looter); `jle` skips the term when the value is ≤ 0; otherwise `chance += (pct * v) / 100` with a signed 32-bit multiply and a signed division by 100 (magic 0x51EB851F, truncation toward zero).

**Writers.** Every instruction in the image with displacement 0xB9C (pattern `?? 9C 0B 00 00`, any ModRM or SIB byte) was checked. So were the qword and xmm stores at `+0xB98` / `+0xB90` that cover the field, in the native code 0x1454… –0x1458…. Three writers touch the player:

| Address | Function | Write | Value |
|---|---|---|---|
| 0x14576C34E | `MMO_Native_Player` constructor 0x14576C060 (it also initialises `CacheForLogInventoryArray`, `TownLocation_ComEvent`, `CustomTown`, stream A at `+0xC0C`) | `mov qword [r15+0xB98], r12`; r12 = 0 (`xor r12d, r12d` at 0x14576C084) | 0 |
| 0x1457BF84D | item sums 0x1457BF640, called by the stat recalc 0x1457C1070 (`formulas-attack-defence.md` §1.2) | `mov qword [rdi+0xB98], r15`; r15 = 0 (`xor r15d, r15d` at 0x1457BF688); together with the stores at `+0xB80`, `+0xB88`, `+0xB90` this resets `+0xB80 … +0xB9F` | 0 at the start of every recalc |
| 0x1457BD737 | `MMO_Native_Player_AddItemBonusByType` 0x1457BD490 `(self, ERuinType type, i32 v)`, case 0x29 | `add dword [rcx+0xB9C], r8d` | `v` |

The same switch fills the neighbouring fields, each with `+= v`:

| `ERuinType` | Field |
|---|---|
| 35 `GATHERINGXP` | `+0xB84` |
| 36 `GATHERINGSPEED` | `+0xB80` |
| 37 `CRAFTINGXP` | `+0xB8C` |
| 38 `CRAFTINGSPEED` | `+0xB88` |
| 39 `BOOSTCRITICALDAMAGE` | `+0xB90` |
| 40 `BOOSTTRUEDAMAGE` | `+0xB94` |
| 42 `BOOSTEVERYDAMAGE` | `+0xB98` |

The other disp-0xB9C hits belong to other objects. 0x143807B9B, 0x14411BCE6 and 0x1415F890D write to `rbp`-based stack frames. 0x1418AE8C4 and 0x14407EA4F store the float 1.0 in engine classes. 0x14498E730, 0x14498F51E and 0x14498FC7D set, clear and test bit 0 of a flag word in a class with a vtable, whose `+0xBA0` is read as a float. In the player, `+0xBA0` is `TownLocation`. Among the `+0xB90` / `+0xB98` hits, 0x1457A8917, 0x1457A8960 and 0x1457A8B47 do work on the player, but they only read `+0xB90` and `+0xB98` as dwords and do not touch `+0xB9C`. `FUN_14570A130` zeroes `+0xB90 … +0xBA0`, but in a different class: its `+0xFA8` is a 4-byte field, not the `DropPremiumLimit` TArray. The clamp 0x145779770 (`BONUS_MAXLIMIT`) does not touch `+0xB9C`, so the value has **no cap**.

**Callers of the adder 0x1457BD490, and so the value sources** (`get_function_callers`, complete):

1. **Item sums 0x1457BF640**, four calls per equipped item, at 0x1457C0005, 0x1457C0074, 0x1457C00E2 and 0x1457C0150. Rune slot k of `EquipmentArray[slot]` (`+0x10F0`, element 0x68, `Ruin` at +0x18, 16 bytes per slot) is applied when all of these hold: the item counts (§1.2 of `formulas-attack-defence.md`); `isSlotOpen` (+1) is non-zero; `SlotType` (+2) is neither 0 nor 1; `LimitedSlot` (+8) is 0 or equals the code of the equipment slot (6 → 4 `RightHand`, 8 → 3 `LeftHand`, …). The call is `type = SlotType`, `v = SlotValue` (+4). `RuinExpirationTime` is **not** tested here, so the server must remove expired runes from the item itself.
2. **Awake-level bonuses 0x145777DA0.** The row of `DT_PlayerAwakening` for `m_bAwakeLevel` (+0x1052) is looked up through 0x1455C5AF0. That lookup accepts the row only when `IsActive` is set and `BonusData` is not empty, and the bonuses are applied only when `m_bLevel` (+0x1051) equals the row's `MainCharacterLevel`. Each `BonusKeyValue {BonusType, BonusValue}` of `BonusData`, then of the class list chosen by 0x1457C6940 (0 … 3 → `Warrior` … `PriestBonusData`), is added. Only the current level's row is used: the rows do not accumulate. In the 2026-12-04 build **no** awake row has `BonusType` 41.
3. **0x14556CD90** is the exec thunk of the reflected UFunction **`MMO_Native_Player.SetItemRuinBonus(Type: ERuinType, Value: int)`**, flags 0x4020401 (native, public, BlueprintCallable). The native table entry at 0x149EB96B0 holds the name pointer 0x149E7F398 (`"SetItemRuinBonus"`) and the exec pointer 0x14556CD90. No Blueprint caller has been traced.

**Where the values live in our tables.**

- Per item: `game.item_instance.rune<n>_type` = 41, with the amount in `rune<n>_value` (`RuinSlotDetails.SlotType` / `SlotValue`).
- The rolls that create such runes are in the pak DataTables:
  - `RuneSystem/Reforgable/DT_ReforgableRune_Slot1…4`, rows 508161000 and 508163000: `BOOSTDROPRATE` 1 … 5, `Droprate` 500, `LimitedSlot` None.
  - `RuneSystem/Weapon/DT_Weapon{OneHand,Shield,TwoHand}RuneValue_Expirated`, rows `DROPRATEBOOSTER_Unique_+1 … +7_(Expirated)`: values 1, 2, 3, 4, 6, 8, 10; `LeftHand` for one-hand and shield, `RightHand` for two-hand; durations 43200, 86400 and 129600.

  These tables are planned as `content.rune_stone` / `content.rune_stone_type` (Phase 4, `docs/data/pak-datatable-classification.md`).
- `content.awake_level_bonus` rows with `bonus_type` = 41 would also feed the field; there are none.
- **Not** `content.item_set.increase_drop_rate` (`SET_ITEMS.IncDropRate`, +0xF0). The set applier adds that column to `m_IncreaseDropRateItem` (+0x13A4) at 0x14577AAF9 (`add [rcx+0x13A4], eax` from row +0xF0). It is the gated term on the line above, not this one.

**Packet or RPC.** None. The official server computes the field from its own item state; nothing sends the field itself. The client derives its copy from the rune sockets in the item records (TCP 0x03 `equip_slots.ruin<n>_flags` / `ruin<n>_slot_value`, and the 0x31 / 0x29 / 0x30 item records per `item_instance.md`; 0x30 carries only the low byte of the value). For our server:

```
rune_drop_bonus(p) = Σ over counted equipped items, over the 4 rune slots passing the gates above, with type == 41: SlotValue
                   + Σ over the current awake row's BonusData and class list, with BonusType == 41: BonusValue
```

The sum is recomputed on every stat recalc, with no clamp.

**Status: verified from the body** for the meaning, all three native writers and both data paths. Two points remain open:

- (a) Whether a Blueprint calls `SetItemRuinBonus`. Next read: with the game running, find references to the UFunction object `MMO_Native_Player.SetItemRuinBonus` in Blueprint bytecode (ue5cedumper `read_find_refs` / `read_function_code` on the player Blueprint), or search the uasset import tables.
- (b) Writes through a pointer into the middle of the block (for example `lea reg, [player+0xB80]`) are not covered by the displacement search. The adder and the reset address the fields one by one, so such a write is unlikely.

**Items (continued)**

`direct_item(item, slot)`:

```
cur.ItemId = item
lim = DropLimit[item]                                   // table of DopLimit rows
if lim exists:
    if g_pending_limit_item (0x14C485D7C) != 0: return                  // slot gives nothing
    if lim.ItemMaxDrop != 0:
        if lim.ItemMaxDrop <= lim.ItemCurrentDrop: return               // cap reached: nothing
        lim.ItemCurrentDrop += 1;  g_pending_limit_item = item
    if lim.ItemRuinMaxDrop != 0:
        if lim.ItemRuinMaxDrop <= lim.ItemCurrentRuinDrop: goto no_runes
        lim.ItemCurrentRuinDrop += 1;  g_pending_limit_item = item
cur.DropRuins = rune_slots(npc, row.RuinType[slot])     // 5.4
no_runes:
cur.Count = (391_010_000 <= item < 392_010_000) ? 15 : 1                // (item + 0xE8B1A930) < 1000000, unsigned
special_800654000(cur)
if out.len < 12: push(cur)
```

`group_pick(group_id)` — a weighted lottery over at most 251 members of the group table (elements of 80 bytes; no reflected struct was found, so the offsets carry the role their use proves):

```
g = Group[group_id];  if missing or g.members.len == 0: return
cells = [0u8; 10000];  pos = 0
for i in 0 ..= min(g.members.len - 1, 250):
    if pos > 9999: break
    e = g.members[i]
    if e.byte[+0x44] == 0 || e.i32[+0x3C] /*weight*/ == 0 || e.i32[+0x24] /*item*/ == 0 || !(1 <= e.i32[+0x2C] /*count*/ <= 9999): continue
    if e.u8[+0x1D] != 0 && e.u8[+0x1D] >  looter.L: continue            // lowest level
    if e.u8[+0x1E] != 0 && looter.L > e.u8[+0x1E]: continue             // highest level
    if e.i32[+0x18] != 0 && e.i32[+0x18] != looter.m_bZone.m_nZoneNumber (+0xF5C): continue
    if e.u8[+0x1C] != 0 && e.u8[+0x1C] != looter.m_bNation (+0x1297): continue
    if e.u32[+0x48] != 0 && e.u32[+0x48] > looter.m_TotalGearScore (+0x134C): continue
    if e.u32[+0x4C] != 0 && e.u32[+0x4C] > looter.m_iActionPoints (+0x1230): continue
    if e.u8[+0x1F] != 0:                                                // party-only member
        if members empty: continue
        if e.u8[+0x20] != 0 && e.u8[+0x20] > members.len: continue      // smallest party size
    w = min(e.weight, 10000 - pos);  cells[pos .. pos + w] = (i + 1) as u8;  pos += w
// shuffle all 10,000 cells
remaining = 10000
for k in 0..10000:
    j = k + trunc_i32(frac(step(npc.stream_b)) * (f32)remaining)
    if j != k: swap(cells[k], cells[j])
    remaining -= 1
pick = cells[trunc_i32(frac(step(npc.stream_b)) * 10000.0f)] as i32 - 1          // 10,001 draws in total
if pick < 0 || pick >= g.members.len: return                            // an empty cell: the slot gives nothing
e = g.members[pick];  if e.item <= 0: return
runes_ok = true
lim = DropLimit[e.item]
if lim exists:
    if g_pending_limit_item != 0: return
    if lim.ItemMaxDrop != 0:
        if lim.ItemMaxDrop <= lim.ItemCurrentDrop: return
        lim.ItemCurrentDrop += 1;  g_pending_limit_item = e.item
    if lim.ItemRuinMaxDrop != 0:
        runes_ok = lim.ItemCurrentRuinDrop < lim.ItemRuinMaxDrop
        if runes_ok: lim.ItemCurrentRuinDrop += 1;  g_pending_limit_item = e.item
cur.ItemId = e.item;  cur.Count = e.i32[+0x2C]
if e.item == 800654000: special_800654000(cur)
else: cur.Drutaion = e.i32[+0x28];  cur.ItemExpiration = e.i32[+0x38]
cur.ItemFlage = e.u8[+0x34]
if runes_ok: cur.DropRuins = rune_slots(npc, e.i32[+0x30])
if out.len < 12: push(cur)
```

`special_800654000(cur)`: only if `cur.ItemId == 800654000` (0x2FB902B0): `cur.Drutaion = clamp(trunc_i32(frac(step(npc.stream_b)) * 95.0f), 1, 90)`, `cur.ItemExpiration = now + 5_184_000` (60 days).

Consequences that a port must reproduce: the weights of a group are cells of 10,000, so weights summing below 10,000 leave a chance of "nothing"; a group member list is cut at 251 and at 10,000 cells; the result list holds at most 12 entries including gold; after a group pick, a later **direct** slot inherits `Drutaion`, `ItemExpiration` and `ItemFlage` of that pick (the record is not cleared), and a slot whose rune step is skipped by the rune cap inherits the previous rune block; a capped item stops dropping while the global `g_pending_limit_item` is non-zero (it is set by every capped drop and cleared by code outside this function, the drop-limit update round trip `ServerDropLimitUpdate` / `ClinetDropLimitUpdate`: **OPEN** when).

Corrections to the content tables (their own documents are not edited here):

| Table, column | Recorded | Body |
|---|---|---|
| `monster_drop_table.drop_table_id` ← `m_iItem` (guessed) | drop table of the monster | **refuted**: the table is found by `m_sSid`; `m_iItem` is the box mode (5.1) |
| `monster_drop_slot.drop_group_id` | group if the value is up to 100,000,000 | group if the value is **≤ 1,000,000**; the 100,000,000 rule belongs to the display lists (E-3) |
| `monster_drop_slot.drop_rate` (`sPercent`) | scale unresolved | **1..10000**, roll `≤ chance` |
| `monster_drop_slot.rune_type` (`RuinType`) | presumably the rune roll | the layout code of 5.4 |
| `monster_drop_group_item.weight` | equal chance (HDKO) | **cells of 10,000**; plus the per-member conditions above, which the table lacks |
| `npc_stat.maximum_gold_drop_level` | name guessed | verified: no gold above this player level (when ≥ 1) |
| `npc_stat.box_drop_type` | plain u8 | derived from `title` (5.2); selects the owner rule (5.1) |
| `npc_stat.family_type` | 180 tested | 180, 181, 252: no box; 180, 181, 251, 252: `IsHPRegeneration`; 250: kill announcement path |

### 5.4 Rune slots of a dropped item (0x14579D730, `(npc, RuinType)`)

Each of the four `RuinSlotDetails` starts empty. "open U" below = `isSlotEmpty = 0, isSlotOpen = 1, SlotType = 1 (UNLOCK)`; "open L" = the same with `SlotType = 0 (LOCK)`. Draws use **the NPC's stream A** (`npc+0xC0C`), not stream B.

| `RuinType` | Slots |
|---|---|
| 1 | r = RandRange(1, 2): slots 1..r open U |
| 2 | r = RandRange(1, 3): slots 1..r open U |
| 3 | r = RandRange(1, 4): slots 1..r open U |
| 5 / 6 / 7 / 8 | slots 1 / 1–2 / 1–3 / 1–4 open U |
| 10 / 20 / 30 / 40 | slots 1 / 1–2 / 1–3 / 1–4 open L |
| 11 | r = RandRange(1, 2): slots 1..r open L |
| 21 | r = RandRange(1, 3): slots 1..r open L |
| 31 | r = RandRange(1, 4): slots 1..r open L |
| 12 | slot 1 open L; slots 2–4 open U |
| 22 | slots 1–2 open L; slots 3–4 open U |
| 32 | slots 1–3 open L; slot 4 open U |
| 41 | r = RandRange(1, 4). r = 1: slots 1–4 open U. Else: slot 1 open U, slot 2 open L, slot 3 open U if r = 2 else open L, slot 4 open U |
| 51 / 52 / 53 | slot 1 U, 2–4 L / slots 1–2 U, 3–4 L / slots 1–3 U, 4 L |
| other (0 included) | no slot |

### 5.5 Loot rights and box life

- **Owner** = 5.1 (`pBoxPlayer`). **Who may loot** = `LootPlayerList`: the owner, or the members of the owner's party at the moment of death (mode `m_iItem == 0`); per-player lists in the per-player mode.
- `DropBox_C` is a Blueprint actor with `BoxType` (u8), `BoxOwnerNPC`, `BoxInventory`, `LootRights` (array of players), `OwnerID` (text), `OwnerParty` (i32), `FareOver` (bool), `OpenTime` (f64), `BoxLife` (f64), `IsHideLoot`, `PlayerSpecialItem` (map). Its logic (`ReceiveTick`, `ExecuteUbergraph_DropBox`, `BoxOpen`, `IsEmtyLoot`) is Blueprint bytecode and is **not in the executable**. So the **duration of the owner's exclusive right, when the box opens to others, and the box life rule are OPEN**. The life value is data: `content.npc_template.box_life` (0, 120, 180).
- Captures agree with the generator without proving it: the two level-57 kills of a level-4 monster produced no box (57 > 4 + 30, so no gold entry; no box when the list is empty would be the Blueprint's rule), and `TryToLootBox` without `OpenLootContainer` followed.
- Next read for rights and life: the `DropBox_C` ubergraph (cooked asset) or a session with two characters and a timed box.

### 5.6 The `RobItem*` family is not loot

`RobItemItemID(nItemID, sCount, SendPacket, bAddLog, DeleteOperationType)` (0x14555AA70 → 0x1457AECF0) and its siblings (`RobItemItemTable` body 0x1457AF1B0, `RobItemSlot`, the `…AndGetSlotData` variants) **remove** items from the inventory (sell, craft, skill reagent, ammunition). By-id form: look up the item row; for each inventory slot (`InventoryArray`, `+0x1E10`, 104-byte entries) holding that item number, try the by-slot form; return true on the first success. By-slot form: refuses `sCount == 0`, a slot index out of range, an empty slot, another item number, or `bFlag == 2`; if the item `Kind` is 255 the count is taken from **`Duration`** (charges), else from `Amount`; needs `sCount <=` that value; subtracts; clears the slot when `Amount < 1` (or `Duration < 1` for kind 255); with `SendPacket` it sends `UpdateInventoryNativeRobItemClinet(slot, remaining, IsRemove)` (`remaining`: `Duration` for kind 255, else `Amount`; the client writes it back into the same field, `0x1457C4900`). Built: `ro_game::item::layout::use_of`, `ItemOp::TakeUses`.

`GiveSolaceCoinReward(Type, Droprate)` (0x14553E900) is a stub (`return false`). `GoldGain` (0x14553EED0 → 0x145794730) and `GoldChangeCPPNewWithLog` (0x14553EB70) are stripped.

### 5.7 Worked examples

The client has no monster rows (`content.npc_stat` values are NULL), so the monster numbers are **illustrative**; the arithmetic is exact. `seed` is the NPC stream B seed before the call.

| Case | Inputs | Result |
|---|---|---|
| Gold, mode 3, solo | `money` 100; draws 85 then 4 | (85·100)/100 = 85; 85 > 10 → 85 + 4 = **89** |
| Gold, mode 3, 3 eligible members | same | 89 + trunc(89 · 0.41 · 3 = 109.47) = **198** |
| Gold, mode 3, 2 members | same | 89 + trunc(89 · 0.56 · 2 = 99.68) = **188** |
| Gold cap | `money` 20000, draw 100 then 9, 8 members | 20009 + trunc(20009 · 0.24 · 8) = 58426 → **32500** |
| Gold level gate | looter L 57, monster L 4 | 57 > 34 → **no gold entry** |
| Gold from the generator | `seed` 0x00000001 | first draw: seed → 0x41CCE7A0, fraction 0.257032752, `RandRange(70,100)` = 70 + trunc(0.2570·31) = **77** |
| Drop chance | `sPercent` 1500, premium type 1 (`DropPercent` 5) | 1500 + (5·1500)/100 = **1575** of 10000 |
| Drop chance | `sPercent` 1500, event 50, premium type 3 (`DropPercent` 100) | 1500 + 750 + 1500 = **3750** |
| Drop roll | stream seed 0x12345678 before the slot | seed → 0x956D2A43, fraction 0.583696961, roll = **5837**: drops only if chance ≥ 5837 |
| `GetPartyCoinDrop` | 89, levels ≠ 0, 3 members | trunc(89·0.3·3 + 89) = **169** |

Replaces: `hdko-npc-ai.md` §6.1 / §6.3 (gold 70–100 %: confirmed as Rise's own; clamp: 32,500, not 32,000; group pick: weighted cells, not uniform; credit: damage list with party sums, not the last hitter; "tie → earlier first hit": Rise takes the later equal entry); the open point P-GOLD; `mechanic_setting` rows `LootOwnershipMs`, `LootBoxLifeMs` stay guessed.

---

## 6. Sell and buy price

**Status: verified from the bodies.** `ServerSellinItemNative(Selling, ErrorCoce, SellGoldGain, pTargetNpc)` (0x145565A50) is a stub (`return true`); the arithmetic is in the helpers the client uses to predict it. `economy-client-evidence.md` E-5 and E-6 already record `GetShopGold` and the buy check; this section gives the exact integer arithmetic and adds the sell check.

### 6.1 Sell price of one piece (0x1457CA9B0)

```
fn sell_unit(u, buy_price: i32) -> i32:
    p = buy_price / 5                                            // i32
    if HasActivePremium(u):
        s = (u16) PremiumRow(u).ItemSellPercent
        if s != 0: return ((u32)s * (u32)p) / 100 + p            // u32 multiply, unsigned division
    return p
```

The same arithmetic is in `getSellingPriceTotal(priceMain)` (0x1455843C0, with `GetPremiumProperty(u, 5)`) and in the auto-loot filter `CheckLootOptions` (0x145677830). The item's `BuyPrice` and `SellPrice` are the columns of the **item** row (`ITEMTABLE`, `content.item`), not of `SELLINGITEM`.

### 6.2 The sell check (`IsSellinSucces(Selling, ErrorCoce)` 0x1455466D0 → 0x14579ADA0)

`Selling` is an array of `SellinPacket` (76 bytes: `ItemId` i32 @0, `slot` i32 @4, `Count` i32 @8, `ItemRuinSlot` @12).

```
if u.m_bMerchantState != 0 || u.byte[+0xF41] != 0 || u.m_bResHpType in 3..=10
   || u.m_sExchangeUser (+0x1CE0) is a valid actor || isDead(u):            -> error 112, false
if u.OwnerPlayerCont (+0xD50) exists && its byte[+0x13B2] != 0:              -> error 111, false
total: i64 = 0
for e in Selling where e.ItemId != 0:
    (slot_info, row) = inventory slot e.slot and its item row
    if e.ItemId != slot_info.ItemNum:                                        -> error 11
    if slot_info.ItemNum == 0 || row.Num == 0
       || slot_info.bFlag in {3, 8, 10, 18, 21, 22} || slot_info.bFlag in {1, 2, 5, 14, 17} || slot_info.bFlag > 99
       || (slot_info.bFlag == 12 && slot_info.RemainingRentalTime > 0)
       || slot_info.ExpirationTime > 0 || row.BuyPrice == 0 || row.Kind == 255:   -> error 5
    if !(1 <= e.Count <= 9999):                                              -> error 1
    if slot_info.Amount < e.Count:                                           -> error 2
    if row.Countable == 0 && e.Count > 1:                                    -> error 3
    unit = (row.SellPrice == 1) ? row.BuyPrice : sell_unit(u, row.BuyPrice)
    line: i32 = unit * e.Count                                               // 32-bit product, then sign-extended
    if (u64)(u.gold (+0x1248) + line + total) > 2_100_000_000:               -> error 4
    total += line
return true                                                                  // ErrorCoce 0
```

(The flag sets are the bit masks 0x600500 for values below 23 and 0x24026 for values below 18, plus 3, 18 and > 99.) `u+0x1248` is the gold counter (i64; no reflected property; the text copy is `GoldText` at `+0x1258`). The 32-bit `unit * Count` can wrap exactly as E-5 describes for buying; **the server must not copy the wrap** (R-RUST-3: use checked arithmetic and refuse). The cap confirms `GoldCarryCap` = 2,100,000,000.

### 6.3 `GetShopGold(Type, BuyPrice, SellPrice, ItemCount, ItemTableDuration, ItemDuration) → text` (0x1455379D0 → 0x145790220)

| `Type` | Result (formatted `%llu`) |
|---|---|
| 1 sell | `SellPrice != 1`: `(i64)(sell_unit(u, BuyPrice) * ItemCount)` (i32 product); `SellPrice == 1`: `(i64)(BuyPrice * ItemCount)` |
| 2 buy | `(i64)(BuyPrice * ItemCount)` (i32 product) |
| 3 repair | 0 if `SellPrice == 2` or `ItemTableDuration == 1`; else `v = (u64) trunc(((powf((f32)BuyPrice, 0.75f) + (f32)(BuyPrice − 10) * 0.0001f) * (f32)ItemDuration) / (f32)ItemTableDuration)`; with an active premium whose `RepairDiscountPercent` (u16) is non-zero: `v = (v * pct) / 100` (u64) |
| other | 0 |

**Buy price** = the item's `BuyPrice` × pieces, no tax and no discount in any client formula. The buy check `IsBuyingSucces` (0x145798D70) is recorded in E-5, with its error codes since Phase 3 Task 23 (decompiled: 112, 111, the free-slot pre-check 7, then per line 1, 3, 4, 5, 6, 7); the official session 2026-12-12 deducted exactly `BuyPrice` × pieces for both purchases (`official-session-mining.md` §11), so no tax is applied.

```
if busy or dead (as 6.2)                                                 -> error 112
if u.OwnerPlayerCont (+0xD50) exists && its byte[+0x13B2] != 0          -> error 111
if count(lines with ItemId >= 1) > count(empty inventory slots)          -> error 7
weight: i32 = 0; total: u64 = 0
for e in Buying where e.ItemId != 0:
    row = item row of e.ItemId, else                                      -> error 1
    no SELLINGITEM row (SellingGroup = the NPC's, ItemNum = e.ItemId)     -> error 1
    if !(1 <= e.Count <= 9999) || row.BuyPrice == 0                       -> error 1
    if row.Countable == 0 && e.Count > 1                                  -> error 3
    weight += row.Weight * e.Count                                        // 32-bit
    if u.MaxWeight (+0x129C) < u.Weight (+0x12A0) + weight                -> error 4
    total += (i64)(row.BuyPrice * e.Count)                                // 32-bit product
    if total > 2_100_000_000                                              -> error 5
    if (u64)u.gold (+0x1248) < total                                      -> error 6
    no slot (Countable 0: any empty slot; else 0x145785750 finds a stack or an empty slot) -> error 7
return true                                                               // ErrorCoce 0
```

The port (`ro_game::shop::buy::check`) computes both 32-bit products exactly and refuses where the client would wrap, refuses a negative `BuyPrice` as a zero one (it would pay the buyer), and counts what pending exchanges hold back of the gold, the weight and the slots.

### 6.4 Repair cost, second form (`GetNeedRepairGold(BuyPrice, Duration, MaxDuration)` 0x14552F640)

```
if MaxDuration == Duration: return 0
c: i32 = trunc(((powf((f32)BuyPrice, 0.75f) + (f32)(BuyPrice - 10) * 0.0001f) * (f32)(MaxDuration - Duration)) / (f32)MaxDuration)
pct: u16 = (i16) GetPremiumProperty(u, 4 /*RepairDiscountPercent*/) + (i16) u.ClanBonuses.MarketDiscountBonusPercent (+0x1E94)
if pct != 0: c = c - (pct * c) / 100
return max(c, 0)
```

**What `ItemRepair` (`0x14579BCF0`) refuses** (read 2026-12-22, returns false, nothing is sent): a busy, trading or dead player; an empty slot; the kinds 252 (costumes), 255 (uses or hours) and 91 to 94 (accessories); `SellPrice` 2; a duration equal to the row's. Built for the kinds (`ro_game::equipment::NOT_REPAIRED`); `SellPrice` is not loaded (4 rows of kind 225 have 2).

The two forms disagree on the premium term: `GetShopGold` **multiplies by** the percentage, `GetNeedRepairGold` **subtracts** it (and adds the clan market discount). With the real rows (50, 30, 10) only the 50 rows give the same number. Which one the server charges is **OPEN**; next read: one repair with premium type 2 (30) with the gold before and after.

### 6.5 Worked examples (real item rows)

| Case | Inputs | Result |
|---|---|---|
| Sell, no premium | `Carving Knife (+8)` 110050048, `BuyPrice` 38400, `SellPrice` 0 | 38400 / 5 = **7680** |
| Sell, premium type 1 (`ItemSellPercent` 10) | same | 7680 + (10·7680)/100 = **8448** |
| Sell, premium type 3 (15) | `Priest Leather Pants (+2)` 281002502, `BuyPrice` 880 | 176 + (15·176)/100 = 176 + 26 = **202** |
| Sell at full price | `Stiletto (+4)` 110070044, `BuyPrice` 42000, `SellPrice` 1 (the only such row in the item tables read) | **42000** |
| Buy | `BuyPrice` 38400 × 3 | **115200** |
| Repair, `GetNeedRepairGold` | `BuyPrice` 38400, `Duration` 5000 of 10000, no premium | (2743.14 + 3.839)·5000/10000 → **1373**; with 50 % → 1373 − 686 = **687** (double `pow`; the port uses `f32::powf`) |

Replaces: the open point "the shown sell price formula" of R3-03 in `blockers.md`; confirms `npc_shop_item.md` §2d and E-6.

---

## 7. The random generator

**Status: verified from the bodies.** The generator is specified in `formulas-attack-defence.md` §5 (Unreal's `FRandomStream`: `InitialSeed` i32 @0, `Seed` i32 @4; read independently here, the two agree, including the vectors for seeds 0, 1 and 0x12345678). It is repeated in four lines so that this document stands alone. **What this document adds:** the second stream is a full stream at `+0x32E8` and is the one loot uses; how both streams are seeded; the reseed inside the drop generator; the inline draw forms of 5.

```
fn step(rs) -> u32:   rs.Seed = rs.Seed.wrapping_mul(0x0BB38435).wrapping_add(0x3619636B);  rs.Seed     // 196314165, 907633515
fn frac(seed: u32) -> f32:   f32::from_bits((seed >> 9) | 0x3F800000) - 1.0f                              // [0, 1), 23 bits
fn RandRange(rs, min: i32, max: i32) -> i32:                                                              // 0x145686F30
    range = max - min + 1
    if range <= 0: return min                              // no draw
    return trunc_i32(frac(step(rs)) * (f32)range) + min
```

Several bodies inline `step` and `frac` and multiply by an f32 themselves (`* 10000.0f`, `* (f32)remaining`, `* 95.0f`). The product is **f32** (`mulss`), then `cvttss2si`.

Two streams per actor:

| Stream | Offset | Seeded in the constructor (0x14576DC01) | Used by |
|---|---|---|---|
| A | `+0xC0C` (`Seed` at `+0xC10`) | `s = A ^ B ^ C ^ D` of a new GUID; `InitialSeed = s`; `Seed = s·0x0BB38435 + 0x3619636B` | regeneration procs, low-HP triggers, rune slots (the NPC's stream A), owner modes 1, 2, 8, hit and damage rolls of a player (attack document) |
| B | `+0x32E8` (`Seed` at `+0x32EC`) | `t = (trunc_i32(frac(A.Seed) * 999001.0f) + 1000) ^ s`; `InitialSeed = Seed = t` | box-type roll, gold, drop slots, group lottery, the special duration; an NPC's own rolls |

The drop generator **reseeds the looter's stream A** from a fresh GUID on every call (5.3 gate 4). A GUID cannot be reproduced, so the seeds are the port's own; the port note of `formulas-attack-defence.md` §5 applies (match the distribution; keep the exact generator available behind the random interface). What is binding here is the **stream** each draw uses, the **ranges** and the **order of draws**; the vectors below and those of 5.7 need the exact generator.

Test vectors:

| Seed before | Seed after `step` | `frac` | `RandRange(1, 10000)` | `RandRange(70, 100)` |
|---|---|---|---|---|
| 0x00000001 | 0x41CCE7A0 | 0.257032752 | 2571 | 77 |
| 0x00000000 | 0x3619636B | 0.211324811 | 2114 | 76 |
| 0x12345678 | 0x956D2A43 | 0.583696961 | 5837 | 88 |
| 0xDEADBEEF | 0xACA226E6 | 0.674349189 | 6744 | 90 |

A chain from seed 1: `RandRange(1,10000)` = 2571 (seed 0x41CCE7A0), then `RandRange(70,100)` = 79 (0x51D3D78B), then `RandRange(1,9)` = 1 (0x1149AF32), then `RandRange(1,2)` = 1 (0x6EA670C5).

---

## 8. Function index

| Function | Thunk | Body | Status |
|---|---|---|---|
| `HPTimeChange` | 0x14553F480 | 0x145794D80 | verified |
| low-HP triggers | — | 0x145794790 | verified |
| `MSpChange` (internal) | — | 0x14577C690 | verified |
| `IsHPRegeneration` | 0x145543630 | inline | verified |
| `SetHPLastTimeNormalNow` | 0x14556AE90 | 0x1457BD460 | verified |
| `AllPointChange` / `AllSkillPointChange` | 0x145509A30 / 0x145509CE0 | 0x145776F20 / 0x145777380 | verified |
| reset cost (stats / skills) | — | 0x1457CAE90 / 0x1457CAA90 | verified |
| `GiveNpcHaveItem` (drop generator) | 0x14553E2C0 | 0x1457921B0 | verified |
| rune slots | — | 0x14579D730 | verified |
| owner selection | — | 0x145787800 | verified |
| damage-list add | — | 0x145774810 | verified |
| monster HP change and death | — | 0x1457A0400 | verified (loot part) |
| box drop type | — | 0x145798030 | verified |
| `InitMonsterInfo` / `SetNpcTable` | — | 0x145797A70 / 0x1457BEE90 | verified |
| `GetPartyCoinDrop` | 0x145530260 | 0x14578C2E0 | verified |
| sell unit | — | 0x1457CA9B0 | verified |
| `IsSellinSucces` | 0x1455466D0 | 0x14579ADA0 | verified |
| `GetShopGold` | 0x1455379D0 | 0x145790220 | verified |
| `getSellingPriceTotal` / `GetNeedRepairGold` | 0x1455843C0 / 0x14552F640 | inline | verified |
| `GetPremiumPropertyBP` | 0x145532FC0 | 0x14578CD20 | verified |
| `HasActivePremium` | — | 0x14568C440 | verified |
| `RobItemItemID` / `RobItemItemTable` | 0x14555AA70 / 0x14555AFF0 | 0x1457AECF0 / 0x1457AF1B0 | verified |
| `RecvUserExpServer` | 0x145559040 | 0x1457ABA90 | partial |
| `OnDeathNative_Implementation` | 0x1455539E0 | 0x1457A2840 | partial |
| `ExpChangeMMOObjectNative` / `ExpLoseMMOObjectNative` | 0x14551F570 / 0x14551F890 | 0x145785540 / 0x145785600 | verified (crafting) |
| `ExpChangeServer`, `ExpChangeCPPNewWithLog`, `MakeRecvUserExpServer`, `LevelChangeJump`, `GoldChangeCPPNewWithLog` | see 1.1 | 0x1412B41B0 | stub |
| `ServerSellinItemNative`, `Regene` | 0x145565A50, 0x145559590 | 0x140F30870 | stub |
| `GiveSolaceCoinReward` | 0x14553E900 | 0x1412B4150 | stub |

## 9. Field maps

### 9.1 Player and NPC actor (`MMO_Native_Player`)

Reflected names used above are given where they are used. Offsets without a reflected property:

| Offset | Type | Meaning | Basis |
|---|---|---|---|
| `+0x10C8` | u64 | current experience | written from `UpdateExpClinet.iExp` and `ChangePlayerLvlClinet.exp` |
| `+0x11F8` | u64 | experience maximum of the level | the client's log text names it `m_iMaxExp` |
| `+0x1248` | i64 | gold | sell check against 2,100,000,000 |
| `+0x30DC … +0x30E6` | 11 × u8 | the skill points, `GetSkillPoint(index)` = `pawn[0x30DC + index]`: index 0 the free points, 5 to 8 the categories of `SkillPointCategory` (corrected 2026-12-14, §3.2) | `GetSkillPoint` `0x1455386D0`, `SetSkillPoint` `0x1455716F0`; `ChangePlayerLvlClinet.newSkillPointFree`; `AllSkillPointChange` |
| `+0xF10` | i32 | monster number (drop-table key) | `InitMonsterInfo` ← `m_sSid` |
| `+0xF14`, `+0xF18`, `+0xF1C` | i32 | family type, rank, title | ← `m_byFamilyType`, `m_byRank`, `m_byTitle` |
| `+0xF20`, `+0xF24` | i32 | — | ← `m_iWeapon_1`, `m_iWeapon_2` |
| `+0xF28` | i32 | money | ← `trunc_i32(m_iMoney)` |
| `+0xF2C` | i32 | box mode | ← `m_iItem` |
| `+0x1140`, `+0x1190`, `+0x1194` | map, i32, i32 | damage list, total damage, largest single entry | 0x145774810 |
| `+0x15C0` | qword | last regeneration tick | 4.2 |
| `+0x1DE8`, `+0x1DEC` | i32 | last killed player id, same-victim count | 2 |
| `+0xEC8`, `+0xECC` | i32 | last 20 % / 10 % trigger attempt | 4.3 |
| `+0xB9C` | i32 | rune drop-rate bonus: sum of the `ERuinType::BOOSTDROPRATE` (41) values of the counted rune sockets and the awake bonuses; no reflected name (SDK padding `+0xB28…+0xB9F`); not clamped | **verified**: writers 0x14576C34E (constructor, 0), 0x1457BF84D (recalc reset, 0), 0x1457BD737 (adder, case 41); reader 0x145792D22; 5.3 "looter+0xB9C (drop chance bonus), identified" |
| `+0xAD8`, `+0xADC`, `+0x12A6`, `+0x12A8`, `+0xEFC`, `+0xF41`, `+0xF88`, `+0x2C80`, `+0x2C85`, `+0xF30…+0xF3C` | — | **OPEN** | see the sections that read them |

### 9.2 `NpcTable` → actor (`InitMonsterInfo` 0x145797A70, `SetNpcTable` 0x1457BEE90; identical)

`m_bLevel` ← (u8) `m_sLevel`; `hp`, `MaxHp`, `+0x105C` ← `m_iMaxHP`; `mana`, `MaxMana` ← `m_sMaxMP`; `m_sFireR … m_sPoisonR` ← `m_byFireR … m_byPoisonR`; `m_sTotalHit` ← `m_sDamage`; `m_sTotalAc` ← `m_sDefense`; `m_fTotalHitrate` ← (f32) `m_sHitRate`; `m_fTotalEvasionrate` ← (f32) `m_sEvadeRate`; `m_tNpcType` ← `m_tNpcType`; `m_SellingGroup` ← `m_iSellingGroup`; `+0xF10` ← `m_sSid`; `+0xF14` ← `m_byFamilyType`; `+0xF18` ← `m_byRank`; `+0xF1C` ← `m_byTitle`; `+0xF20`, `+0xF24` ← `m_iWeapon_1`, `m_iWeapon_2`; `+0xF28` ← **(i32) truncation of the float `m_iMoney`**; `+0xF2C` ← `m_iItem`; `m_sDaggerR … m_sJamadarR` ← the same-named columns; `m_sMageMagicR`, `m_sMaxGoldDropLevel`, `m_sMaxXPDropLevel`, `m_sActionPoint`, `m_sQuestTaskupType` ← the same-named columns; then the box-type roll (5.2) and the name. `m_iExp`, `m_iLoyalty`, `m_sAttack`, `m_sAttackDelay`, the speeds and ranges are **not** copied by these two functions.

## 10. Open points and the read each needs

| # | Point | Next read |
|---|---|---|
| O1 | Experience amount, damage share, party share and range, multiplier order, float → integer conversion | 1.2 table (kill captures; nothing more is in the client) |
| O2 | Death experience loss, its conditions, what `ExpRestorePercent` restores | one PvE and one PvP death capture with the experience before and after, with and without premium |
| ~~O3~~ | HP / MP refill at a level-up | **HP answered** by the official recording of 2026-12-22: filled to the old maximum before the maximum rises (9 of 9); MP open (it was full) |
| O4 | Regeneration interval and its driver | more ticks in a capture, sitting included; the driver is not in the client |
| O5 | `+0xEFC` (stops standing MP), `+0x12A6` / `+0x12A8` (flat sitting bonuses), the names of `+0xAD8` / `+0xADC` | find the writers: search the image for stores to these displacements with other encodings than `89 /r` and `66 89 /r`; or read the fields live on a sitting character |
| O6 | Box life rule, duration of the owner's right, when a box is created for an empty list | the `DropBox_C` ubergraph and the Blueprint behind `OnNpcDropBoxSpawn`; or a two-character session |
| O7 | Split of the gold pool among party members | the consumer of the gold entry (Blueprint `ServerLootItemGet` path) or a party loot capture |
| O8 | Reflected name and source table of the group element (80 bytes) and of the group table at 0x14BEE5630; whether the server fills it from `RATE_INFO_MONSTER_POOL` | decompile the loader that fills 0x14BEE5630 (find writers of that global) |
| O9 | `+0x2C80` / `+0x2C85` (drop gate), `+0xF41`, predicate 0x1455F1C10 (`looter+0xB9C` is resolved in 5.3; only its Blueprint caller check remains, see there) | decompile 0x1455F1C10; find the writers of the three fields |
| O10 | When `g_pending_limit_item` (0x14C485D7C) is cleared | decompile `ClinetDropLimitUpdate` (0x1455172F0) and `ServerDropLimitUpdate` (0x145561740) |
| O11 | Which repair form the server charges (6.4) | one repair with premium type 2 |
| O12 | Owner mode 8 multiplies instead of dividing (5.1) | confirm on the official server with two damagers on a mode-8 monster; until then copy as written, registered as guessed intent |
| O13 | Official values of the settings block (0.4) | they are server settings; each used value goes to `content.mechanic_setting` as guessed and is replaced when observed |

## 11. What this document replaces

| Earlier text | Now |
|---|---|
| `guessed-values.md`: MP regeneration while standing (observed, Priest line only) | verified from the body for all classes, section 4 |
| `guessed-values.md`: no HP regeneration while standing | verified, with the flag and the item proc as exceptions |
| `guessed-values.md`: `GoldCarryCap` 2,100,000,000 | verified in the client's sell check (6.2) and buy check (E-5); the official cap is still the server's |
| `hdko-magic-engine.md` §8 Task 29 (HDKO regeneration terms, "do not take the mage bonus as a fact") | section 4 (the low-mana rule is in Rise's body) |
| `hdko-npc-ai.md` §6.1, §6.3 (gold, slot roll, group pick, credit, clamp) | section 5 |
| `blockers.md` R3-03 "sell price formula open" | section 6 |
| `blockers.md` R3-04 "`BoxDropType` open", "`Server_GetItemDropInfoOnServer` roll is server-only" | 5.1–5.3 (the roll is in the client) |
| `blockers.md` R3-09 "points per level", "`ChangeExpClinet` vs `UpdateExpClinet`", "float → int conversion" | 3, 1.4; the conversion stays open for experience (truncation is proven for money only) |
| `blockers.md` R3-10 "`IsHPRegeneration` gates stance-based regeneration" | 4.4 (it is an NPC family test) |
| `blockers.md` Batch C listing: "`ExpLoseMMOObjectNative` (death/exp-loss penalty)", "`RobItem*` (the pick-up-from-box family)", "the sell-price formula is inside `ServerSellinItemNative`" | all three corrected: crafting experience loss; inventory removal; stub, the formula is in 0x1457CA9B0 |

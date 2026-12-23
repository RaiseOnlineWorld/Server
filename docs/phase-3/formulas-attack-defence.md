# Attack and defence formulas from the client bodies — port specification (K141)

Status of this document: **research, verified from the function bodies** unless a line says otherwise. It is the port specification for Tasks 24, 25 and 28: an implementer writes the Rust from this text without opening Ghidra.

- Decision: K141 (formulas are copied one to one from the client bodies), K33, K40. Rules: R-PROTO-1 (an unresolved field is marked OPEN, never named), R-PROTO-10, R-RUST-3.
- Source: the client image `RiseOnline-Win64-Shipping` loaded at `0x140000000` (a process dump: `.data` holds live heap pointers, so global values are the values the process had). Every statement carries the function address it was read from. Read by address with decompile plus disassembly; float order and integer widths are taken from the machine code, not from the decompiler.
- Names: a struct offset is named only when the SDK header (`C:\riseonlinepoc\docs\RiseOnline-Win64-Shipping_SDK-Ingame.h`, `struct MMO_Native_Player`) carries a reflected property at that offset, or a client enum or table names it. Everything else is `OPEN(+0x…)`.
- Captured anchors: `observation-offline.md` §1.1 and §7.1. **All seven reproduce exactly** (attack 511 / 649 / 85 / 1332, defence 136 / 184 / 341), see §1.9.

Contents: §0 conventions and corrections · §1 stat recalc · §2 basic attack damage · §3 weapon-kind mitigation (`GetACDamage`) · §4 hit roll (`GetHitRate`) · §5 random generator · §6 attack interval · §7 monster hits · §8 open points · §9 what this replaces.

---

## 0. Conventions, shared tables, corrections

### 0.1 Arithmetic notation

| Notation | Meaning in the machine code |
|---|---|
| `i32`, `u8`, `u16`, `i16`, `f32`, `f64` | exact operand width; `u8`/`u16` loads are zero-extended |
| `a * b` on integers | `imul`, **wrapping i32** |
| `idiv(a, 100)` | signed division truncating toward zero. Compiled as `imul 0x51EB851F` (1374389535), `sar edx,5`, `+ sign bit`; exact for every i32 |
| `idiv(a, -100)`, `idiv(a, -200)` | the same with the constant `0xAE147AE1` (= −0x51EB851F) and `sar 5` / `sar 6`: quotient truncated toward zero, sign flipped |
| `udiv(a, 100)` | unsigned (`mul 0x51EB851F`, `shr edx,5`) |
| `trunc(x)` | `cvttss2si` / `cvttsd2si`: float to i32, toward zero |
| `(i16)x`, `(u16)x` | keep the low 16 bits, then sign- or zero-extend. **This wraps; it does not saturate** |
| float expressions | written fully parenthesised in evaluation order; every operation is a single-precision `mulss/addss/divss` unless marked f64 |

Port note (R-RUST-3): with in-range content the i32 products do not overflow (largest: `m_bAttackAmount × m_bPlayerAttackAmount × m_sTotalHit` ≤ 255 × 255 × 65 538 would overflow, so compute in `i64` and narrow with a checked conversion). The `(u16)` and `(i16)` truncations are part of the formula and must be reproduced explicitly.

### 0.2 Class category

`cat(classId)` = `CLASS_CATEGORY[(u8)classId % 100]`, a byte table at `0x149E9AE27`. `classId` = `PlayerClass` (`+0x1296`, `EPlayerClass`, read as one byte).

| `classId % 100` (`ClassType`) | 1, 5, 6 | 2, 7, 8 | 3, 9, 10 | 4, 11, 12 | 0, 13, 14, 15, 16 |
|---|---|---|---|---|---|
| `cat` | 1 warrior | 2 rogue | 3 mage | 4 priest | 0 |

The table only holds 0–4. The compiled comparisons `cat − 5 ≤ 1`, `cat − 7 ≤ 1`, `cat − 9 ≤ 1`, `cat − 11 ≤ 1`, `cat == 6`, `cat == 12` that accompany every class test are therefore never true; they are omitted below. `baseClassIndex(self)` (`0x1457C6940`) returns `cat − 1` for 1–4 and `4` for 0.

### 0.3 Fields used (byte offsets on `MMO_Native_Player`)

| Offset | Type | SDK name | Note |
|---|---|---|---|
| +0x0F00 | u8 | `m_unitType` (`UnitType`) | 0 `UnitPlayer`, 1 `UnitNPC`, 2 `UnitMonster`, 3 `UnitPet`, 4 `UnitOflinePazar` |
| +0x0FA4 | u8 | `CurrentRomType` (`RoomType`) | 4 = `Dungeon` |
| +0x1051 | u8 | `m_bLevel` | |
| +0x1054 / +0x1058 | i32 | `hp` / `MaxHp` | |
| +0x106C | u8 | `m_bAuthority` (`AuthorityTypes`) | 0 = `AUTHORITY_GAME_MASTER`, 1 = player |
| +0x10F0 | TArray | `EquipmentArray` of `InventorySlotInfo` (0x68: +0 `ItemNum`, +0xC `Duration`, +0x18 `Ruin` four slots of 0x10: +1 `isSlotOpen`, +2 `SlotType`, +4 `SlotValue`, +8 `LimitedSlot`) | index = `EquipmentType`; 6 `WeaponRight`, 8 `WeaponLeft` |
| +0x1296 | u8 | `PlayerClass` | |
| +0x12CC … +0x12D0 | u8 ×5 | `m_bStrStats`, `m_bStaStats`, `m_bDexStats`, `m_bIntStats`, `m_bChaStats` | **base** stats (the first number of each pair in the 0x13/0x02 record) |
| +0x12D4 … +0x12E4 | i32 ×5 | `m_b{Str,Sta,Dex,Int,Cha}StatsSkillBonus` | |
| +0x12E8 … +0x12F8 | i32 ×5 | `m_b{Str,Sta,Dex,Int,Cha}StatsItemBonus` | the second number of each pair |
| +0x12FC, +0x1300 | i32 | `m_sItemMaxHp`, `m_sItemMaxMp` | wire `ItemMaxHp` 23, `ItemMaxMp` 24 |
| +0x1304 | i32 | `m_sItemAc` | wire `ItemPhyAc` 26 |
| +0x1308 | i32 | `m_sItemAp` | sum of the items' `Damage`; **not used by the attack formula**. The wire pair `ItemPhyAp` 25 matches by name only (the packet builder was not read) |
| +0x1310, +0x1314 | i32 | `m_sItemHitrate`, `m_sItemEvasionrate` | reset to **100**, then item columns added |
| +0x1318 … +0x132C | i32 ×6 | `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sMagicR`, `m_sDiseaseR`, `m_sPoisonR` | |
| +0x1330 … +0x1348 | i32 ×7 | `m_sDaggerR`, `m_sSwordR`, `m_sAxeR`, `m_sMaceR`, `m_sSpearR`, `m_sBowR`, `m_sJamadarR` | row 0 of the 3×7 block |
| +0x1350 … +0x1368 | i32 ×7 | `m_sSkillDaggerR` … `m_sSkillJamadarR` | row 1 |
| +0x1370 … +0x1388 | i32 ×7 | `m_sSecondarySkillDaggerR` … `m_sSecondarySkillJamadarR` | row 2 |
| +0x13C0, +0x13C4 | i32 | `m_IncreaseDamageSuccessRate`, `m_IncreaseDamageRate` | |
| +0x13EC | i32 | `m_IncreaseDungeonMonsterDamageRate` | |
| +0x14B4 | u8 | `m_byAPBonusAmount` | |
| +0x14C0 | i32 | `m_iAffectDamagePct` | |
| +0x14F8, +0x14FD, +0x14FE | i32, u8, u8 | `m_sAddArmourAc`, `m_bPctArmourAc`, `m_bAddWeaponDamage` | |
| +0x14FC | u8 | `m_bWeaponsDisabled` | |
| +0x1500 | i32 | `m_sACAmount` | |
| +0x1504 | i32 | `m_sTotalHit` | **the displayed attack** |
| +0x1508 | u8 | `m_bAttackAmount` | percent, neutral 100 |
| +0x1509 … +0x150C | u8 ×4 | `m_bAttackPassive{Warrior,Rogue,Mage,Priest}Amount` | |
| +0x150E | u8 | `m_bAttackAmountSecondary` | additive percent, neutral 0 |
| +0x150F | u8 | `m_bPlayerAttackAmount` | percent, neutral 100 |
| +0x1510 | u8 | `m_bBlockPhysical` | |
| +0x1514 | i32 | `m_HandAttack` | |
| +0x1518 | i32 | `m_sTotalAc` | **the displayed defence** |
| +0x151C, +0x1520 | i32 | `m_sACPercent`, `m_sACPercentSecondary` | neutral 100 and 0 |
| +0x1524 | i32 | `m_sSpecialPassiveACPercent` | pivot 100 |
| +0x1528, +0x152C | f32 | `m_fTotalHitrate`, `m_fTotalEvasionrate` | |
| +0x1534, +0x1538, +0x153C | i32 | `m_BonusAttack`, `m_BonusDefance`, `m_BonusDefanceSecondary` | |
| +0x1540, +0x1541 | u8 | `m_bHitRateAmount`, `m_sAvoidRateAmount` | neutral 100 |
| +0x1542 | u8 | `m_bResistanceBonus` | |
| +0x15AC, +0x15B0 | i32 | `m_byDaggerRAmount`, `m_byBowRAmount` | percent, neutral 100 |
| +0x15B7 | u8 | `m_bBlockMagic` | |
| +0x15B8 | i32 | `m_byRogueDamageToxicBoost` | |
| +0x1CC8 | f32 | `m_fRAttackSpeedMult` | |
| +0x1E30 | struct | `ClanBonuses` (`ClanBuffBonuses`): +0x1E40 `PhysicalDefBonusValue`, +0x1E44 `PhysicalDefBonusPercent`, +0x1E48 `ResistBonusValue`, +0x1E58 `MonsterAPBonusValue`, +0x1E5C `MonsterAPBonusPercent`, +0x1E68 `DEXStatBonusValue`, +0x1E70 `STRStatBonusValue` | |
| +0x1EA8, +0x20C0, +0x22D8, +0x24F0, +0x2708 | struct ×5 | `KingBonuses`, `AchievementBonuses`, `BattlePointRankingBonuses`, `ClanRankingBonuses`, `GrandMasterTitleBonus` (`ExternalTitleBonuses`, 0x218 each) | §1.8 |
| +0x2DD8 | TArray | `ItemArrayTableEquipment` of `ITEMTABLE` (0xF8) | the content row of each equipped item |
| +0x0C0C | struct | not reflected; `FRandomStream` (`InitialSeed` +0xC0C, `Seed` +0xC10) | §5 |

Unreflected offsets that the formulas read (all **OPEN**: behaviour is given, no name):

| Offset | Type | Behaviour | Next read that names it |
|---|---|---|---|
| +0x29B3 … +0x2AB1 | u8 ×255 | attack bonus percent by target type; byte `+0x29B2 + t`. `t` 1–4 = target class category (rune `ATTACKBONUSBY{WARRIOR,ROGUE,MAGE,PRIEST}`); `t` 10–249 = the value of the target's `OPEN(+0xF14)`; `+0x2AAE` and `+0x2AAF` are what `BONUS_MAXLIMIT` 43 and 44 call "Attack All Monster Bonus" and "Attack Special Monster Bonus" | the set-item applier `0x14577A550` |
| +0x2AB2 … +0x2BB0 | u8 ×255 | defence bonus percent by attacker type; byte `+0x2AB1 + t`; `+0x2BAD`, `+0x2BAE` = `BONUS_MAXLIMIT` 47, 48 "Defense All / Special Monster Bonus" | same |
| +0x0F14 | i32 | on a non-player target: 197–202 give a fixed damage; 10–249 index the attacker's bonus array | the NPC init that writes it (follow `InitNpcClinet`) |
| +0x0F18 | i32 | on a non-player target: `0xFF` selects the "special monster" bonus byte | same |
| +0x14B8 | u16 | the weapon damage `D` stored by the recalc | — (write-only here) |
| +0x14D4 | i32 | 1 or 3 on the target refuses a basic attack; 2 or 3 on the attacker refuses it | the type-4 buff apply |
| +0x14D8 | i32 | hit-absorb counter of the target | the apply of `MAGIC_TYPE4.BuffType` 248 |
| +0x14DC | i32 | final percent on `m_sTotalHit`, neutral 100 | type-4 buff apply |
| +0x14E0, +0x154C, +0x1554 | i32 ×3 | final percents on `m_sTotalAc`, neutral 100 | type-4 buff apply |
| +0x14E4 | i32 | one-shot percent of the damage burned from the target's mana | the apply of `BuffType` 253 |
| +0x14EC, +0x14F0 | i32 | threshold and percent of a damage scale on the target | type-4 buff apply |
| +0x14F4 | i32 | percent removed from row 0 of the weapon-kind block | type-4 buff apply |
| +0x1840 | i32 | flat damage added after the halving against a player | its writer (not found by address) |
| +0x0B90, +0x0B98 | i32 | sums of the rune lines `BOOSTCRITICALDAMAGE` (39) and `BOOSTEVERYDAMAGE` (42) — named by `ERuinType` | resolved (enum) |
| +0x0AAE … +0x0ABA, +0x15D9 … +0x15E0 | bytes / words | a debuff block inside the recalc (§1.6) | type-4 buff apply |
| +0x0AC8, +0x0AC9 | u8 | added to `+0x2AAE` / `+0x2BAD` in the recalc | their writer |
| +0x30E2 | u8 | the warrior's defence-passive point count (§1.6) | the skill-point array layout |
| +0x32EC | u32 | random seed used by `GetHitRate` when the caller is not a player | — |

### 0.4 Settings read from globals

Values are those in the analysed image. No direct write reference exists to this block, so it is filled through a pointer; **whether the server pushes other values is OPEN** (next read: a live read of `0x14BEEB5A4` in an official session; if it is 0.2 there too, the values stand). The port keeps each as a named setting.

| Address | Type | Value in image | Use |
|---|---|---|---|
| 0x14BEEB520 | i32 | 32500 (0x7EF4) | damage returned for a game-master R attack (§2.4) |
| 0x14BEEB52C | i32 | 2 | rogue variant of a type-1 skill with `Type` 2 (§2.5) |
| 0x14BEEB5A4 | f32 | 0.2 (0x3E4CCCCD) | random-range factor of the spread (R attack, type 1, type 2) |
| 0x14BEEB5A8 | f32 | 0.15 (0x3E19999A) | random-range factor of the rogue variants 2 and 4 |
| 0x14BEEB5AC, 0x14BEEB5B0 | f32 | 0.2, 0.3 | bounds of the extra type-2 multiplier |
| 0x14BEEB660 | u8 | 85 | upper bound of the warrior passive point count |
| 0x14BEEB692 | u8 | 1 | external title bonuses on |
| 0x14BEEB697 | u8 | 1 | `m_IncreaseDungeonMonsterDamageRate` on |
| 0x14BEEB699 | u8 | 1 | `m_IncreaseDamageRate` roll on |
| 0x14BEEB6C9 | u8 | 1 | weapon-kind mitigation applies against non-players |
| 0x14BEEB7C8 | f32 | 30.0 | cooldown in seconds of the rune critical bonus |
| 0x14BEEB7F4 | i32 | 25 | rune critical bonus percent |
| 0x14BEEB7FF, 0x14BEEB800, 0x14BEEB804 | u8, i32, i32 | 1, 150, 10 | extra damage against priests with base INT above the threshold |
| 0x14BEEB808 | i32 | 10 | fixed damage of the special mode below |
| 0x14BEEB818 | i32 | 2000 | cap of the one-shot mana burn |
| 0x14BEEB934, 0x14BEEB936 | u8 | 0, 0 | special mode: active when the first is non-zero or the second is 7 |
| 0x14C48DEF4 | i32 | 0 | percent chance of the extra type-2 multiplier |
| 0x14C48DF24, 0x14C48DF25 | u8 | 0, 0 | non-zero switches the type-1 / type-2 spread off |
| 0x14C48DFD2, 0x14C48DFD3 | u8 | 0, 0 | non-zero switches the attack / defend trigger hooks off |

### 0.5 Corrections to the earlier notes in `blockers.md`

The peer's structure pass misread several roles. The body says:

| Earlier statement | What the body does |
|---|---|
| `param_2` of `GetBasicAttackDamage` is the attacker | **`param_1` is the attacker, `param_2` the target.** The refusal messages go to `param_1` as "your target …" and the attack terms are read from `param_1` |
| `+0x1518` is the displayed attack, built from weapon `Damage` | `+0x1518` is `m_sTotalAc`, the **defence**; `+0x1504` `m_sTotalHit` is the attack. `+0x151C` is `m_sACPercent`, not a weapon input |
| `+0x1500` is a magic-attack component, `+0x1524` an attack variance | `m_sACAmount` and `m_sSpecialPassiveACPercent`: both are terms of the **target's defence** |
| `+0x2AB1[]`, `+0x29B2[]` are class-coefficient arrays, `+0x1509…` weapon-element percents | per-target-type bonus percent arrays (runes, sets); `+0x1509…+0x150C` are `m_bAttackPassive<Class>Amount`. `content.class_coefficient` is read only in the recalc |
| `FUN_1457c84d0` is an element add-on dispatcher | it sums the **external title bonuses** (king, achievement, rankings, grand master, nation) for one `EExternalBonusTypes` kind (§1.8) |
| P82's defence carries an unknown ×1.18 | 341 = (82 + 207) + (base STA 152 − 100). There is no 18 % factor |
| the 3×7 block at `+0x1330` holds seven damage types with base / item / buff rows | seven **weapon kinds** (dagger, sword, axe, mace, spear, bow, jamadar) × three sources (item, skill, secondary skill); the displayed defence is not in it |
| `GetACDamage` dispatches on the incoming damage type | on the **attacker's weapon** `Kind / 10`, slots 6 then 8 |
| `GetHitRate` returns a band 0–3 | 1–4: 1 great success, 2 success, 3 normal, **4 fail** |
| core `(atk × 2)/(def + 240)` replaces KO's `× 200` | the same thing: `ap` is already `m_sTotalHit × m_bAttackAmount` (neutral 100) |
| `0x1412B4150` is a "schedule skill apply task" | it is the 3-byte stub `xor al,al; ret` shared by many folded functions; `0x1412B4120` is `xor eax,eax; ret`. Calls that land there are server code compiled out of the client |

---

## 1. Stat recalc

`MMONativePlayer_RecalcDerivedStats_body` `0x1457C1070` `(self, bool send)`. Runs only for `m_unitType == 0`, under the critical section at `self+0x2DB0`.

### 1.1 Order of the body and who writes what

| Step | Function | Writes |
|---|---|---|
| 1 | `0x145738000(classId, &row)` | local copy of the `CLASS_COEFFICIENT` row (struct order = table order: `sClassNum`, `ShortSword`, `Sword`, `Axe`, `club`, `spear`, `Pole`, `Staff`, `bow`, `jamadar`, `hp`, `mp`, `SP`, `Ac`, `Hitrate`, `Evasionrate`). The body returns without changes when `row.sClassNum != classId` |
| 2 | `0x145737D40(baseClassIndex, self+0x2970)` | copy of the `CLASS_REDUCE` row of the own class (`ShieldDefenseRate` at `self+0x2988`) |
| 3 | inline (§1.4) | weapon damage `D`, weapon factor `c`, `m_HandAttack` |
| 4 | `0x1457BF640` (§1.2) | resets and sums every item-derived field; rune lines; set items; `m_TotalGearScore`; calls the weight recalc `0x1457BE220` |
| 5 | `0x145778220` | looks up the cape row of `PlayerCapeSkinID`; writes no combat field in this build |
| 6 | inline | `+0x2AAE += OPEN(+0xAC8)`, `+0x2BAD += OPEN(+0xAC9)`, each saturating at 255 |
| 7 | `0x145777FF0`, `0x145778A90` | reload `BattlePointRankingBonuses` (`+0x22D8`) and `GrandMasterTitleBonus` (`+0x2708`) from their tables |
| 8 | `0x145777DA0` | awake-level bonuses (`m_bAwakeLevel`): each entry through the rune-line adder of §1.3, a common list plus one per base class |
| 9 | `0x145779770` (§1.3) | clamps the summed bonuses to `BONUS_MAXLIMIT` |
| 10 | inline | `m_sMaxWeight`; **`m_sTotalHit`** (§1.5); **`m_sTotalAc`** (§1.6); **`m_fTotalHitrate`, `m_fTotalEvasionrate`** (§1.7); `m_bResistanceBonus`; the six resistances |
| 11 | `ComputeMaxHP` `0x1457BE520`, `ComputeMaxMP` `0x1457BE870` | `MaxHp`, `MaxMana` (verified earlier, `blockers.md`) |

Rows 1 and 2 of the weapon-kind block (`m_sSkill*R`, `m_sSecondarySkill*R`), `m_sACAmount`, `m_sACPercent`, `m_bAttackAmount` and the other percent fields are **not written by the recalc**; a buff writes them (partial, §8).

### 1.2 Item sums: `0x1457BF640`

Reset first: `m_sItemMaxHp`, `m_sItemMaxMp`, `m_sItemAc`, `m_sItemAp`, `m_sMaxWeightBonus`, `m_sItemWeight` = 0; **`m_sItemHitrate` = `m_sItemEvasionrate` = 100**; the five `…StatsItemBonus`, the six resistances and row 0 of the weapon-kind block = 0; `OPEN(+0xB80…+0xB9F)` = 0; `m_byAPBonusAmount` = 0; both 255-byte bonus arrays = 0.

Then for `slot` 0 … 39 (the loop stops at the first slot that is not below the counts of `EquipmentArray`, `EquipmentSlotDataExArray` and `ItemArrayTableEquipment`), with `inv = EquipmentArray[slot]` and `row = ItemArrayTableEquipment[slot]`, the item counts when all hold:

1. `inv.Duration != 0` or `inv.bFlag == 14` or `row.Kind == 252` or `row.Kind == 255`;
2. `row.Num != 0`;
3. `usable(self, row)` (`0x14579EDD0`): `ReqLevel ≤ m_bLevel ≤ ReqLevelMax`; `ReqRank ≤ rank`; `ReqTitle ≤ Title`; `row.Class == 0` or its category equals the own category; base STR/STA/DEX/INT/CHA (`+0x12CC…`) ≥ `ReqStr…ReqCha`; `row.Race` outside 10–26 or `Race − 10 == m_bRace`; a shield (`Kind/10 == 6`) is not usable while `m_bResHpType` is 3–10;
4. `m_bWeaponsDisabled == 0`, or the slot is neither 6 nor 8, or the item is a shield;
5. the slot is not one of 19, 20, 23–30, 36 (bags and craft tools add no stats).

Per counted item:

| Field | += | `ITEMTABLE` column (`content.item`) |
|---|---|---|
| `m_sItemMaxHp`, `m_sItemMaxMp` | | `MaxHpB`, `MaxMpB` |
| `m_sItemAc` | `Ac`; for a shield whose `Class` category differs from the wearer's: `idiv(ShieldDefenseRate × Ac, 100)` (`CLASS_REDUCE`: rogue 50, others 100) | `Ac` (`defense`) |
| `m_sItemAp` | | `Damage` |
| `m_b{Str,Sta,Dex,Int,Cha}StatsItemBonus` | | `StrB`, `StaB`, `DexB`, `IntelB`, `ChaB` |
| `m_sItemHitrate`, `m_sItemEvasionrate` | | `Hitrate`, `Evasionrate` |
| `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sMagicR` | | `FireR`, `ColdR`, `LightningR`, `MagicR` |
| `m_sDiseaseR` | | `CurseR` |
| `m_sPoisonR` | | `PoisonR` |
| `m_sDaggerR`, `m_sSwordR` | | `DaggerAc`, `SwordAc` |
| `m_sAxeR`, `m_sMaceR` | | `AxeAc`, `MaceAc` (the item struct stores mace before axe; the body crosses them correctly) |
| `m_sSpearR`, `m_sBowR`, `m_sJamadarR` | | `SpearAc`, `BowAc`, `JamadarAC` |

Then the item's four rune slots (§1.3), its elemental damage bytes, its gear score and its set rows (`0x14577A550`): all read by Phase 4 Task 12, `docs/phase-4/re-sets-runes.md`.

After the loop:

```
if m_sAddArmourAc > 0:  m_sItemAc = m_sItemAc + m_sAddArmourAc
else:                   m_sItemAc = idiv(m_bPctArmourAc * m_sItemAc, 100)     ; m_bPctArmourAc neutral = 100
p = OPEN(+0x14F4)
if p > 0: for each of the 7 row-0 fields R:  R = R - idiv(p * R, 100)
```

### 1.3 Rune lines and limits

A rune slot of `inv.Ruin` counts when `isSlotOpen != 0`, `SlotType ∉ {0, 1}`, and `LimitedSlot` is 0 or equals the code of the equipment slot (slot 0 → 2, 2 → 1, 6 → 4, 8 → 3, 9 → 6, 11 → 5, others 0). `MMO_Native_Player_AddItemBonusByType` `0x1457BD490` `(self, ERuinType type, i32 v)`:

| `ERuinType` | Effect |
|---|---|
| 2 `ACBONUS` | `m_sItemAc += v` |
| 3, 4 `HPBONUS`, `MPBONUS` | `m_sItemMaxHp`, `m_sItemMaxMp` `+= v` |
| 5 … 9 | the five `…StatsItemBonus` `+= v` |
| 10 … 15 | `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sPoisonR`, `m_sMagicR`, `m_sDiseaseR` `+= v` |
| 16 `ATTACKBONUS` | `m_byAPBonusAmount += clamp(v, 0, 255)` (u8 add, wraps) |
| 19 … 22 `ATTACKBONUSBY<CLASS>` | bytes `+0x29B3 … +0x29B6` `+= clamp(v, 0, 255)` |
| 23 … 26 `ACBONUSBY<CLASS>` | bytes `+0x2AB2 … +0x2AB5` `+= clamp(v, 0, 255)` |
| 29 … 34 `DAGGERAC` … `BOWAC` | `m_sDaggerR … m_sBowR += idiv(v, 2)` |
| 39 `BOOSTCRITICALDAMAGE`, 42 `BOOSTEVERYDAMAGE` | `OPEN(+0xB90)`, `OPEN(+0xB98)` `+= v` |

(17, 18, 27, 28, 35–38, 40, 41 feed experience, gold, weight, gathering and craft fields.)

`0x145779770` then clamps each field to `[0, limit]` with `limit = BONUS_MAXLIMIT[id].Value` (`content.bonus_max_limit`):

| id | Value | Field |
|---|---|---|
| 40 | 60 | `m_byAPBonusAmount` |
| 42 | 25 | `+0x29B3 … +0x29B6` (attack bonus by class) |
| 46 | 25 | `+0x2AB2 … +0x2AB5` (defence bonus by class) |
| 43, 44 | 40, 40 | `+0x2AAE`, `+0x2AAF` |
| 47, 48 | 30, 40 | `+0x2BAD`, `+0x2BAE` |
| 55 | 50 | `m_sDaggerR … m_sBowR` (six fields; `m_sJamadarR` is not clamped) |
| 56 | 300 | the six resistances |

### 1.4 Weapon damage `D` and weapon factor `c`

```
m_HandAttack = 0;  c: f32 = 0.0;  D: u16 = 0
if m_bWeaponsDisabled == 0:
    R = ItemArrayTableEquipment[6]                      ; taken only if both arrays hold more than 6 entries
    if R.Num != 0 and EquipmentArray[6].Duration > 0 and usable(self, R):
        c = factor(R.Kind / 10)                         ; table below, 0.0 when the kind has none
        D = (u16)(m_bAddWeaponDamage + (u16)R.Damage)
        if R.Duration == 0:  D = D >> 1                 ; the content row's Duration column
        m_HandAttack += D
    L = ItemArrayTableEquipment[8]                      ; same guards with index 8
    if L.Num != 0 and EquipmentArray[8].Duration > 0 and usable(self, L):
        k = L.Kind / 10
        if k == 7 or k == 8:                            ; a bow in the left hand replaces everything
            D = (u16)(m_bAddWeaponDamage + (u16)L.Damage);  c = row.bow
        else if cat(self) != 4:                         ; a priest ignores the left hand
            D = (u16)(D + (i16) idiv(m_bAddWeaponDamage + L.Damage, 2))
            if cat(self) != 1 and R.Num == 0:           ; no right-hand row at all
                c = factor(k)                           ; 0.0 when the kind has none
if cat(self) != 2 and D < 3:  D = 3                     ; every class but the rogue
OPEN(+0x14B8) = D
```

`factor(Kind / 10)` → `content.class_coefficient` column:

| `Kind / 10` | `EItemClass` | Column |
|---|---|---|
| 1 | 11 dagger | `short_sword` |
| 2 | 21, 22 sword | `sword` |
| 3 | 31, 32 axe | `axe` |
| 4, 18 | 41, 42 mace; 181 `MACE2` | `club` |
| 5 | 51 spear, 52 polearm | `spear` |
| 7, 8, 10 | 70 bow, 71 crossbow, 80 long bow, 100 launcher | `bow` |
| 11 | 110 staff | `staff` |
| 14 | (not in the enum) | `jamadar` |
| others | | none: `c` stays 0.0 |

`pole` is read by no branch. An unarmed character has `D = 3` (`0` for a rogue) and `c = 0.0`; the earlier "unarmed counts as Damage 1" was a fit artefact.

### 1.5 Attack: `m_sTotalHit` (`+0x1504`)

```
strBase = m_bStrStats                                          ; u8
baseAP  = (strBase > 150) ? strBase - 150 : 0
if strBase == 160: baseAP = baseAP - 1
strTotal = ext(1, strBase) + ext(2, strBase) + ClanBonuses.STRStatBonusValue
         + m_bStrStatsSkillBonus + strBase + m_bStrStatsItemBonus
dexTotal = m_bDexStatsItemBonus + ClanBonuses.DEXStatBonusValue + m_bDexStats
         + ext(1, m_bDexStats) + ext(4, m_bDexStats) + m_bDexStatsSkillBonus

if cat(self) == 2:  S = dexTotal;  add = 3                     ; rogue
else:               S = strTotal;  add = baseAP + 3

x: f32 = (((f32)D * c) * (f32)m_bLevel) * (f32)(u32)S
y: f32 = ((f32)(u32)(S + 40) * (f32)D) * 0.005f                ; 0.005f = 0x3BA3D70A
t      = (u16) trunc(x + y)                                    ; low 16 bits of the i32
v      = udiv((t + add) * (m_byAPBonusAmount + 100), 100)
m_sTotalHit = m_BonusAttack + v
b = ext(10, m_sTotalHit)                                       ; PhysicalAttack
m_sTotalHit = idiv((b + m_sTotalHit) * m_bAttackAmountSecondary, 100) + b + m_sTotalHit
if m_sTotalHit < 1: m_sTotalHit = 1
... (defence is computed here, §1.6) ...
if m_bAddWeaponDamage > 0: m_sTotalHit += 1
if OPEN(+0xAAE) != 0:  m_sTotalHit = max(idiv((u16)OPEN(+0xABA) * m_sTotalHit, 100), 1)
m_sTotalHit = idiv(m_sTotalHit * OPEN(+0x14DC), 100)           ; neutral 100; no lower clamp after this
```

`c` is the `class_coefficient` column of §1.4, `D` the weapon's `Damage` (+ `m_bAddWeaponDamage`), `m_bLevel` the level, `S` the total STR (DEX for a rogue). `ext(kind, value)` is §1.8 and is 0 for a character without title bonuses.

### 1.6 Defence: `m_sTotalAc` (`+0x1518`)

```
t = (i16) trunc((f32)(m_sItemAc + m_bLevel) * row.Ac)          ; class_coefficient.defense_factor
if m_sACPercent > 0:
    ac = idiv((ClanBonuses.PhysicalDefBonusPercent + m_sACPercentSecondary + m_sACPercent) * t, 100)
else:
    ac = 0
ac = ac + m_BonusDefanceSecondary + ext(9, ac)                 ; PhysicalDef
m_bResistanceBonus = 0
if cat(self) == 1:                                             ; warrior passive
    p = OPEN(+0x30E2)                                          ; u8 point count
    d = 10 if 6<=p<=31; 20 if 32<=p<=63; 30 if 64<=p<=69; 40 if 70<=p<=71; 50 if 72<=p<=79;
        60 if 80<=p<=CFG[0x14BEEB660]; else 0
    r = 20 if 8<=p<=15; 40 if 16<=p<=27; 60 if 28<=p<=39; 80 if 40<=p<=49;
        100 if 50<=p<=CFG[0x14BEEB660]; else 0
    if L.Num == 0 or L.Kind / 10 != 6:  d = d >> 1;  r = r >> 1  ; no shield in slot 8 (L of §1.4)
    m_bResistanceBonus = r
    ac = idiv(d * ac, 100) + ac
if classId == 0xFF and hp < idiv(MaxHp * 30, 100):  ac = ac + idiv(ac * 20, 100)   ; dead for real classes
if m_sAddArmourAc > 0 or m_bPctArmourAc > 100:  ac = ac + 1
sta = m_bStaStats                                              ; base STA, u8
if cat(self) == 2 and sta > 182:  ac = ac + 82
else if sta > 100:                ac = ac + (sta - 100)
if m_bIntStats > 100:  m_bResistanceBonus += (u8) idiv(m_bIntStats - 100, 2)
m_bResistanceBonus += (u8) ClanBonuses.ResistBonusValue
ac = ClanBonuses.PhysicalDefBonusValue + m_BonusDefance + ac
m_sTotalAc = max(ac, 1)
... six resistances: each m_s<X>R += ext(11..16, m_s<X>R); then the debuff block ...
if OPEN(+0xAAE) != 0:
    if (u16)OPEN(+0xAB6) != 0:  m_sTotalAc = m_sTotalAc - (u16)OPEN(+0xAB6)
    else:                       m_sTotalAc = idiv((u16)OPEN(+0xAB8) * m_sTotalAc, 100)
    m_sTotalAc = max(m_sTotalAc, 1)
m_sTotalAc = idiv(idiv(idiv(OPEN(+0x154C) * m_sTotalAc, 100) * OPEN(+0x14E0), 100) * OPEN(+0x1554), 100)
m_sTotalAc = max(m_sTotalAc, 1)
```

The debuff block between the two parts only changes the six resistances (flat subtraction with the bytes `OPEN(+0xAAF…+0xAB4)`, and a flat or percent form with the words `OPEN(+0x15DC…+0x15E0)` selected by `OPEN(+0x15DA)`); it stores fire, cold and lightning through `(i16)`. It is not needed for attack and defence.

### 1.7 Hit rate and evasion

```
m_fTotalHitrate     = ((((row.Hitrate     * (f32)m_bLevel) * (f32)dexTotal) + 1.0f) * (f32)m_sItemHitrate)
                      * ((f32)(m_bHitRateAmount   / 100) * 0.01f)
m_fTotalEvasionrate = ((((row.Evasionrate * (f32)m_bLevel) * (f32)dexTotal) + 1.0f) * (f32)m_sItemEvasionrate)
                      * ((f32)(m_sAvoidRateAmount / 100) * 0.01f)
```

`dexTotal` is the i32 of §1.5 for every class. `m_bHitRateAmount / 100` is an **integer** division of the u8 (100–199 → 1, below 100 → 0, 200–255 → 2). `0.01f` = `0x3C23D70A`, `1.0f` = `0x3F800000`. `row.Hitrate` and `row.Evasionrate` are `class_coefficient.hit_rate` and `evasion_rate`; this settles that table's open question 1.

### 1.8 External title bonuses: `ext(kind, value)`

`0x1457C84D0` `(self, source = 7, EExternalBonusTypes kind, i32 value, includeNegative = 1)` → i32. Returns 0 when `CFG[0x14BEEB692] == 0`.

Every source holds one `ExtraBonusInfo { i32 Value; bool IsPercent }` per kind. The kind selects the member of `ExternalTitleBonuses`: 1 and 2 → `Stat_Str` (both read the same member), 3 → `Stat_Hp`, 4 → `Stat_Dex`, 5 → `Stat_Int`, 6 → `Stat_Mp`, 7 → `MaxHp`, 8 → `MaxMP`, 9 → `PhysicalDefense`, 10 → `PhysicalAP`, 11–16 → the six resistances, 26–29 → `Against{Warrior,Rogue,Mage,Priest}PhyAP`, 30 → `AgainstAllMonstersPhyAP`, 31–34 → `Against{Warrior,Rogue,Mage,Priest}PhyDef`, 35 → `AgainstAllMonstersPhyDef`.

```
sum = 0
for src in [KingBonuses,
            the nation-wide timed block (only while its EndDate > now),
            AchievementBonuses, BattlePointRankingBonuses, ClanRankingBonuses, GrandMasterTitleBonus]:
    e = src[kind]
    if e.IsPercent:  sum += idiv(e.Value * value, 100)
    else:            sum += abs(e.Value)            ; a negative flat value is added as its magnitude
return sum
```

The nation-wide block is copied from the game state by `m_bNation` (1 or 2). For a character without any of these systems `ext` is 0; the anchors reproduce with 0.

### 1.9 Worked examples (test vectors, all captured)

Class 112: `club` = 0.00025f (`0x3983126F`), `Ac` = 1.0, `Hitrate` = `Evasionrate` = 0.015f. Both clubs are `Kind` 42. All percent fields neutral, `ext` = 0.

| Case | Inputs | `x` | `y` | `t` | `add` | `m_sTotalHit` | Captured |
|---|---|---|---|---|---|---|---|
| P57, club 88 | D 88, L 57, S 228+16 = 244, base STR 228 | 305.97601 | 124.96000 | 430 | 78 + 3 | **511** | 511 ✓ |
| P57, club 116 | D 116 | 403.33203 | 164.72000 | 568 | 81 | **649** | 649 ✓ |
| P57, unarmed | D 3 (floor), c 0.0 | 0.0 | 4.26 | 4 | 81 | **85** | 85 ✓ |
| P82, D 156 | L 82, S 255+45 = 300, base STR 255 | 959.39996 | 265.19998 | 1224 | 105 + 3 | **1332** | 1332 ✓ |

| Case | `m_sItemAc` + level | × `Ac` → `t` | STA term | `m_sTotalAc` | Captured |
|---|---|---|---|---|---|
| P57 (cap, vest, gloves) | 79 + 57 | 136 | base 60: none | **136** | 136 ✓ |
| P57 (+ pants, boots) | 127 + 57 | 184 | none | **184** | 184 ✓ |
| P82 | 207 + 82 | 289 | base 152 − 100 = 52 | **341** | 341 ✓ |

Hit rate: P57 (DEX 55 + 5) `m_fTotalHitrate` = `m_fTotalEvasionrate` = 52.3 (`0x42513333`); P82 (DEX 55) = 68.65 (`0x42894CCD`). Not on the wire; computed vectors.

The anchors prove that the percent terms of the recalc were neutral on both characters: `OPEN(+0x14DC)` = 100; `PhysicalDefBonusPercent + m_sACPercentSecondary + m_sACPercent` = 100 with `m_sACPercent > 0`; and `OPEN(+0x154C)`, `OPEN(+0x14E0)`, `OPEN(+0x1554)` together scale by exactly 1 (100 each is the only plausible reading).

**Status:** verified from body; 7 of 7 captured anchors exact. **Partial:** the set-item applier `0x14577A550`, and the buff code that writes the percent fields and rows 1–2 of the weapon-kind block (§8).

---

## 2. Basic attack damage

- Native entry `GetDamagePlayerAtackDamege(pTarget)` `0x145527130` → wrapper `MMONativePlayer_GetBasicAttackDamage_body` `0x145786EB0` `(A, T)` → tail call `GetDamage(A, T, S = null)` at **`0x1457A79E0`**.
- `0x1457A79E0` `(A, T, S)` is the shared physical damage function. `A` = attacker, `T` = target, `S` = `MAGIC_TABLE` row or null. `GetDamageBluePrintUnit` (`0x145786B60`) reaches the same code with `S` looked up from a skill id. Returns the damage as i32.

### 2.1 Refusals of the wrapper (in order; each returns 0)

1. `T` null, not an `MMO_Native_Player`, or flagged for destruction.
2. `T.vtable[0x1060](T) != 0` — **OPEN**: which predicate sits in that slot (next read: the class vtable; the same call guards `GetACDamage`).
3. `T.OPEN(+0x14D4)` is 1 or 3 → message to `A` "Basic Attack Failed - Your target was protected by a defensive skill."
4. `A.OPEN(+0x14D4)` is 2 or 3 → message to `A` "Basic Attack Failed. (Cancelled by Debuff skill.)"
5. `T.m_unitType == 0` and `T.OPEN(+0x14D8) > 0` → the counter is decremented; when it reaches 0 the buff of `MAGIC_TYPE4.BuffType` 248 is removed from `T` (`0x1456219B0(0xF8, T, 1, 0, 0)`); messages "Damage absorbed …" to both.
6. Otherwise the trigger hooks run (`0x1457C30C0(A, T, 7, 0)` unless `CFG[0x14C48DFD2]`; `0x1457C39C0(T, T, 8, 0)` for a player target unless `CFG[0x14C48DFD3]`; both **not read**), then `GetDamage`.

`GetDamage` repeats checks 1, 2 and 5 for its other callers, and for a player target returns `CFG[0x14BEEB808]` (10) at once when `CFG[0x14BEEB934] != 0` or `CFG[0x14BEEB936] == 7` (inactive in the image).

### 2.2 Defence term `ac` and attack term `ap`

**Player target** (`T.m_unitType == 0`):

```
pct = T.m_sSpecialPassiveACPercent
if pct > 100:  adj =  idiv((pct - 100) * T.m_sTotalAc,  100)
else:          adj =  idiv((100 - pct) * T.m_sTotalAc, -100)        ; = -(((100-pct) * ac) / 100)
ac = max(T.m_sACAmount + T.m_sTotalAc + adj, 0)
ac = idiv((T.u8[+0x2AB1 + cat(A)] + 100) * ac, 100)                 ; rune ACBONUSBY<class of A>

base = A.m_bAttackAmount * A.m_sTotalHit                            ; u8 * i32
ap   = idiv((A.u8[+0x29B2 + cat(T)] + 100) * idiv(A.m_bPlayerAttackAmount * base, 100), 100)
if cat(T) in 1..4:
    ap = ap + ext_A(25 + cat(T), ap)                                ; 26..29 PhysicalAttackAgainst<class of T>
    p  = A.m_bAttackPassive<class of T>Amount                       ; +0x1508 + cat(T)
    if p != 0:  ap = idiv((p + 100) * ap, 100)
i = baseClassIndex(A)
if i in 0..3:  ac = ac + ext_T(31 + i, ac)                          ; 31..34 PhysicalDefenseAgainst<class of A>
```

For category 0 the two array reads land on `T.u8[+0x2AB1]` and `A.u8[+0x29B2]` (the last byte of the other array and the `isPlayerBow` byte); no playable class has category 0.

**Other target** (`T.m_unitType != 0`):

```
ac   = max(idiv(T.m_sTotalAc * T.m_sACPercent, 100) + T.m_sACAmount, 0)
base = A.m_bAttackAmount * A.m_sTotalHit
ty   = T.OPEN(+0xF14)
if ty == 197 or ty == 200:  return 1
if ty == 198 or ty == 201:  return 10
if ty == 199 or ty == 202:  return 20
if 10 <= ty <= 249:  base = idiv((A.u8[+0x29B2 + ty] + 100) * base, 100)
if T.m_unitType in {1, 2} and T.OPEN(+0xF18) == 0xFF:
    ap = idiv((A.u8[+0x2AAF] + 100) * base, 100)
else:
    ap = idiv((A.u8[+0x2AAE] + 100) * base, 100)
    ap = ap + ext_A(30, ap)                                         ; PhysicalAttackAgainstMonster
ap = idiv((A.ClanBonuses.MonsterAPBonusPercent + 100) * ap, 100) + A.ClanBonuses.MonsterAPBonusValue
```

A monster's `m_sTotalAc`, `m_sACPercent`, `m_sACAmount`, hit rate and evasion come from the server's monster data, which the client does not hold (observation, K134).

### 2.3 Core

```
hitB = idiv(ap * 2, ac + 240)             ; i32 idiv; 240 = 0xF0
```

With neutral amounts `ap = 100 × m_sTotalHit`, so this is `m_sTotalHit × 200 / (ac + 240)`.

### 2.4 Basic attack (`S == null`)

```
rate = (A.m_fTotalHitrate / T.m_fTotalEvasionrate) + 1.0f
band = GetHitRate(A, rate)                                       ; §4, one draw
if band in {1, 2, 3}:
    if A.m_bAuthority == 0 and CFG[0x14BEEB520] != 0:
        return CFG[0x14BEEB520]                                  ; 32500; nothing below runs
    r   = RandRange(A.stream, 0, trunc((f32)hitB * CFG[0x14BEEB5A4]))      ; §5, one draw
    dmg = trunc(((f32)r * 0.3f) + ((f32)hitB * 0.85f))           ; 0.3f = 0x3E99999A, 0.85f = 0x3F59999A
else:
    dmg = 0
```

The three hit bands give the same damage; only band 4 differs. With the image's factor 0.2 a hit lies in `[0.85 × hitB, 0.85 × hitB + 0.3 × trunc(0.2 × hitB)]`, about **0.85 to 0.91 × hitB** (HDKO's form spans 0.85 to 1.15). This is the sharpest prediction for the N1 spread check.

### 2.5 Skill branches (`S != null`; needed by Task 25, same body)

```
blocked = (S.Moral as u8) in {10, 35, 36, 37} ? T.m_bBlockMagic : T.m_bBlockPhysical
if blocked != 0: return 0
hitB as in 2.3

if S.Type1 == 1:
    row = MAGIC_TYPE1[S.iNum];  if none: return 0
    h: u16 = (u16)row.hit
    if T.m_unitType == 0:
        h = (u16) by ClassType of T (classId % 100):
              1,5,6 -> row.sHitForWarriors;  2,7,8 -> row.sHitForRogues;  3,9,10 -> row.sHitForMages
              4,11,12 -> (T.m_bStrStats <= 150) ? row.sHitForPriests : row.sHitForPriestAttacker
              else -> row.sHitForKurians
    if row.Type != 0:  band = (row.Hitrate < RandRange(A.stream, 0, 100)) ? 4 : 2
    else:              band = GetHitRate(A, ((A.m_fTotalHitrate / T.m_fTotalEvasionrate) * (f32)row.Hitrate) * 0.01f)
    wide = false
    if row.Type != 2:
        d = trunc(((f32)h * 0.01f) * (f32)hitB)
    else if cat(A) == 2 and CFG[0x14BEEB52C] == 2:
        d = trunc((((f32)(A.m_bAttackAmount * A.m_sTotalHit) * (f32)h) * 0.01f) * 0.01f);  wide = true
    else if cat(A) == 2 and CFG[0x14BEEB52C] == 3:
        d = trunc((((f32)(A.m_bAttackAmount * A.m_sTotalHit) * (f32)h) * 0.0125f) * 0.01f)
    else if cat(A) == 2 and CFG[0x14BEEB52C] == 4:
        d = trunc(((((f32)h * 0.01f) * (f32)ap) * 0.01f));  wide = true
    else:
        d = trunc((((f32)(A.m_bAttackAmount * A.m_HandAttack) * (f32)h) * 0.0125f) * 0.01f)     ; 0.0125f = 0x3C4CCCCD
    if band in {1,2,3}:
        if CFG[0x14C48DF24] == 0:
            r = RandRange(A.stream, 0, trunc((f32)d * (wide ? CFG[0x14BEEB5A8] : CFG[0x14BEEB5A4])))
            d = (i16) trunc((((f32)r * 0.3f) + (f32)d) + 0.99f)                                ; 0.99f = 0x3F7D70A4
        dmg = d
    else: dmg = 0

else if S.Type1 == 2 or S.iNum in {30161095, 30326375, 30326349, 30325365, 30160685, 30160085}:
    row = MAGIC_TYPE2[S.iNum];  if none: return -1
    if row.HitType in {1, 2}:  band = (row.Hitrate < RandRange(A.stream, 0, 100)) ? 4 : 2
    else:                      band = GetHitRate(A, ((A.m_fTotalHitrate / T.m_fTotalEvasionrate) * (f32)row.Hitrate) * 0.01f)
    count = row.NeedArrow
    a: u16 = T.m_unitType == 0 ? by ClassType of T: sAddDamageWarriors / Rogues / Mages / Priests, else Kurians
                               : row.sAddDamageKurians
    d = trunc(((f32)a * 0.01f) * (f32)hitB)
    if band in {1,2,3}:
        if CFG[0x14C48DF25] == 0:
            q = RandRange(A.stream, 1, 100)
            r = RandRange(A.stream, 0, trunc((f32)d * CFG[0x14BEEB5A4]))
            d = (i16) trunc((((f32)r * 0.3f) + ((f32)d * 0.6f)) + 0.99f)                       ; 0.6f = 0x3F19999A
            if q < (A.m_unitType == 0 ? CFG[0x14C48DEF4] : 0):
                f = GetFraction(A.seed)                                                        ; §5, direct
                m = (f32)(((f64)f * ((f64)CFG[0x14BEEB5B0] - (f64)CFG[0x14BEEB5AC])) + (f64)CFG[0x14BEEB5AC])
                d = (i16) trunc(m * (f32)d)
        dmg = d
    else: dmg = 0

else:
    dmg = 0 ; band = 1 ; the type-2 spread above still runs with d = 0 and consumes two draws
```

`AddDamage` of both skill tables is not read by this function.

### 2.6 After the hit roll, in order

```
count = (the type-2 row's NeedArrow, else 0)
if A.m_unitType == 0 and cat(A) == 3 and S != null:      ; a mage using a skill: GetMagicDamage is NOT called
    builds a skill-instance record (0x145733D70, 0x145742210); if its field at +0x88 is set:
        dmg = call(0x1412B4120)(record, T, -dmg, …)        ; the target is the stub `xor eax,eax; ret`: server code,
                                                           ; not in the client. Otherwise dmg is unchanged
else:
    dmg = GetMagicDamage(A, dmg, T, count, &hpLeech, &o2, &o3, &reflect)     ; 0x14578AC90, other pass
dmg = GetACDamage(A, dmg, T)                                                 ; §3

if T.m_unitType == 0:
    if cat(A) == 2 and T.m_byRogueDamageToxicBoost > 0 and (S == null or S.Type1 in {1, 2}):
        dmg = dmg + idiv(T.m_byRogueDamageToxicBoost * dmg, 100)
    dmg = idiv(dmg, 2)                                       ; halving against a player
    if T.m_iAffectDamagePct != 100:                          ; tested on the TARGET ...
        dmg = idiv(dmg * A.m_iAffectDamagePct, 100)          ; ... multiplied by the ATTACKER's value
    if A.OPEN(+0x1840) > 0:  dmg = dmg + A.OPEN(+0x1840)
else if A.u8[+0x168] == 3 and A.CurrentRomType == 4 and A.m_IncreaseDungeonMonsterDamageRate > 0 and CFG[0x14BEEB697] != 0:
    dmg = idiv(dmg * A.m_IncreaseDungeonMonsterDamageRate, 100) + dmg

ch = A.m_IncreaseDamageSuccessRate
if ch > 0 and A.m_IncreaseDamageRate > 0 and CFG[0x14BEEB699] != 0:
    if count > 1 and ch != 10000:  ch = idiv(ch, count)
    if RandRange(A.stream, 1, 10000) <= ch:
        dmg = dmg + idiv(dmg * A.m_IncreaseDamageRate, 100)

if T.m_unitType == 0:
    if T.OPEN(+0x14EC) > 0 and T.OPEN(+0x14F0) > 0 and idiv(T.hp, T.MaxHp) * 100 >= T.OPEN(+0x14EC):
        dmg = idiv(T.OPEN(+0x14F0) * dmg, 100)               ; the integer quotient is 1 only at full HP
    if CFG[0x14BEEB7FF] != 0 and cat(T) == 4 and T.m_bIntStats > CFG[0x14BEEB800]:
        dmg = idiv((CFG[0x14BEEB804] + 100) * dmg, 100)      ; +10 % against a priest with base INT above 150
    if A.OPEN(+0xB90) > 0 and (CFG[0x14BEEB7C8] == 0.0 or A.i64[+0x1BF8] <= now):
        if RandRange(A.stream, 1, 10000) <= A.OPEN(+0xB90) * 100:
            bonus = idiv(dmg * CFG[0x14BEEB7F4], 100);  dmg = dmg + bonus
            A.i64[+0x1BF8] = now + (i64) floor((f64)((CFG[0x14BEEB7C8] * 1e7f) + 0.5f))   ; ticks of 100 ns
            message to A "RuneCriticalDamageBoostedMele" with |bonus|

if dmg > 0 and A.OPEN(+0xB98) != 0:  dmg = dmg + A.OPEN(+0xB98)
if A.OPEN(+0x14E4) > 0:
    v = min(idiv(A.OPEN(+0x14E4) * dmg, 100), CFG[0x14BEEB818])
    change T's mana by -v  (0x14577C690);  A.OPEN(+0x14E4) = 0;  remove the buff of BuffType 253 from A
apply the leech results: 0x145778CB0(A, dmg, T, hpLeech, o2, o3, reflect)
return dmg
```

`A.u8[+0x168]` is an engine field (**OPEN**). The four out-values belong to the `GetMagicDamage` pass; the messages in `0x145778CB0` show their order: 1 "HP leeched" (attacker heals `idiv(dmg × v, 100)`), 2 "MP leeched" (attacker), 3 "MP Burned to target", 4 "Damage Reflected" (player target only).

**Clamps:** `ac ≥ 0`; the `(i16)` wrap of skill damage; the mana-burn cap. There is **no damage cap and no "at least 1"** in this function; the HP clamp is in `ApplyDamageServerNative`. A missed attack still passes `0` through `GetMagicDamage`, so an elemental add-on can land on a miss.

**Draw order of one R attack:** `GetHitRate` → spread → the draws inside `GetMagicDamage` → the `m_IncreaseDamageRate` roll (if armed) → the rune critical roll (if armed).

### 2.7 Worked examples

All with neutral percent fields, no title, rune or buff terms, both sides class 112, and `GetMagicDamage` taken as the identity (the captured clubs carry `PoisonDamage`, so a full vector needs that pass). `m_fTotalHitrate / m_fTotalEvasionrate` from §1.9.

| # | Attacker `m_sTotalHit` | Target | `ac` | `ap` | `hitB` | spread max `trunc(0.2 × hitB)` | hit damage | after `idiv(·, 2)` |
|---|---|---|---|---|---|---|---|---|
| 1 | 511 | player, `m_sTotalAc` 136 | 136 | 51100 | 271 | 54 | 230 … 246 | 115 … 123 |
| 2 | 1332 | player, 341 | 341 | 133200 | 458 | 91 | 389 … 416 | 194 … 208 |
| 3 | 85 (unarmed) | player, 136 | 136 | 8500 | 45 | 9 | 38 … 40 | 19 … 20 |
| 4 | 511 | monster with `m_sTotalAc` 20, `m_sACPercent` 100 (assumed values) | 20 | 51100 | 393 | 78 | 334 … 357 | not halved |
| 5 | 511, rune `ATTACKBONUSBYPRIEST` 10 | player 136 with `ACBONUSBYPRIEST` 5 | 142 | 56210 | 294 | 58 | 249 … 267 | 124 … 133 |

Example 1 with fixed seeds (`rate` = 52.3 / 52.3 + 1.0 = 2.0; seed = `A.Seed` before the call):

| Seed before | `GetHitRate` n → band | spread `r` | damage | halved | Seed after |
|---|---|---|---|---|---|
| 0x00000000 | 2113 → 2 | 33 | 240 | 120 | 0x9D6F2492 |
| 0x00000001 | 2570 → 2 | 17 | 235 | 117 | 0x51D3D78B |
| 0x12345678 | 5836 → 3 | 47 | 244 | 122 | 0xDD56AF4A |
| 0xDEADBEEF | 6743 → 3 | 35 | 240 | 120 | 0xA48C0909 |

`m_sSpecialPassiveACPercent`: target 136 with `m_sACAmount` 20 and the percent at 80 → `ac` = 136 + 20 − 27 = 129; at 130 with amount 0 → 136 + 40 = 176.

Skill vector (`Superior Impact` 30156912: `MAGIC_TYPE1.Type` 1, `Hitrate` 100, `hit` 290): attacker 1332, a monster with assumed `ac` 50 → `hitB` = 918; the roll never fails (`100 < RandRange(0,100)` is never true); `d` = trunc(2.9 × 918) = 2662; spread max 532; damage 2662 … 2822.

The captured kills are censored (≥ 20 and ≥ 210); every example above is consistent with them.

**Status:** verified from body (wrapper and `0x1457A79E0`, machine code). **Partial:** `GetMagicDamage` internals (other pass); the magic damage of a mage's skill is a client stub; `vtable[0x1060]`; `OPEN(+0xF14)`, `OPEN(+0xF18)`; the source of the settings (§0.4).

---

## 3. Weapon-kind mitigation: `GetACDamage`

`MMONativePlayer_GetACDamage_body` `0x145785D00` `(A, i32 dmg, T)` → i32.

```
if T null / flagged / T.vtable[0x1060](T) != 0:  return 0
if A.m_unitType != 0 or A.m_bWeaponsDisabled != 0:  return dmg
applied = false
for slot in [6, 8]:                                    ; WeaponRight, then WeaponLeft
    inv = A.EquipmentArray[slot]
    if inv.ItemNum == 0 or inv.Duration == 0:  continue
    W = A.ItemArrayTableEquipment[slot];  if W.Num == 0:  continue
    k = W.Kind / 10                                    ; u8 division

    if T.m_unitType == 0:                              ; ---- player target
        if applied: continue                           ; only the first matching weapon counts
        col = column(k);  if none: continue            ; does not set `applied`
        s = T.row2[col] + T.row1[col] + T.row0[col]    ; secondary skill + skill + item
        if k == 1:              dmg = dmg + 2 * idiv(idiv(s * T.m_byDaggerRAmount, -200) * dmg, 100)
        else if k in {7, 8}:    dmg = dmg + 2 * idiv(idiv(s * T.m_byBowRAmount,    -200) * dmg, 100)
        else if k == 14:        dmg = dmg +     idiv(s * dmg, -200)
        else:                   dmg = dmg + 2 * idiv(s * dmg, -200)        ; sword, axe, mace, spear
        applied = true

    else:                                              ; ---- other target; both weapons count
        if CFG[0x14BEEB6C9] == 0:  return dmg          ; tested once, before the loop
        col = column(k);  if none: continue
        cv = T.row0[col]                               ; item row only
        use = (k == 1 or k in {7, 8}) ? (cv != 0)
            : (k == 14)               ? (cv > 0 or T.m_sBowR < 0)
            :                           (cv > 0 or T.m_sDaggerR < 0)
        if use:  dmg = dmg + idiv(cv * dmg, -100)
return dmg
```

`column(k)`: 1 → dagger, 2 → sword, 3 → axe, 4 and 18 → mace, 5 → spear, 7 and 8 → bow, 14 → jamadar; no column for 6 (shield), 10, 11 (staff) and the rest. `row0` = `m_s<Kind>R` (`+0x1330…`), `row1` = `m_sSkill<Kind>R` (`+0x1350…`), `row2` = `m_sSecondarySkill<Kind>R` (`+0x1370…`).

Constants: `0xAE147AE1` (−1374389535) with `sar 6` = ÷(−200), with `sar 5` = ÷(−100); `0x51EB851F` with `sar 5` = ÷100. All integer; no float.

Meaning: against a player the summed resistance `s` is a straight percent for sword, axe, mace and spear (`dmg − 2 × trunc(s × dmg / 200)`), scaled by the `…RAmount` percent for dagger and bow, and half strength for a jamadar. Against a monster only the item row applies, at `trunc(cv × dmg / 100)`.

| # | Case | Result |
|---|---|---|
| 1 | player target, sword, `s` = 30, dmg 300 | 300 + 2 × idiv(9000, −200) = 300 − 90 = **210** |
| 2 | player target, sword, `s` = 33, dmg 215 | 215 + 2 × idiv(7095, −200) = 215 − 70 = **145** |
| 3 | player target, dagger, `s` = 25, `m_byDaggerRAmount` 100, dmg 300 | idiv(2500, −200) = −12; idiv(−3600, 100) = −36; 300 − 72 = **228** (not 225: the order of truncation matters) |
| 4 | player target, jamadar, `s` = 30, dmg 300 | 300 − 45 = **255** |
| 5 | monster target, mace, `m_sMaceR` 15, dmg 300 | 300 + idiv(4500, −100) = **255** |

Both captured clubs are maces and no target had mace resistance, so the anchors pass through unchanged.

**Status:** verified from body (machine code). Open only: who writes rows 1 and 2 (§8).

---

## 4. Hit roll: `GetHitRate`

Native entry `0x14552A530` → body **`0x1457891F0`** `(self, f32 rate)` → u8. Ghidra had no function there; one was created (`FUN_1457891f0`).

```
seed = (self.m_unitType == 0) ? &self.u32[+0xC10] : &self.u32[+0x32EC]
*seed = *seed * 0x0BB38435 + 0x3619636B                    ; §5
f = f32_from_bits((*seed >> 9) | 0x3F800000) - 1.0f        ; [0, 1)
n = trunc(f * 10000.0f)                                    ; 0 … 9999; 10000.0f = 0x461C4000
pick the first row with rate >= threshold (f32 compare; a NaN falls to the last row)
return 1 if n <= a;  2 if n <= b;  3 if n <= c;  else 4
```

| `rate ≥` | band 1 (great success) | band 2 (success) | band 3 (normal) | band 4 (fail) |
|---|---|---|---|---|
| 5.0 | 0 … 3499 | 3500 … 7499 | 7500 … 9799 | 9800 … 9999 (2 %) |
| 3.0 | 0 … 2499 | 2500 … 5999 | 6000 … 9599 | 9600 … 9999 (4 %) |
| 2.0 | 0 … 1999 | 2000 … 4999 | 5000 … 9399 | 9400 … 9999 (6 %) |
| 1.25 | 0 … 1499 | 1500 … 3999 | 4000 … 9199 | 9200 … 9999 (8 %) |
| 0.8 (`0x3F4CCCCD`) | 0 … 999 | 1000 … 2999 | 3000 … 8999 | 9000 … 9999 (10 %) |
| 0.5 | 0 … 799 | 800 … 2499 | 2500 … 7999 | 8000 … 9999 (20 %) |
| 0.33 (`0x3EA8F5C3`) | 0 … 599 | 600 … 1999 | 2000 … 6999 | 7000 … 9999 (30 %) |
| 0.2 (`0x3E4CCCCD`) | 0 … 399 | 400 … 1499 | 1500 … 5999 | 6000 … 9999 (40 %) |
| otherwise | 0 … 199 | 200 … 999 | 1000 … 4999 | 5000 … 9999 (50 %) |

Inputs (callers):

| Caller | `rate` |
|---|---|
| basic attack (§2.4) | `A.m_fTotalHitrate / T.m_fTotalEvasionrate + 1.0f` |
| type-1 skill with `Type` 0, type-2 skill with `HitType` not 1 or 2 | `(A.m_fTotalHitrate / T.m_fTotalEvasionrate) × Hitrate × 0.01f` |
| unit against a non-player (§7) | `A.m_fTotalHitrate / T.m_fTotalEvasionrate` |

`m_fTotalHitrate` and `m_fTotalEvasionrate` are §1.7; `class_coefficient.hit_rate` and `evasion_rate` enter only there. Because of the `+ 1.0`, a basic attack between players never falls below the 1.25 row unless the ratio is under 0.25, so its miss chance is 8 % or less.

Vectors (seed before → n): `0x00000000` → 2113; `0x00000001` → 2570; `0x12345678` → 5836; `0xDEADBEEF` → 6743. With `rate` 2.0 these are bands 2, 2, 3, 3; with `rate` 0.4 (row 0.33) bands 3, 3, 3, 3; with `rate` 0.1 bands 3, 3, 4, 4.

**Status:** verified from body (machine code).

---

## 5. Random generator

The combat functions use Unreal's `FRandomStream`, one per unit at `+0xC0C` (`InitialSeed` i32 at `+0xC0C`, `Seed` at `+0xC10`). `GetHitRate` uses a second seed at `+0x32EC` when its caller is not a player; `RandRange` always uses `+0xC10`.

| Operation | Definition |
|---|---|
| mutate | `Seed = Seed × 196314165 + 907633515 (mod 2³²)`; multiplier `0x0BB38435`, increment `0x3619636B`, modulus 2³² (full period: the multiplier is 1 mod 4 and the increment is odd) |
| `GetFraction()` | mutate, then the f32 whose bits are `0x3F800000` OR `(Seed >> 9)`, minus `1.0f`: the top 23 bits, a value `j / 2²³` in `[0, 1)` |
| `RandRange(min, max)` at `0x145686F30` | `range = max − min + 1` (i32). If `range ≤ 0`: return `min` **without mutating**. Else `min + trunc(GetFraction() × (f32)range)` |

Both ends are inclusive: `RandRange(0, 54)` returns 0 … 54, `RandRange(1, 10000)` 1 … 10000, `RandRange(0, 100)` 0 … 100 (101 values). Every one of the 2²³ fractions is equally likely, so each result has probability within `range / 2²³` of `1 / range`.

Port (the decision: match the distribution, not the sequence): draw a uniform 23-bit `j`, set `f = j / 2²³` as f32 and apply the same expression. A uniform integer in `[min, max]` differs by less than `range / 2²³` per value and is acceptable where no test compares sequences. The test vectors of §2.7 and §4 need the exact generator; keep it available behind the random interface for those tests.

Vectors: seed `0x00000000` → `0x3619636B`, fraction 0.211324811; `0x00000001` → `0x41CCE7A0`, 0.257032752; `0x12345678` → `0x956D2A43`, 0.583696961. `RandRange(0, 54)` from seed `0x3619636B` mutates to `0x9D6F2492` and returns 33.

**Status:** verified from body.

---

## 6. Attack interval

Native entry `GetRAttackInterval` `0x1455344F0` → body `0x14578D300`; base delay function `0x14578C240` (no function object in Ghidra; read by disassembly).

```
baseDelay(self) -> f32:                                     ; 0x14578C240
    R = ItemArrayTableEquipment[6];  L = ItemArrayTableEquipment[8]     ; read without a bounds check
    W = (R.Num > 0) ? R : (L.Num > 0) ? L : none
    if W is none:        return 2.0f
    if W.Kind / 10 == 6: return 2.0f                        ; a shield
    return max(min((f32)W.Delay * 0.01f, 2.0f), 1.0f)

GetRAttackInterval(self) -> f32:                            ; 0x14578D300
    d = baseDelay(self)
    if m_fRAttackSpeedMult > 0.0f:  d = d / m_fRAttackSpeedMult
    return max(d, 0.2f)                                     ; 0.2f = 0x3E4CCCCD
```

`W.Delay` is the item's `Delay` column (`content.item.delay`), in hundredths of a second; the result is seconds. The delay is clamped to **1.0 … 2.0 s** before the speed factor, and the result never falls below 0.2 s. The durability of the weapon is not tested here, and the left hand is used only when slot 6 is empty.

| Weapon | `Delay` | `m_fRAttackSpeedMult` | Interval |
|---|---|---|---|
| either captured club | 149 | 1.0 (or ≤ 0) | 1.49 s (`0x3FBEB852`) |
| dagger | 109 | 1.0 | 1.09 s |
| staff | 200 | 1.0 | 2.0 s |
| a row with `Delay` 90 | 90 | 1.0 | 1.0 s (lower clamp) |
| club | 149 | 1.25 | 1.192 s |
| sword | 114 | 2.0 | 0.57 s |
| unarmed, or a shield in slot 6 | — | 1.0 | 2.0 s |

**Status:** verified from body. Open: who sets `m_fRAttackSpeedMult` (it is a reflected property; the type-4 `AttackSpeed` column is the candidate, not read).

---

## 7. Monster hits

| Function | Native entry → body | Result |
|---|---|---|
| `GetDamageNpcToPlayer` | `0x145527090` → `0x1412B4120` | **STUB**: the body is `xor eax,eax; ret`. The monster-hits-player formula is not in the client |
| `GetDamageNpcAtackDamege` | `0x145526F50` → `0x145786CB0` | real; target must have `m_unitType` 1 or 2 |
| `GetDamageNpcToNpc` | `0x145526FF0` → `0x145786DE0` | real; the same arithmetic without the unit-type test |
| `GetDamageBluePrintUnit` | `0x145526D60` → `0x145786B60` | a non-player caller uses the formula below (non-player target only); a player caller runs §2 with the skill id |

The formula of the real ones (attacker `A`, target `T`, both `m_s…` fields as in §0.3):

```
hit = A.m_sTotalHit;  ac = T.m_sTotalAc
band = GetHitRate(A, A.m_fTotalHitrate / T.m_fTotalEvasionrate)          ; no + 1.0
if band == 1:            v = hit
else if band in {2, 3}:  v = hit - ac;  if v <= 0: return 0
else:                    return 0
m = trunc((f64)v * 0.6)                                                   ; f64 constants 0.6 and 0.7
if m <= 0: return 0
r = RandRange(A.stream, 0, m)
return trunc((f64)r + (f64)v * 0.7)
```

Example: `hit` 300, `ac` 100. Band 1: `m` = 180, damage 210 … 390. Bands 2, 3: `v` = 200, `m` = 120, damage 140 … 260. Band 4: 0.

Per K141 a stub is recorded and the formula falls back: **hits taken by a player from a monster stay `guessed`** (first the session-A observation N3, then HDKO F7). The body above is the client's own form for unit-against-non-player hits (guards, pets) and is the nearest Rise evidence of how a monster's attack and a target's defence combine; it is not the player case and must not be registered as verified for it.

**Status:** `GetDamageNpcToPlayer` stub; the non-player form verified from body.

---

## 8. Open points, each with its next read

| # | Open point | Blocks | Next read |
|---|---|---|---|
| 1 | Source of the settings of §0.4 (image value or server-pushed), above all `0x14BEEB5A4` = 0.2 | the spread width of every hit | live read of `0x14BEEB5A4` in an official session; or the N1 spread: 0.85–0.91 × hitB confirms 0.2 |
| 2 | `T.vtable[0x1060]` predicate | refusal 2 of §2.1 and the zero return of §3 | the `MMO_Native_Player` vtable slot `0x1060 / 8 = 524` |
| 3 | `OPEN(+0xF14)`, `OPEN(+0xF18)` on non-player units | fixed damage 1 / 10 / 20 and the per-type and "special monster" bonuses | the function that fills a spawned unit (`InitNpcClinet` path) |
| 4 | Writers of `m_sACAmount`, `m_sACPercent`, `m_sSpecialPassiveACPercent`, `m_bAttackAmount`, `m_bPlayerAttackAmount`, `m_bHitRateAmount`, `m_sAvoidRateAmount`, `m_byDaggerRAmount`, `m_byBowRAmount`, `m_iAffectDamagePct`, rows 1–2 of the weapon-kind block, and every OPEN buff field of §0.3; their initial values | Task 28; the neutral values used here are arithmetic neutrals (100 or 0), proven by the anchors only for the five fields of §1.9 | the type-4 buff apply (`ExecType4Buff` callee chain) and the unit constructor |
| 5 | Set-item applier `0x14577A550` and the per-type entries of the two bonus arrays | set bonuses on attack and defence | decompile `0x14577A550` |
| 6 | `OPEN(+0x30E2)` (warrior passive point count) and its array | warrior defence bonus | the skill-point array around `+0x30E0` |
| 7 | `A.u8[+0x168]`, `A.OPEN(+0x1840)` | two minor terms of §2.6 | their writers |
| 8 | Monster hits a player | Task 24 hits taken | not in the client: observation N3, then HDKO |
| 9 | `GetMagicDamage` (elemental add-on, leech, reflect) | full end-to-end vectors for weapons with elemental damage | the `GetMagicDamage` pass (state table) |

## 9. What this replaces

| Earlier formula | Where | Now |
|---|---|---|
| F1 attack power | `hdko-magic-engine.md` §5 | **verified** (§1.4, §1.5). Differences: the float part is cut to 16 bits before `+ 3 + (base STR − 150)`; base STR 160 subtracts 1; unarmed is `D = 3`, `c = 0`; no INT branch for priests; a rogue uses DEX and no base-STR term |
| F2 defence | same | **verified** (§1.6). The P82 "×1.18" is the base-STA term `+ (STA − 100)` |
| F5 hit rate, evasion | same | **verified** (§1.7), with the item and amount factors |
| F6 basic attack | same | **verified** (§2). The spread uses `rand(0 … trunc(hitB × 0.2))`, not `rand(0 … hitB)`; no "at least 1"; ÷ 2 against a player |
| F7 monster hits a player | same | **stays guessed**: client stub (§7) |
| F8, F8b type-1 and type-2 physical skill damage | same | **verified** for the part inside `GetDamage` (§2.5) |
| F16 swing interval | same | **verified** (§6): clamp 1.0–2.0 s, speed factor, floor 0.2 s (not 0.9 s) |
| A1 arrow damage, A2 arrow hit roll | `hdko-archer-mage-skills.md` §6 | **verified** (§2.5): `trunc(add × 0.01 × hitB)`, spread `0.3 × r + 0.6 × d + 0.99`; the roll is `Hitrate < RandRange(0, 100)` for `HitType` 1 and 2 |
| "−1 durability per hit" | `observation-offline.md` §7.2 | already replaced by `ItemWoreOut` (`floor(sqrt(damage × 0.05))`, `blockers.md`); 20 → 1 and 210 → 3 agree with both captures |
| `class_coefficient.md` open question 1 | `docs/data/tables/` | answered by §1.7 and §4 |

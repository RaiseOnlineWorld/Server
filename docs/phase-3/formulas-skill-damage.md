# Skill damage and its application: formulas read from the client bodies (K141 port specification)

Scope: weapon elemental damage (`GetMagicDamage`), the skill execution chain and the skill damage legs (types 1 and 2), damage application, durability wear, attack range, projectile consumption and the random generator. Attack power, defence, `GetACDamage`, `GetHitRate` and the stat recalc are in the sibling document `formulas-attack-defence.md`; this document only names their inputs and outputs.

Source: static read of the shipping client `RiseOnline-Win64-Shipping` (image base 0x140000000) in Ghidra, by address. Field names come from the UE reflection dump of `MMO_Native_Player` (peer batch C, local `tmp/batchc/mnp_props.txt` and `classes.json`, not committed) and from the SDK header `RiseOnline-Win64-Shipping_SDK-Ingame.h`. Row data comes from `data/builds/2026-12-04/dump_ram_MAGIC*.jsonl`. HDKO/KO is used only to recognise a shape, never as evidence (K138, K40).

Rules applied: K141 (copy one to one), K33, R-PROTO-1 (an offset without a reflected name is marked OPEN and gets no invented name), R-PROTO-10, R-RUST-3.

## 0. Status and corrections to the state table

| # | Item | Body | Status |
|---|---|---|---|
| 1 | `GetMagicDamage` | 0x14578ac90 | **verified from body**, instruction level, both branches. Open: the writers of four unreflected arrays (§12 O-1) |
| 2a | `ExecuteSkill`, `ExecType1Skill` … `ExecType5Buff` | 0x145785060, 0x145783f70, 0x145784190, 0x1457843b0, 0x145784730, 0x145784a30 | **verified from body**: dispatch plus record builders. Each ends in a call to 0x1412b4150, which is `xor al,al; ret`: **the apply function is stripped from the shipping client** |
| 2b | Type 1 (weapon skill) and type 2 (arrow) damage | `GetDamage` core 0x1457a79e0 | **verified from body**, instruction level |
| 2c | Type 3 damage, heal, over-time; type 4 amounts; type 5; rider rolls; `SuccessRate` | — | **server-side (O-4 RESOLVED 2026-12-12)**: native stub (0x1412b4120, `script_bytes 0`) AND Blueprint side read live — the BP effect events are thin apply-relays (54–108 B) receiving already-computed values (`SetHp`/`Duration`/`Speed`/`Stun`/`Type`) as params, no arithmetic. Stay `guessed`; numbers observation-only. See `formulas-blueprint-magic.md` |
| 3 | `ApplyDamageServerNative` and the HP write | 0x145778400 → 0x1457786e0 → 0x14577c5f0 / 0x1457a61b0; leech 0x145778cb0 | **verified from body** (decompiled; the percent lines also at instruction level for 0x145778cb0). Some callees unnamed (§12 O-5) |
| 4 | `ItemWoreOut` | 0x14579c830 | **verified from body**; both captured facts reproduce |
| 5 | `isInAttackRange` | 0x1457cbca0, distance 0x145608f40 | **verified from body** |
| 6 | `FlySkillConsume` | 0x145785920 | **verified from body** |
| 7 | Random generator | 0x145686f30 and inline | **verified from body** (UE `FRandomStream`) |

Corrections to `blockers.md` "Client-side combat functions (formulas)" (each proven below):

1. `{0x06, 0x08, 0x22, 0x15}` are **equipment slots**, not element types: `EquipmentType` 6 `WeaponRight`, 8 `WeaponLeft`, 34 `FootBangle`, 21 `CospFairy` (catalog enum, `crates/ro-protocol/src/generated/enums/group_15.rs`). The "9 slots" inside are the item bonus kinds in `ITEMTABLE` byte order (§3.2).
2. `GetMagicDamage` is **not spell damage**. It adds the elemental damage of the worn weapons to a physical hit and rolls the item drains. It is called from the physical damage core only.
3. The out-parameter order is `AmountOfHPLeech, AmountOfMPLeech, AmountOfMPBurn, AmountOfReflectDamage` (reflection dump), not "HPLeech, MPBurn, MPLeech".
4. `+0xf00` is `m_unitType` (`UnitType`: 0 `UnitPlayer`, 1 `UnitNPC`, 2 `UnitMonster`, 3 `UnitPet`, 4 `UnitOflinePazar`, 5 `UnitNone`), not a "ranged/ammo flag". So the resist cap of 200 applies when the **target is a player**, and the `÷2` applies against a player target.
5. `_DAT_14beeb528` is not a PvE/PvP switch. It selects the formula generation: 1 = Rise form, 0 = the older KO-shaped form. Its compiled value is 1 and it has one reference, a read.
6. `MMONativePlayer_ScheduleSkillApplyTask` (0x1412b4150) schedules nothing. It is the image's shared `return false` body (hundreds of unrelated callers). The per-type apply arithmetic is therefore **absent**, not "further down the chain".
7. The damage arithmetic lives in **0x1457a79e0**, which `MMONativePlayer_GetBasicAttackDamage_body` (0x145786eb0) and the body of `GetDamageBluePrintUnit` (0x145786b60) both tail-jump into. The label `LAB_1457a7f80` ("damage core") is inside 0x1457a79e0.
8. In that core the **target** supplies `+0x1518 m_sTotalAc`, `+0x1500 m_sACAmount`, `+0x1524 m_sSpecialPassiveACPercent` (the divisor), and the **attacker** supplies `+0x1504 m_sTotalHit × +0x1508 m_bAttackAmount` (the numerator). `param_1` is the attacker, `param_2` the target. This reverses the role note of "Step 1 group 3"; the attack-and-defence document owns the final word.
9. `isInAttackRange`: slots 6 and 8 are the weapon slots whose `ITEMTABLE.Range` is added, not buff slots; `MAGIC_TABLE+0x54` is `Moral`; the `+50` form is type 2 (arrows) with `MAGIC_TYPE2.AddRange`, not an area radius.
10. In `ApplyDamageServerNative`, 0x1456e5230 / 0x1456e54c0 take the attacker's party object and a clamped amount: they record party statistics. The HP write is in 0x14577c5f0 (NPC) and 0x1457a61b0 (player).

## 1. Conventions

- `i32 a / b` is the x86 `IDIV` result: truncation toward zero. Every `/ 100` below is the `0x51EB851F` reciprocal sequence and equals Rust `a / 100` on `i32`.
- 32-bit products are `IMUL` results (wrapping). In-range content cannot overflow them (bounds: attack below 2^16 × percent bytes); the port uses checked arithmetic and treats an overflow as a content error (R-RUST-3). The wrap is not a behaviour to reproduce.
- `f32(x)` converts an `i32` to single precision (`CVTDQ2PS`). `trunc(x)` is `CVTTSS2SI` (toward zero). All float arithmetic is single precision unless a line says `f64`. Operation order is the instruction order and must be kept.
- `i16(x)` keeps the low 16 bits and sign-extends (`MOVSX r32, r16`).
- `cat(c)` = byte table at 0x149e9ae27 indexed by `c % 100` (`c` = `PlayerClass`): `[0,1,2,3,4,1,1,2,2,3,3,4,4,0,0,0]`, repeated for 16..31. Result: 1 warrior line, 2 rogue line, 3 mage line, 4 priest line, 0 other. The decompiler's extra arms (`cat − 7 < 2`, `cat − 9 < 2`, `cat − 5 < 2`, `cat − 11 < 2`) are dead: the table holds only 0..4.
- "Tunable" = a global in the initialised data block 0x14beeb5xx–0x14beeb8xx. Every one used here has **only read references**; the value given is the compiled one (§10). The official server may run other values; that is the residual risk of every line that names a tunable (R-PROTO-10).

### 1.1 Float constants

| Address | Bits | Value | Used in |
|---|---|---|---|
| 0x148eb2018 | 0x3F800000 | 1.0 | generator, basic hit rate |
| 0x149f11f10 | 0x461C4400 | 10001.0 | drain chance roll |
| 0x149f456f0 | 0x3F933334 | 1.1500001 | elemental term |
| 0x1491afb08 | 0x3D088889 | 0.033333335 | elemental term |
| 0x148eb1fa8 | 0x3C23D70A | 0.01 | percent columns |
| 0x149f456c8 | 0x3C4CCCCD | 0.0125 | type-1 `Type` 2 legs |
| 0x148fad838 | 0x3E99999A | 0.3 | spread |
| 0x148fad844 | 0x3F59999A | 0.85 | basic attack spread |
| 0x148fa08cc | 0x3F19999A | 0.6 | arrow spread |
| 0x14936d5e0 | 0x3F7D70A4 | 0.99 | skill rounding |
| 0x148f773e4 | 0x3D4CCCCD | 0.05 | wear |
| 0x14900dbb8 | 0x4B189680 | 1.0e7 | seconds → 100 ns ticks |
| 0x148eb1ffc | 0x3F000000 | 0.5 | tick rounding |

## 2. Field map

Offsets are byte offsets on `MMO_Native_Player` (players, NPCs and monsters share the class). "refl" = name from the reflection dump. "OPEN" = no reflected property at that offset; the role is what the body does with it, the name is unresolved.

| Offset | Type | Name | Source |
|---|---|---|---|
| +0xc0c | `FRandomStream` {i32 InitialSeed, i32 Seed} | OPEN (the unit's random stream; `Seed` at +0xc10) | body |
| +0xb90 | i32 | OPEN (rune critical chance, percent) | body + message key `RuneCriticalDamageBoostedMele` |
| +0xb98 | i32 | OPEN (flat damage add after all multipliers) | body |
| +0xef0 | u8 enum | `m_bResHpType` (`PlayerResHpType`; 2 = `Player_USER_DEAD`) | refl |
| +0xf00 | u8 enum | `m_unitType` (`UnitType`) | refl |
| +0xf14, +0xf18 | i32 | OPEN (NPC kind codes; 197..202 give fixed damage) | body |
| +0xfa4 | u8 enum | `CurrentRomType` (`RoomType`; 4 = Dungeon, 5 = None) | refl |
| +0x1008 | i32 | `PartID` | refl |
| +0x1051 | u8 | `m_bLevel` | refl |
| +0x1054 / +0x1058 | i32 | `hp` / `MaxHp` | refl |
| +0x1060 / +0x1064 | i32 | `mana` / `MaxMana` | refl |
| +0x106c | u8 | `m_bAuthority` | refl |
| +0x10f0 | TArray, stride 0x68 | `EquipmentArray` of `InventorySlotInfo` (+0x00 `ItemNum`, +0x0c `Duration`) | refl + SDK |
| +0x1100 | TArray, stride 0x2c | `EquipmentSlotDataExArray` of `InventorySlotDataEx` | refl + SDK |
| +0x1110 | struct 0x2c | `EquipmentGroupDataExArray` (one `InventorySlotDataEx`) | refl |
| +0x1296 | u8 enum | `PlayerClass` (`EPlayerClass` 101..112, 201..212) | refl |
| +0x12cc / +0x12cf | u8 | `m_bStrStats` / `m_bIntStats` | refl |
| +0x1318, +0x131c, +0x1320, +0x1324, +0x1328, +0x132c | i32 | `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sMagicR`, `m_sDiseaseR`, `m_sPoisonR` | refl |
| +0x13c0 / +0x13c4 | i32 | `m_IncreaseDamageSuccessRate` / `m_IncreaseDamageRate` | refl |
| +0x13ec | i32 | `m_IncreaseDungeonMonsterDamageRate` | refl |
| +0x14c0 | i32 | `m_iAffectDamagePct` | refl |
| +0x14d8 | i32 | OPEN (count of hits a defensive skill still absorbs) | body + message key `AttackAbsorbedDefenseTarget02` |
| +0x14e4 | i32 | OPEN (one-shot percent of the damage burned from the target's MP) | body |
| +0x14ec / +0x14f0 | i32 | OPEN (HP-percent threshold / damage percent) | body |
| +0x1500 | i32 | `m_sACAmount` | refl |
| +0x1504 | i32 | `m_sTotalHit` | refl |
| +0x1508 | u8 | `m_bAttackAmount` | refl |
| +0x1509..+0x150c | u8 | `m_bAttackPassiveWarriorAmount`, `…Rogue…`, `…Mage…`, `…Priest…` | refl |
| +0x150f | u8 | `m_bPlayerAttackAmount` | refl |
| +0x1510 | bool | `m_bBlockPhysical` | refl |
| +0x1514 | i32 | `m_HandAttack` | refl |
| +0x1518 | i32 | `m_sTotalAc` | refl |
| +0x151c | i32 | `m_sACPercent` | refl |
| +0x1524 | i32 | `m_sSpecialPassiveACPercent` | refl |
| +0x1528 / +0x152c | f32 | `m_fTotalHitrate` / `m_fTotalEvasionrate` | refl |
| +0x1542 | u8 | `m_bResistanceBonus` | refl |
| +0x1565 / +0x1568 | bool / i32 | `m_bMirrorDamage` / `m_byMirrorAmount` | refl |
| +0x156c / +0x1574 | i32 | `m_bManaAbsorb` / `m_bManaAbsorbtime` | refl |
| +0x1578 | bool | `m_bIsUndead` | refl |
| +0x157c | i32 | `UserEventDamage` | refl |
| +0x1581 | bool | `m_bInstantCast` | refl |
| +0x15b7 | bool | `m_bBlockMagic` | refl |
| +0x15b8 | i32 | `m_byRogueDamageToxicBoost` | refl |
| +0x15cc / +0x15ce | i16 | OPEN (damage reduction percent / its chance out of 100) | body |
| +0x15d1 | u8 | OPEN (flag: damage is paid from MP first) | body |
| +0x183c | i32 | OPEN (fixed amount that replaces any incoming amount on a player) | body |
| +0x1840 | i32 | OPEN (flat add after the `÷2` against a player) | body |
| +0x19d8 | TMap<i32, i64> | OPEN (skill cooldown end ticks; lock at +0x19b0) | body |
| +0x1be0 / +0x1bf8 | i64 | OPEN (item-trigger cooldown end / rune-critical cooldown end, 100 ns ticks) | body |
| +0x1e58 / +0x1e5c | i32 | `ClanBonuses.MonsterAPBonusValue` / `.MonsterAPBonusPercent` | refl + SDK |
| +0x29b2 + i | u8 | OPEN (attack bonus percent by target class category 1..4 or by NPC kind 10..249) | body |
| +0x2aae / +0x2aaf | u8 | OPEN (attack bonus percent against a monster / against a `+0xf18 == 0xff` monster) | body |
| +0x2ab1 + i | u8 | OPEN (defence bonus percent by attacker class category) | body |
| +0x2bb1..+0x2bb6 | u8 | OPEN (flat add to the six resistances, in `m_sFireR` order) | body |
| +0x2bb7..+0x2bbc | u8 | OPEN (percent scale of the six resistances; 100 = unchanged) | body |
| +0x2dd8 | TArray, stride 0xf8 | `ItemArrayTableEquipment` of `ITEMTABLE` (`Kind` u8 at +0x34, `Range` i32 at +0x40, `Duration` i32 at +0x48) | refl + SDK |
| +0x2de8 + slot×0x12 | 9 × i16 | OPEN (item bonus amounts of one equipment slot, §3.2) | body |
| +0x30c2, +0x30c4, +0x30c6 | i16 | OPEN (extra HP leech / MP burn / MP leech percent) | body |
| +0x30ca + k×2 | 9 × i16 | OPEN (item bonus totals over all slots; +0x30da = kind 8) | body |
| +0x30e3 / +0x30e4 | u8 | OPEN (two skill-point counters used by the passive reductions) | body |

`InventorySlotDataEx` (SDK): +0x00 `HPLeechSuccessRate`, +0x04 `MPLeechSuccessRate`, +0x08 `MPBurnSuccessRate`, +0x0c `CauseDamageSkillMonster`, +0x10 `CauseDamageSuccessRateMonster`, +0x14 `CauseDamageSkillPlayer`, +0x18 `CauseDamageSuccessRatePlayer`, +0x1c `ReceiveDamageSkillMonster`, +0x20 `ReceiveDamageSuccessRateMonster`, +0x24 `ReceiveDamageSkillPlayer`, +0x28 `ReceiveDamageSuccessRatePlayer`.

Table rows are returned with the `TableRowBase` header, so `iNum` is at +0x08. `MAGIC_TABLE`: +0x54 `Moral`, +0x60 `Msp`, +0x6c `UseItem`, +0x78 `ReCastTime` (f32), +0x7c `SuccessRate`, +0x80 `Type1`, +0x84 `Type2`, +0x88 `Range` (f32). `MAGIC_TYPE1`: +0x0c `Type` (u8), +0x10 `Hitrate`, +0x14 `hit`, +0x30 `sHitForWarriors`, +0x34 `sHitForRogues`, +0x38 `sHitForMages`, +0x3c `sHitForPriests`, +0x40 `sHitForKurians`, +0x44 `sHitForPriestAttacker`. `MAGIC_TYPE2`: +0x0c `HitType`, +0x10 `Hitrate`, +0x14 `AddDamage`, +0x18 `AddRange`, +0x1c `NeedArrow`, +0x20 `sAddDamageWarriors`, +0x24 `sAddDamageRogues`, +0x28 `sAddDamageMages`, +0x2c `sAddDamagePriests`, +0x30 `sAddDamageKurians`. `MAGIC_TYPE3`: +0x0c `DirectType`, +0x14 `FirstDamage`, +0x1c `TimeDamage`, +0x28 `Attribute`.

`IsDead(u)` below = the virtual at vtable +0x1060 (returns non-zero → every caller aborts). Its body was not read; the name is by position only (O-6).

## 3. Random generator (item 7)

Every draw in these functions uses the unit's own `FRandomStream` at `+0xc0c`. The generator is specified in `formulas-attack-defence.md` §5 (read independently from the same body; the two agree, including the vector seed 0 → 0x3619636B → 0x9D6F2492). It is repeated here in four lines so that this document stands alone; what this document **adds** are the three inline draw forms that do not go through `RandRange` and the draw orders of §4 and §6.

```
step(seed: u32) -> u32      = seed.wrapping_mul(0x0BB38435).wrapping_add(0x3619636B)     ; 196314165, 907633515
frac(seed: u32) -> f32      = f32::from_bits(0x3F800000 | (seed >> 9)) - 1.0             ; [0, 1 - 2^-23]

RandRange(stream, min: i32, max: i32) -> i32          ; 0x145686f30
    range = max - min + 1
    if range <= 0: return min                         ; no draw, the seed is unchanged
    stream.Seed = step(stream.Seed)
    return min + trunc(frac(stream.Seed) * f32(range))
```

Both ends are inclusive. `RandRange(0, 100)` yields 0..100 (101 values); `RandRange(1, 10000)` yields 1..10000. Three inline forms draw without the helper: the drain chance roll (§4.3: `trunc(frac × 10001.0)`, 0..10000, and **no draw** when the chance is 10000), the shuffle of the item-trigger list (§4.6: `trunc(frac × f32(n − i))`) and the arrow critical multiplier (§6.3, interpolated in `f64`).

Test vectors: `Seed` 0 → 0x3619636B, `RandRange(0,100)` = 21; next 0x9D6F2492 → 62; next 0xF50D3DA5 → 96; next 0xF6FF3A94 → 97. `Seed` 12345 → 0x79DBC338, `RandRange(1,10000)` = 4761, drain roll value 4760.

OPEN: how the server seeds each unit's stream (not readable from these bodies). The port owns its seeds; only the draw function, the ranges and the **order of draws** are binding.

## 4. `GetMagicDamage` (item 1) — body 0x14578ac90

UFunction (thunk 0x14552D7B0): `GetMagicDamage(int Damage, MMO_Native_Player* pTarget, int SpellCountint, out int AmountOfHPLeech, out int AmountOfMPLeech, out int AmountOfMPBurn, out int AmountOfReflectDamage) → int`. `this` is the attacker. Only caller besides the thunk: the damage core at 0x1457a86d3.

What it is: the worn weapons' elemental damage added to an already computed physical hit, plus the three drain rolls and the target's mirror amount. The four outputs are **percentages of the final damage**, consumed by 0x145778cb0 (§7.5).

### 4.1 Guards

```
hp_leech = mp_leech = mp_burn = reflect = 0
if target == null or IsDead(target) or target.m_bResHpType == 2: return Damage      ; outputs stay 0, no trigger
```

### 4.2 The two branches

`mode = _DAT_14beeb528` (tunable, compiled 1). `mode == 1` → §4.3. `mode == 0` → §4.5. Any other value skips both and continues at §4.4.

### 4.3 Branch `mode == 1` (the active form)

```
resist: i32 = 0
for slot in [6, 8, 34, 21]:                               ; bytes 06 08 22 15 at 0x14578ad45
    if slot >= attacker.EquipmentArray.Num or slot >= attacker.EquipmentSlotDataExArray.Num: continue
    e  = attacker.EquipmentArray[slot]
    if e.ItemNum == 0 or e.Duration == 0: continue        ; empty slot or broken item: nothing
    ex = attacker.EquipmentSlotDataExArray[slot]
    bonus[0..9] = the 9 × i16 at attacker + 0x2de8 + slot*0x12        ; copied before the inner loop
    for k in 0..9:
        amount: i32 = bonus[k]                            ; sign-extended i16
        if amount == 0: continue
        match k:
            1 => resist = ((target.u8[+0x2bb1] + target.m_sFireR)      * target.u8[+0x2bb7]) / 100
            2 => resist = ((target.u8[+0x2bb2] + target.m_sColdR)      * target.u8[+0x2bb8]) / 100
            3 => resist = ((target.u8[+0x2bb3] + target.m_sLightningR) * target.u8[+0x2bb9]) / 100
            4 => resist = ((target.u8[+0x2bb6] + target.m_sPoisonR)    * target.u8[+0x2bbc]) / 100
            5 => if chance_roll(attacker, ex.HPLeechSuccessRate): hp_leech += amount
            6 => if chance_roll(attacker, ex.MPBurnSuccessRate):  mp_burn  += amount
            7 => if chance_roll(attacker, ex.MPLeechSuccessRate): mp_leech += amount
            0, 8 => nothing
        if 1 <= k <= 4:
            kind = attacker.ItemArrayTableEquipment[slot].Kind      ; a zeroed row when slot >= that array's Num
            if kind / 10 == 6: continue                             ; EItemClass 60 = shield: no elemental damage
            resist += target.m_bResistanceBonus
            if target.m_unitType == 0 and resist > 200: resist = 200   ; cap only against a player
            q: i32 = (amount * 230) / (resist + 250)                ; integer, truncating
            g: f32 = if f32(q) != 0.0 { f32(q) * 1.1500001 } else { 0.0 }
            Damage = trunc( f32(attacker.m_bLevel) * g * 0.033333335 + f32(Damage) )
hp_leech += i16 at attacker + 0x30c2
mp_burn  += i16 at attacker + 0x30c4
mp_leech += i16 at attacker + 0x30c6
```

```
chance_roll(u, chance: i32) -> bool
    if chance == 10000: return true                       ; no draw
    u.Seed = step(u.Seed)
    return trunc(frac(u.Seed) * 10001.0) <= chance        ; the draw is 0..10000
```

Notes that matter for the port:

- The running `Damage` is truncated to `i32` **after every element**, then converted back to float for the next one.
- Float order: `(level × g) × 0.033333335`, then `+ f32(Damage)`.
- `resist` is recomputed by each of the cases 1–4, so its carry between iterations has no effect.
- A divisor `resist + 250 ≤ 0` (a resistance sum at or below −250) is outside the body's domain: `IDIV` would fault at 0. The port rejects it as a content error.
- A chance of 0 still succeeds when the draw is exactly 0 (about 1 in 10001). A chance of 10000 consumes no draw. Draw order = slot order, then `k` 5, 6, 7.
- The slot arrays hold one `i16` per bonus kind. The kinds follow the `ITEMTABLE` bytes `FireDamage, IceDamage, LightningDamage, PoisonDamage, HPDrain, MPDamage, MPDrain, MirrorDamage` (+0x9c..+0xa3) as `k` = 1..8. Evidence in this body: `k` 1–4 read `m_sFireR`, `m_sColdR`, `m_sLightningR`, `m_sPoisonR`; `k` 5/6/7 roll `HPLeechSuccessRate` / `MPBurnSuccessRate` / `MPLeechSuccessRate`; in §4.5 `k` 5 heals the attacker, 6 lowers the target's MP, 7 raises the attacker's MP; the target's total at index 8 is the reflect amount. That the stored amount equals the item byte one to one is **OPEN** (O-1): the writer of `+0x2de8` was not read.

Instruction evidence for the core term and its folded constants:

```
14578b0a5  MOVZX EAX, byte [R14+0x1542]        ; + m_bResistanceBonus
14578b0ad  ADD   EBX, EAX
14578b0af  CMP   byte [R14+0xf00], 0           ; target.m_unitType == UnitPlayer ?
14578b0b7  JNZ   +0xd
14578b0b9  MOV   R8D, 0xC8 ; CMP EBX,R8D ; CMOVG EBX,R8D      ; cap 200
14578b0c6  IMUL  EAX, R12D, 0xE6               ; amount * 230
14578b0cd  LEA   ECX, [RBX+0xFA]               ; resist + 250
14578b0d3  CDQ ; IDIV ECX                      ; integer quotient
14578b0d6  MOVD  XMM1, EAX ; CVTDQ2PS XMM1,XMM1
14578b0dd  MOVAPS XMM0, XMM6(0.0) ; UCOMISS XMM1,XMM6 ; JZ +9
14578b0e5  MOVAPS XMM0, XMM1 ; MULSS XMM0, XMM7             ; * 0x3F933334
14578b0ec  MOVZX EAX, byte [R15+0x1051] ; MOVD ; CVTDQ2PS   ; level
14578b0fb  MULSS XMM1, XMM0
14578b0ff  MULSS XMM1, XMM8                    ; * 0x3D088889
14578b104  MOVD  XMM0, [RBP+0x148] ; CVTDQ2PS ; ADDSS XMM1, XMM0   ; + Damage
14578b113  CVTTSS2SI R12D, XMM1 ; MOV [RBP+0x148], R12D
```

The division by 30 is a multiply by the single-precision reciprocal `0x3D088889`. The factor is `0x3F933334`, not the nearest float to 1.15 (`0x3F933333`): it is exactly the rounded sum `0.85f + 0.3f` (the tie rounds to the even mantissa). So the source term was the KO spread `0.85 × q + 0.3 × q` with the random factor removed, folded by the compiler. The port uses the two bit patterns, not `1.15` and `/ 30`.

### 4.4 Tail, both branches

```
if target.i16[+0x30da] > 0: reflect += target.i16[+0x30da]            ; the target's total of bonus kind 8
if attacker.m_unitType == 0:
    n = if DAT_14beeb7d5 != 0 { SpellCountint } else { 0 }            ; tunable, compiled 1
    ItemSkillTrigger(attacker, target, 1, n)                          ; 0x1457c30c0, §4.6
    if target.m_unitType == 0:
        ItemSkillTriggerOnDefence(target, attacker, 2, n)             ; 0x1457c39c0, body not read (O-2)
return Damage
```

**`SpellCount`** is used for nothing else: it divides the proc chance of the item-skill triggers (§4.6) and, in the damage core, the chance of `m_IncreaseDamageSuccessRate` (§6.4 step E). The core passes `MAGIC_TYPE2.NeedArrow` for an arrow skill and 0 otherwise.

### 4.5 Branch `mode == 0` (compiled out by the tunable; KO-shaped)

Kept for completeness; not active with the compiled value.

```
if IsDead(target): return 0
for k in 0..9:
    amount: i16 = attacker.i16[+0x30ca + 2k];  if amount == 0: continue
    drain = (5 <= k <= 7)
    temp: i16 = if drain { i16((amount * Damage) / 100) } else { 0 }
    r: i16 = 0
    match k:
        1..4 => r = i16(the same four resist expressions as §4.3)
        5 => HpChange(attacker, +temp, attacker, 0, 0, 0, 0); return Damage      ; returns at once
        6 => target.virtual[+0xf80](target, -temp)                               ; lowers the target's MP
        7 => MSpChange(attacker, +temp); return Damage                           ; returns at once
    r = r + target.m_bResistanceBonus
    if not drain:
        apply = true
        if attacker.EquipmentArray[6].ItemNum > 0: apply = attacker.EquipmentArray[6].Duration != 0
        if attacker.EquipmentArray[8].ItemNum > 0 and ItemArrayTableEquipment[8].Kind / 10 != 6
           and attacker.EquipmentArray[8].Duration == 0: apply = false
        if r > 200: r = 200                                                      ; unconditional here
        if apply: Damage += i16(amount - (amount * r) / 200)
```

### 4.6 `ItemSkillTrigger` 0x1457c30c0 (structure; status partial)

Called with `type` 1 from §4.4. It builds a candidate list of `(skill, chance)` pairs: against a **player** target the pair `EquipmentGroupDataExArray.CauseDamageSkillPlayer / CauseDamageSuccessRatePlayer` (if both > 0) plus one pair per equipment slot from `EquipmentSlotDataExArray` (same two columns, both > 0); types 3 and 7 use the same columns; type 5 uses the `…Monster` columns and requires a non-player target. With type 1 and a non-player target it returns without a roll. It is skipped while `+0x1be0` (cooldown end) lies in the future and `_DAT_14beeb7cc > 0`.

```
shuffle the list in place: for i in 0..n: j = i + trunc(frac(step(Seed)) * f32(n - i)); swap(i, j)     ; one draw per element, n >= 2 only
(skill, chance) = list[0]
if SpellCount > 1: chance = chance / SpellCount
if skill > 0 and chance > 0 and RandRange(0, 10000) <= chance:
    if skill < 10000: skill = weighted pick from the MAGIC_TRIGGER group `skill`      ; 0x145792090, not read (O-2)
    attacker.i64[+0x1be0] = now + floor(f64(_DAT_14beeb7cc * 1.0e7 + 0.5))            ; 45 s compiled
    ExecuteSkill(attacker, skill, bLogWindow = 1, target, target location)
```

### 4.7 Worked examples (mode 1)

Inputs are the two observation characters' weapons (`observation-offline.md` §1.1: `Paladin Club` `PoisonDamage` 42, `Earthshaker (+7)` `PoisonDamage` 70), assuming O-1 (amount = item byte) and a target with resist percent scale 100, flat add 0, `m_bResistanceBonus` 0.

| Damage in | Level | Slot 6 kind 4 amount | Target `m_sPoisonR` | Target unit | resist | q | Damage out |
|---|---|---|---|---|---|---|---|
| 0 | 57 | 42 | 0 | monster | 0 | 9660 / 250 = 38 | trunc(57 × (38 × 1.1500001) × 0.033333335 + 0) = **83** |
| 0 | 82 | 70 | 0 | monster | 0 | 16100 / 250 = 64 | **201** |
| 378 | 57 | 42 | 50 | monster | 50 | 9660 / 300 = 32 | **447** |
| 100 | 82 | 70 | 260 | player | 200 (capped) | 16100 / 450 = 35 | **210** |
| 100 | 82 | 70 | 260 | monster | 260 | 16100 / 510 = 31 | **197** |

Drain roll vector: `Seed` 0, `HPLeechSuccessRate` 2500 → state 0x3619636B, draw 2113 ≤ 2500 → success; with 2000 → fail.

Replaces: nothing that was implemented. It **withdraws** the reading "GetMagicDamage = spell damage, element types {6, 8, 0x22, 0x15}" (`blockers.md` Batch A/B, `hdko-archer-mage-skills.md` §6 M1 "or the decompile of `GetMagicDamage`"): M1/F9 are not answered by this function.

## 5. The skill execution chain (item 2)

### 5.1 `ExecuteSkill` 0x145785060

`ExecuteSkill(int SkillId, bool bLogWindow, MMO_Native_Player* pTarget, FVector Location) → bool`. Its callers in the image are the item-skill triggers (§4.6): it is the executor of **triggered** skills. Steps: refuse when the caster is pending destroy, `isCloseSavedb` (+0xdad) is set or a shutdown global is set; `target = pTarget or self`; look up `MAGIC_TABLE[SkillId]`; when `Moral == 1` overwrite `Location` with the caster's own location; when `bLogWindow`, show "Triggered Skill - {name}"; then run **two** switches, on `Type1` (+0x80) and on `Type2` (+0x84): 1 → `ExecType1Skill(skill, target)`, 2 → `ExecType2Skill(skill, target)`, 3 → `ExecType3Buff(skill, Location, target, ForceLocation = false)`, 4 → `ExecType4Buff(skill, target)`, 5 → `ExecType5Buff(skill, Location, target)`, 0 → nothing, any other value → return false. No `SuccessRate`, cost, range or cooldown check is made here.

### 5.2 `ExecType1Skill` … `ExecType5Buff`: builders that end in a stripped stub

All five have one shape (verified for each by its callee list; type 1 read in full):

1. the same guards as `ExecuteSkill`;
2. on the game thread: post themselves to the worker context (0x1456c0eb0 / 0x1456c1010 / 0x1456c1170 / 0x1456c12f0 / 0x1456c1450; the handler, e.g. 0x1456db750, calls the same `ExecTypeN` body again off the game thread);
3. off the game thread: look up `MAGIC_TABLE[skill]` and the type row, fill a **skill record**, and call 0x1412b4150 with it.

The record (initialised by 0x145733d70): +0x04 skill id, +0x08 `MAGIC_TABLE` row, +0x10 = 1, +0x14 = 1, +0x28 caster, +0x30 target, +0x47 = 0, and one row pointer per type: +0x78 type 1, +0x80 type 2, +0x88 type 3, +0x90 type 4, +0x98 type 5, +0xa0 type 6, +0xa8 type 7, +0xb0 type 8, +0xb8 type 9, +0xc0 type 18 (filled by 0x145742210). Types 3, 4 and 5 choose a location mode from `Moral` (values 10, 11, 12, 13 and 33..37 take the target's or caster's location; others mode 1).

0x1412b4150 is two instructions, `xor al, al; ret`, shared by hundreds of unrelated callers. So the function that would apply the record — the type handlers proper — **has no body in the shipping client**. The columns each builder reads are only the table keys; none reads `SuccessRate`, a damage column or a chance column.

What the client does keep, and where the per-type arithmetic therefore is or is not:

| Type | Where the arithmetic is | Status |
|---|---|---|
| 1 weapon skill | damage core 0x1457a79e0, §6.2 (reached through `GetDamageBluePrintUnit(pActorTarget, SkillNum, bPreviewOnly)`, body 0x145786b60) | verified |
| 2 arrow | same core, §6.3 | verified |
| 3 direct and over-time damage, healing | For a mage-line caster the core calls 0x1412b4120 with `(record, target, −damage, MAGIC_TYPE3.Attribute, false)` (§6.4 step A). 0x1412b4120 is `xor eax, eax; ret`: the magic-damage function is stripped. The effect events `MagicType3DamageEvent`, `MagicType3DamageRemoveEvent`, `MagicType3DotNpc`, `MagicType3DotNpcMP`, `OnDamegeSkill` are Blueprint events (native entry = the shared event stub 0x1416C3720) | **stub** |
| 4 buff amounts, storage | `MagicType4DamageEvent`, `MagicType4DamageRemoveEvent` are Blueprint events; the native side keeps only the result fields (§2) | **stub** |
| 5 cure, resurrect | builder only | **stub** |
| rider rolls (slow, stun, freeze) | `OnSkillStun` is a Blueprint event; no roll in any body read | **stub** |

Facts the bodies do give about types 3 and 4:

- 0x145799480: a skill counts as "positive" when its type-3 row has `FirstDamage > 0` or `TimeDamage > 0`, or when the byte at `MAGIC_TYPE4 + 0x90` (inside the SDK's trailing padding; OPEN name) is non-zero, or when it has a type-9 row.
- 0x1457999e0 stamps a category cooldown of `floor(1200000.5)` ticks (0.12 s) keyed by: `DirectType` 111, 112 or 114 → 305; 113 → 301; otherwise 302 when `FirstDamage > 0`, else 300. (Key meaning OPEN.)
- The six arrow-area skills `Stunning Bolt` (30161095, 30326375) and `Arrow Shower` (30326349, 30325365, 30160685, 30160085) are `Type1 = 3` but are hard-coded into the type-2 damage leg (§6.3), using their `MAGIC_TYPE2` rows (`AddDamage` 288 and 273).

**`SuccessRate`** (`MAGIC_TABLE+0x7c`) is read by none of: `ExecuteSkill`, the five builders, the damage core, `isInAttackRange`, `FlySkillConsume`, the item triggers. Its use, if any, is in the stripped apply or in Blueprint. `hdko-archer-mage-skills.md` finding 7 stands: unresolved; the rider chance column stays `guessed`.

Consequence for K141: the formulas F9, F10, F11, F12 (`hdko-magic-engine.md` §5) and M1–M4 (`hdko-archer-mage-skills.md` §6) have **no client body**. They fall back to observation, then HDKO, and stay `guessed` (K141 last sentence). The only other route is the Blueprint bytecode of the player character (not on this machine).

## 6. The damage core 0x1457a79e0: weapon skills and arrows (item 2, types 1 and 2)

`GetDamage(attacker, target, MAGIC_TABLE* pSkill /* null = basic attack */, bool bPreviewOnly /* ignored */) → int`. It computes the damage **and applies its side effects** (absorb counter, item triggers, MP burn, leech, reflect); the caller applies the returned value to HP (§7).

The same body is specified in `formulas-attack-defence.md` §2.2–§2.6 (prologue, core, basic attack, skill branches, post-roll chain). The two passes read it independently and agree on every line compared (its §2.5, §2.6 and §5 against §6.2–§6.4 and §3 here); that document is the owner of §6.1 and of `GetHitRate` / `GetACDamage`, this one of the skill legs' status, of `GetMagicDamage` (§4) and of everything after the return (§7, §8). If the two texts ever differ, the body at 0x1457a79e0 decides.

### 6.1 Prologue shared with the basic attack (inputs `AP`, `AC`)

Owned by `formulas-attack-defence.md`; listed here because the skill legs depend on it and it was read in the same body.

```
if target == null or IsDead(target): return 0
if target.m_unitType == 0:
    if target.i32[+0x14d8] > 0:                                   ; a defensive skill still absorbs hits
        target.i32[+0x14d8] -= 1
        if it reached <= 0: set it to 0 and call 0x1456219b0(0xF8, target, 1, 0)   ; by its use the removal of buff kind 0xF8; body not read
        two "Damage absorbed" messages; return 0
    if DAT_14beeb934 != 0 or DAT_14beeb936 == 7: return _DAT_14beeb808        ; both 0 in the image; value 10

; target is a player
    pct = target.m_sSpecialPassiveACPercent
    dev = if pct > 100 { ((pct - 100) * target.m_sTotalAc) / 100 } else { ((100 - pct) * target.m_sTotalAc) / -100 }
    AC  = max(0, target.m_sACAmount + target.m_sTotalAc + dev)
    AC  = ((target.u8[+0x2ab1 + cat(attacker.PlayerClass)] + 100) * AC) / 100
    AP  = (attacker.m_bPlayerAttackAmount * (attacker.m_bAttackAmount * attacker.m_sTotalHit)) / 100
    c   = cat(target.PlayerClass)
    AP  = ((attacker.u8[+0x29b2 + c] + 100) * AP) / 100
    if c in 1..4: AP += Bonus(attacker, 7, 0x19 + c, AP)          ; 0x1457c84d0
                  p = attacker.u8[+0x1508 + c];  if p != 0: AP = ((p + 100) * AP) / 100
    k   = 0x1457c6940(attacker) in 0..3:  AC += Bonus(target, 7, 0x1F + k, AC)
; target is an NPC or monster
    AC  = max(0, (target.m_sTotalAc * target.m_sACPercent) / 100 + target.m_sACAmount)
    AP  = attacker.m_bAttackAmount * attacker.m_sTotalHit
    t   = target.i32[+0xf14]
    if t in {197, 200}: return 1;  if t in {198, 201}: return 10;  if t in {199, 202}: return 20
    if 10 <= t <= 249: AP = ((attacker.u8[+0x29b2 + t] + 100) * AP) / 100
    if target.m_unitType in {1, 2} and target.i32[+0xf18] == 0xFF:
        AP = ((attacker.u8[+0x2aaf] + 100) * AP) / 100
    else:
        AP = ((attacker.u8[+0x2aae] + 100) * AP) / 100;  AP += Bonus(attacker, 7, 0x1E, AP)
    AP  = ((attacker.ClanBonuses.MonsterAPBonusPercent + 100) * AP) / 100 + attacker.ClanBonuses.MonsterAPBonusValue
```

Then, for a skill only:

```
blocked = if pSkill.Moral in {10, 35, 36, 37} { target.m_bBlockMagic } else { target.m_bBlockPhysical }
if blocked: return 0
hitB: i32 = (AP * 2) / (AC + 240)                                 ; 0xF0
```

### 6.2 Type 1: weapon skill (`pSkill.Type1 == 1`)

```
row = MAGIC_TYPE1[pSkill.iNum];  if row == null: return 0
hit_pct: u16 = low 16 bits of row.hit                              ; against a non-player
if target.m_unitType == 0:
    match target.PlayerClass % 100:
        1, 5, 6   => hit_pct = row.sHitForWarriors
        2, 7, 8   => hit_pct = row.sHitForRogues
        3, 9, 10  => hit_pct = row.sHitForMages
        4, 11, 12 => hit_pct = if cat(target.PlayerClass) == 4 and target.m_bStrStats <= 150
                               { row.sHitForPriests } else { row.sHitForPriestAttacker }
        other     => hit_pct = row.sHitForKurians

; hit roll
if row.Type != 0:                                                  ; fixed chance
    r = RandRange(attacker, 0, 100)
    band = if row.Hitrate < r { 4 } else { 2 }                     ; 4 = miss, 2 = hit
else:                                                              ; relative chance
    band = GetHitRate(attacker, (attacker.m_fTotalHitrate / target.m_fTotalEvasionrate) * f32(row.Hitrate) * 0.01)

; base value
reduced_spread = false
if row.Type != 2:
    temp = trunc( (f32(hit_pct) * 0.01) * f32(hitB) )
else if cat(attacker.PlayerClass) != 2:
    temp = trunc( f32(attacker.m_bAttackAmount * attacker.m_HandAttack) * f32(hit_pct) * 0.0125 * 0.01 )
else match _DAT_14beeb52c:                                         ; tunable, compiled 2
    2 => temp = trunc( f32(attacker.m_bAttackAmount * attacker.m_sTotalHit) * f32(hit_pct) * 0.01 * 0.01 );  reduced_spread = true
    3 => temp = trunc( f32(attacker.m_bAttackAmount * attacker.m_sTotalHit) * f32(hit_pct) * 0.0125 * 0.01 )
    4 => temp = trunc( (f32(hit_pct) * 0.01) * f32(AP) * 0.01 );  reduced_spread = true
    _ => the `m_HandAttack` form above

; result
if band not in {1, 2, 3}: damage = 0
else if DAT_14c48df24 != 0: damage = temp                          ; 0 in the image
else:
    k = if reduced_spread { _DAT_14beeb5a8 } else { _DAT_14beeb5a4 }      ; tunables, compiled 0.15 and 0.2
    r = RandRange(attacker, 0, trunc(f32(temp) * k))
    damage = i16( trunc( f32(r) * 0.3 + f32(temp) + 0.99 ) )
```

Float order of the last line: `(r × 0.3) + temp`, then `+ 0.99`. The `i16` narrowing is in the body (`MOVSX EBX, AX`): a value above 32767 wraps. The port narrows the same way.

Draw order: (fixed-chance rows) the hit roll, then the spread roll. `GetHitRate` draws inside itself (attack-and-defence document); it returns the band 1..4.

Not read by the core: `AddDamage`, `Delay`, `ComboCount`, `ComboDamage`, `ComboType`, `Range`, the six `sAddFor…` columns. They belong to the stripped apply and stay `guessed` (`tables/magic_type_1.md`).

`Type` values in the data: 0 (132 rows), 1 (112), 2 (12, all `Toxic Dagger` and kin, `hit` 24), 10 (14), 11 (4), 12 (2). Only "0 / not 0" (hit roll) and "2 / not 2" (base value) are tested here; the meaning of 10, 11, 12 (life gain, low-HP bonus) is in the stripped apply.

### 6.3 Type 2: arrow (`pSkill.Type1 == 2`, or `pSkill.iNum` is one of the six ids in §5.2)

```
row = MAGIC_TYPE2[pSkill.iNum];  if row == null: return -1
if row.HitType == 1 or row.HitType == 2:
    r = RandRange(attacker, 0, 100)
    band = if row.Hitrate < r { 4 } else { 2 }
else:
    band = GetHitRate(attacker, (attacker.m_fTotalHitrate / target.m_fTotalEvasionrate) * f32(row.Hitrate) * 0.01)
spell_count = row.NeedArrow
add_pct: u16 = match (target.m_unitType == 0, target.PlayerClass % 100):
    (true, 1 | 5 | 6)    => row.sAddDamageWarriors
    (true, 2 | 7 | 8)    => row.sAddDamageRogues
    (true, 3 | 9 | 10)   => row.sAddDamageMages
    (true, 4 | 11 | 12)  => row.sAddDamagePriests
    otherwise            => row.sAddDamageKurians            ; every non-player target, and other classes
temp = trunc( (f32(add_pct) * 0.01) * f32(hitB) )

if band not in {1, 2, 3}: damage = 0
else if DAT_14c48df25 != 0: damage = temp                     ; 0 in the image
else:
    c  = RandRange(attacker, 1, 100)                          ; always drawn
    cc = if attacker.m_unitType == 0 { _DAT_14c48def4 } else { 0 }       ; runtime global, 0 in the image (O-3)
    r  = RandRange(attacker, 0, trunc(f32(temp) * _DAT_14beeb5a4))        ; 0.2
    damage = i16( trunc( f32(r) * 0.3 + f32(temp) * 0.6 + 0.99 ) )        ; (r*0.3) + (temp*0.6), then + 0.99
    if c < cc:
        attacker.Seed = step(attacker.Seed)
        m: f64 = f64(frac(Seed)) * (f64(_DAT_14beeb5b0) - f64(_DAT_14beeb5ac)) + f64(_DAT_14beeb5ac)     ; 0.3 and 0.2
        damage = i16( trunc( (m as f32) * f32(damage) ) )
```

Findings: the column `AddDamage` (+0x14) is **never read**; a monster takes `sAddDamageKurians`. `HitType` 0 and 4 use the relative roll, 1 and 2 the fixed roll (data: 0 ×46, 2 ×38, 4 ×2). There is no "× 1.8" and no "raw attack" form. A skill that is neither type 1 nor in the type-2 set leaves `damage = 0` here (with `band = 1`, so the arrow branch still consumes its draws) and only gains the elemental and later steps.

### 6.4 After the roll: the common chain (exact order)

```
A. if attacker.m_unitType == 0 and cat(attacker.PlayerClass) == 3 and pSkill != null:        ; mage line
       build a skill record (row pointers for Type1 and Type2)
       if record.type3_row != null: damage = 0x1412b4120(record, target, -damage, type3_row.Attribute, false)
       ; type3_row is set iff Type1 or Type2 is 3 and the row exists. 0x1412b4120 is the stripped stub and
       ; returns 0 in the client: the server's magic-damage function is not available (STUB).
       ; Without a type-3 row the damage is unchanged. GetMagicDamage is skipped on this path either way.
   else:
B.     damage = GetMagicDamage(attacker, damage, target, spell_count, &hp_leech, &mp_leech, &mp_burn, &reflect)   ; §4
C. damage = GetACDamage(attacker, damage, target)                                ; attack-and-defence document
D. if target.m_unitType == 0:
       if cat(attacker.PlayerClass) == 2 and target.m_byRogueDamageToxicBoost > 0
          and (pSkill == null or pSkill.Type1 in {1, 2}):
           damage += (target.m_byRogueDamageToxicBoost * damage) / 100
       damage = damage / 2                                                       ; toward zero
       if target.m_iAffectDamagePct != 100: damage = (damage * attacker.m_iAffectDamagePct) / 100
       if attacker.i32[+0x1840] > 0: damage += attacker.i32[+0x1840]
   else if attacker.u8[+0x168] == 3 and attacker.CurrentRomType == 4
           and attacker.m_IncreaseDungeonMonsterDamageRate > 0 and DAT_14beeb697 != 0:
       damage += (damage * attacker.m_IncreaseDungeonMonsterDamageRate) / 100
E. if attacker.m_IncreaseDamageSuccessRate > 0 and attacker.m_IncreaseDamageRate > 0 and DAT_14beeb699 != 0:
       chance = attacker.m_IncreaseDamageSuccessRate
       if spell_count > 1 and chance != 10000: chance = chance / spell_count
       if RandRange(attacker, 1, 10000) <= chance: damage += (damage * attacker.m_IncreaseDamageRate) / 100
F. if target.m_unitType == 0:
       if target.i32[+0x14ec] > 0 and target.i32[+0x14f0] > 0
          and (target.hp / target.MaxHp) * 100 >= target.i32[+0x14ec]:           ; integer quotient first: 0 or 1
           damage = (target.i32[+0x14f0] * damage) / 100
       if DAT_14beeb7ff != 0 and cat(target.PlayerClass) == 4 and target.m_bIntStats > _DAT_14beeb800:    ; 150
           damage = ((_DAT_14beeb804 + 100) * damage) / 100                      ; 10
       if attacker.i32[+0xb90] > 0 and (_DAT_14beeb7c8 == 0.0 or attacker.i64[+0x1bf8] <= now):
           if RandRange(attacker, 1, 10000) <= attacker.i32[+0xb90] * 100:
               damage += (damage * _DAT_14beeb7f4) / 100                         ; 25
               attacker.i64[+0x1bf8] = now + floor(f64(_DAT_14beeb7c8 * 1.0e7 + 0.5))     ; 30 s
G. if damage > 0 and attacker.i32[+0xb98] != 0: damage += attacker.i32[+0xb98]
H. if attacker.i32[+0x14e4] > 0:
       burn = min((attacker.i32[+0x14e4] * damage) / 100, _DAT_14beeb818)        ; cap 2000
       MSpChange(target, -burn);  attacker.i32[+0x14e4] = 0;  0x1456219b0(0xFD, attacker, 1, 0)      ; as in §6.1, kind 0xFD
I. ApplyHPMPSpecificChange(attacker, damage, target, hp_leech, mp_leech, mp_burn, reflect)    ; 0x145778cb0, §7.5
J. return damage
```

Step D reads the **target's** `m_iAffectDamagePct` for the test and the **attacker's** for the product; that is what the body does. `attacker.u8[+0x168]` in step D is an engine actor byte compared with 3 (name OPEN). Step F's HP test divides before multiplying, so it is true only at full HP (for a threshold up to 100).

### 6.5 Worked examples

Illustrative attacker inputs (not captured values) with the real rows. Target: a monster, `m_sACPercent` 100, `m_sACAmount` 0, every bonus byte 0, no clan bonus, kind code outside 10..249.

1. `Superior Impact` 30156912 (`MAGIC_TYPE1`: `Type` 1, `Hitrate` 100, `hit` 290). Attacker `m_sTotalHit` 511, `m_bAttackAmount` 100 → `AP` = 51100; `m_sTotalAc` 30 → `hitB` = 102200 / 270 = 378. Hit roll: `RandRange(0,100)`, miss only if 100 < r, so never. `temp` = trunc(2.9 × 378) = 1096. Spread roll `RandRange(0, trunc(1096 × 0.2) = 219)`: r = 0 → **1096**, r = 100 → **1126**, r = 219 → **1162**. Then §6.4 (a mace wielder of the priest line: step B adds the weapon's elemental term, e.g. +83 from §4.7).
2. The same skill against a **player** of the warrior line: `hit_pct` = `sHitForWarriors` 300 → with `hitB` 378, `temp` = 1134, range **1134..1202** before steps B–J; step D then halves.
3. `Toxic Dagger` 30160043 (`Type` 2, `hit` 24), rogue-line attacker, `m_sTotalHit` 600, `m_bAttackAmount` 100, compiled `_DAT_14beeb52c` 2: `temp` = trunc(60000 × 24 × 0.01 × 0.01) = 144 (independent of the target's defence); spread `RandRange(0, trunc(144 × 0.15) = 21)` → **144..151**.
4. `Rapid Arrow` 30154407 (`HitType` 0, `sAddDamageKurians` 100, `NeedArrow` 1) on a monster, `AP` 60000, `m_sTotalAc` 30 → `hitB` 444, `temp` 444; draws: crit roll `RandRange(1,100)`, then `RandRange(0, 88)`: r = 0 → **267**, r = 88 → **293**. Against a rogue-line player the column is `sAddDamageRogues` 125 → `temp` 555 → **333..367**.
5. `Arrow Shower` 30326349 (`Type1` 3, forced into this leg; column 273): `temp` = trunc(2.73 × 444) = 1212 → **728..800**.

Replaces: `hdko-magic-engine.md` §3.1 and §5 **F8** (type 1), §3.2 and **F8b** (type 2); `hdko-archer-mage-skills.md` §6 **A1** (arrow damage: no 1.8, spread range 0.2 × temp, class column) and **A2** (hit roll: `HitType` 1 and 2 fixed, miss iff `Hitrate < RandRange(0,100)`, so `Hitrate` 100 never misses).

## 7. Damage application (item 3)

### 7.1 `ApplyDamageServerNative` 0x145778400

`ApplyDamageServerNative(int Damege, MMO_Native_Player* DamegeCurser, int SkillId, uint8 Type, uint8 TypGrup)`; `this` is the unit whose HP changes. `Damege < 0` is damage, `> 0` healing. (`ApplyTargetDamageServerNative(Damege, TargetPawn, SkillId, Type)`, thunk 0x14550A940, is the mirror call on the attacker; its body was not read, O-5.)

```
if IsDead(self) or source == null or source is pending destroy: return
; party statistics only (no HP effect)
if source.m_unitType == 0 and source.PartID >= 0 and party(source) != null:
    if Damege < 0: d = min(|Damege|, self.hp);  if d > 0: 0x1456e5230(party, source, d)
    if Damege > 0: h = if self.hp + Damege < self.MaxHp { Damege } else { self.MaxHp - self.hp };  if h > 0: 0x1456e54c0(party, source, h)
hop to the worker thread if on the game thread, then 0x1457786e0(self, Damege, source, SkillId, Type, TypGrup)
```

### 7.2 0x1457786e0

```
if IsDead(self): return
if self.m_unitType == 0:
    if source != self and self.i32[+0x183c] != 0: amount = self.i32[+0x183c]      ; fixed override
else if amount < 0 and amount < -self.hp: amount = -self.hp                       ; an NPC never takes more than it has
if SkillId != 0 and TypGrup == 1: notify the server object manager (self, SkillId, 100)
if source != null and amount == 0:
    if source.m_unitType == 0: 0x145780740(source, 1)                             ; the body the peer labelled the 0x17 handler; its role here is unread (O-5)
    return
if amount < 0: combat-state touch 0x1457ac6f0 on self if a player, and on source if a player
if self is an NPC without an owner entry: post the AI damage task (self, amount, source)
HpChange(self, amount, source, 1, 0, 0)                                           ; 0x14577c5f0
```

The NPC clamp happens **before** the wear call of §7.3. This is what makes the captured wear values come out (§8.3).

### 7.3 `HpChange` for an NPC or monster (0x14577c5f0, non-player arm)

```
if amount == 0 or IsDead(self) or the death latch (+0x32b0) is set: return
old = self.hp
a = clamp(amount, -200000, 200000)
if a < 0: self.hp = if old < -a { 0 } else { old + a }
else:     self.hp = min(old + a, self.MaxHp)
if source == self: source = null
if source valid:
    if source.m_unitType == 0:
        if a < 0:
            if not skip_wear: ItemWoreOut(source, 1, -a)                          ; attacker's weapons, §8
            combat-state touch on source
        notify = true
    0x145774810(self, source, a)                                                  ; damage ledger / aggro (O-5)
if self.hp < 1: death (latch, corpse, loot, kill credit; not part of this document)
if notify: 0x1457b34c0(self, a, source, 0)                                        ; target HP change sent to the attacker
```

### 7.4 `HpChange` for a player (0x1457a61b0)

`HpChange(self, amount, source, touch: bool, raw: bool, flag6, heal_when_dead: bool)`. For `amount < 0`:

```
1. if amount == 0: return.  If IsDead(self): return.
2. a = max(amount, -200000)
3. if not raw and source valid:
       if source.m_unitType == 0: ItemWoreOut(source, 1, -a); combat-state touch on source      ; attacker's weapons
       ItemWoreOut(self, 2, -a)                                                                 ; victim's armour
4. stamp the last-damage time
5. if (self.m_bAuthority == 0 or self.m_bAuthority == 250) and a != -29832: return              ; no HP loss for these authorities
6. if self.m_bResHpType in {1, 2}: set 0 (stand up)
7. if touch: combat-state touch on self
8. if not raw:
   a. if self.m_bMirrorDamage and self.PartID >= 0:
          share = (a * self.m_byMirrorAmount) / 100;  a -= share
          members = party members of self;  if members.len > 1: share = share / (members.len - 1)
          for each member != self: HpChange(member, share, null, true, false, 0, false)
      else if self.u8[+0x15d1] != 0 and source != null:                                         ; MP pays first
          if |a| <= self.mana: MSpChange(self, a); 0x1457b3ce0(self, a, source); return
          paid = self.mana;  a = paid - |a|;  MSpChange(self, -paid); 0x1457b3ce0(self, -(self.mana read again), source)
   b. if self.m_bManaAbsorb > 0:
          part = (self.m_bManaAbsorb * amount) / 100                              ; from the ORIGINAL amount; negative
          a -= part
          if self.m_bManaAbsorb == 15 and self.m_bManaAbsorbtime == 0: MSpChange(self, part * 4)
          else if self.m_bManaAbsorbtime != 0:
              if self.m_bManaAbsorbtime < 5: MSpChange(self, |part|)
              self.m_bManaAbsorbtime += 1
          else: MSpChange(self, part)
   c. if DAT_14c48dfe8 == 0:
          if self.i16[+0x15cc] != 0 and self.i16[+0x15ce] != 0 and RandRange(self, 0, 100) <= self.i16[+0x15ce]:
              a = a - (self.i16[+0x15cc] * a) / 100
          c = self.PlayerClass % 100
          if cat(c) == 2 and self.m_bLevel > 51 and 51 < self.u8[+0x30e3] <= DAT_14beeb660: a = (a * 95) / 100
          if c in {6, 8, 10, 12}:
              p = self.u8[+0x30e4]
              if 10 <= p <= DAT_14beeb660 and self.m_bLevel >= 70: a = (a * 85) / 100
              else if 5 <= p <= 9 and self.m_bLevel >= 65:         a = (a * 90) / 100
9. if a >= 0 (reduced to zero or above by step 8): step 10.  Otherwise:
       if self.UserEventDamage != 0: a = self.UserEventDamage         ; replaces the amount; a positive value continues as healing (step 10)
       if a >= 0: step 10
       else if -a < self.hp: self.hp += a
       else: self.hp = if (source != null and self.ptr[+0xaf8] == source) or self.m_bAuthority == 0 { 101 } else { 0 }
10. healing:
       entered with amount > 0: if IsDead(self) and not heal_when_dead: return;  a = min(amount, 200000);
           if self.m_bIsUndead: a = -a and continue at step 9 (steps 3 to 8 are not run)
       entered from step 8 or 9 with a >= 0, or not undead: self.hp = min(self.hp + a, self.MaxHp)
11. passive buffs at HP thresholds (fixed skill ids through ExecType4Buff; not arithmetic)
12. if hp changed: 0x1457b34c0(self, a, source, flag6, capped original)  ; HP change to the client(s);  party HP update
13. if self.hp <= 0 and not already dying: death (0x1457b4fd0(self, 1)), killer's on-kill passives, death task
```

`DAT_14beeb660` is 85 in the image. The absorb counter (`+0x14d8`) is consumed earlier, in the damage core (§6.1), not here.

### 7.5 `ApplyHPMPSpecificChange` 0x145778cb0: leech, burn, reflect

Called as step I of §6.4 with the final `damage` and the four percentages of §4. Message keys in the body: `ApplyHPMPSpesificChange_HPLeech`, `_MPLeech`, `_MPLeech2` ("MP Burned"), `_ReflectDamage`.

```
v: i32 = 0
if hp_leech > 0:  v = |(damage * hp_leech) / 100|;  HpChange(attacker, +v, attacker, false, false, 0, false)
if mp_leech > 0:  v = |(damage * mp_leech) / 100|;  MSpChange(attacker, +v)
if target.m_unitType == 0:
    if mp_burn > 0: v = -|(damage * mp_burn) / 100|;  MSpChange(target, v)
    if reflect > 0: w = (damage * reflect) / 100 + v;  HpChange(attacker, -|w|, target, true, false, 0, false)
```

`v` is one register across the four steps: the reflect amount **adds the value left by the last earlier step** (the leech amount, or the negative burn amount, or 0). That is the body's behaviour (0x145779462 `ADD EAX, EBX`), copied as is. MP burn and reflect apply only against a player target.

### 7.6 Order of application, summarised

For one physical hit or type-1/2 skill hit: absorb counter → block flag → hit roll → base value and spread → weapon elemental add and drain rolls → `GetACDamage` → class and PvP multipliers (`÷2`) → chance bonus → rune critical → flat add → one-shot MP burn → **leech, burn, reflect on the computed damage** → the caller writes HP: NPC clamp to current HP → wear on the attacker's weapons → (player victim) wear on armour, mirror split or MP-first, mana absorb, chance reduction, passives → clamped HP write → HP notification → death at 0.

Notifications named by the bodies: the HP change to the attacker (0x1457b34c0), the party HP update (0x1457c4ae0), the zero-result notice (0x145780740), the durability update (inside 0x1457bcfa0, §8). Mapping them to wire records is the kill-sequence work of R3-06/R3-08; the captured order (s2c 0x34 durability one round trip after the request, then the HP and death records) is consistent with "wear inside the HP change, before the HP notification".

## 8. `ItemWoreOut` (item 4) — body 0x14579c830

`ItemWoreOut(int Type, int Damage)`.

### 8.1 Amount

```
wear: i32 = trunc( sqrtss( f32(Damage) * 0.05 ) )        ; single precision throughout
```

```
14579c8c2  MOVD XMM0, R13D ; CVTDQ2PS XMM0, XMM0
14579c8ca  MULSS XMM0, [0x148f773e4]                     ; 0x3D4CCCCD
14579c8d2  SQRTSS XMM0, XMM0
14579c8d6  CVTTSS2SI R12D, XMM0
```

Steps: 0..19 → 0, 20..79 → 1, 80..179 → 2, 180..319 → 3, 320..499 → 4, 2000 → 10, 200000 → 100.

### 8.2 Slots and `Type`

Slot order table at 0x14beec430: `[6, 8, 1, 4, 10, 12, 13, 24, 25, 26, 27, 28, 29, 30]` (`EquipmentType`: `WeaponRight`, `WeaponLeft`, `Head`, `Torso`, `Legs`, `Hands`, `Feet`, then the seven gathering-tool slots).

| `Type` | Meaning | Slots visited | Skips when `wear == 0` |
|---|---|---|---|
| 1 | the unit dealt damage | the first 2 (6, 8) | yes |
| 2 | the unit took damage | all 14 | yes |
| 3 | restore to maximum | all 14 | no |
| 4 | restore by percent (`Damage` is the percent) | all 14 | no |
| other | nothing | — | — |

For each visited slot the item must exist (`ItemNum > 0`, a table row) and `Damage >= 0 or Duration > 0`. Then:

```
tool   = slot in 24..30
weapon = slot == 6 or slot == 8
shield = ITEMTABLE.Kind / 10 == 6
Type 1: wears the slot unless it holds a shield                          ; so: weapons in 6 and 8
Type 2: wears the slot if not tool and (not weapon or shield)            ; so: slots 1, 4, 10, 12, 13 and a worn shield
Type 3: new = ITEMTABLE.Duration (maximum), always notified
Type 4: new = Duration + (ITEMTABLE.Duration * Damage) / 100, always notified

wearing a slot:
    old = e.Duration
    if wear < old:
        new = old - wear
        p_new = trunc(f64(new) * (1.0 / f64(max)) * 100.0);  p_old = trunc(f64(old) * (1.0 / f64(max)) * 100.0)     ; max = ITEMTABLE.Duration
        notify = (p_new / 5 != p_old / 5) and (65 <= p_new <= 69 or 25 <= p_new <= 29)
    else:
        new = 0;  notify = old > 0
    0x1457bcfa0(self, 1, slot, new, notify, 2)                           ; stores the duration and sends the update
```

Gathering-tool slots are in the table but neither wearing type touches them; they matter only for types 3 and 4. The store callee `0x1457BCFA0` (read 2026-12-22, Phase 4 Task 37) raises a new duration below 0 to 0 and holds it at the row's `Duration`; it changes and sends nothing when the value stays the same, when `SellPrice` is 2, and for the kinds 252, 255 and 91 to 94. For a worn item that reaches 0 or its maximum it runs the stat recalc, and for the slots 6 and 8 it calls `0x1457B4CE0`, which posts one more message with the slot, the item and the duration (not resolved).

### 8.3 Which damage value

- Dealt, against an NPC or monster: `−a` of §7.3, i.e. the amount **after** all mitigation, **after** the clamp to the target's remaining HP (§7.2) and the ±200000 cap. Attacker, type 1.
- Dealt and taken, against a player: `−a` of §7.4 step 3, i.e. the amount after all mitigation and the −200000 cap, but **before** the victim's mirror, MP-first, mana-absorb and passive reductions. Attacker type 1, victim type 2. A victim wears armour even when its authority takes no HP loss (step 3 precedes step 5).
- Not called when the HP change is flagged `raw`, when it has no source (the mirror shares of §7.4 step 8a) or when it is healing (the leech). The reflected damage of §7.5 does wear: the original target's weapons (type 1) and the original attacker's armour (type 2).

Captured facts (`observation-offline.md` §1.3, §7.2):

| Fact | Computation | Result |
|---|---|---|
| basic hit that kills a 20 HP monster: weapon −1 | amount clamped to 20; trunc(sqrt(20 × 0.05 = 1.0)) | 1 ✓ |
| `Superior Impact` that kills a 210 HP monster: weapon −3 | amount clamped to 210; trunc(sqrt(10.5) = 3.24) | 3 ✓ |

The second row also confirms the clamp order: the unclamped skill damage of a level-82 character is far above 319, which would give 4 or more.

Replaces: the guessed "−1 per hit" and `hdko-archer-mage-skills.md` §6 **A5** (bow wear per landed arrow: the same function, type 1, slots 6 and 8, per HP change).

## 9. `isInAttackRange` (item 5) — body 0x1457cbca0

`isInAttackRange(MMO_Native_Player* pTarget, int pSkillID) → bool`.

### 9.1 Distance, 0x145608f40

```
dist: f32 = ( sqrt( dy*dy + dx*dx + dz*dz ) * 0.01 ) as f32       ; all f64 until the final narrowing
```

`dx, dy, dz` are the differences of the two actors' root-component world locations (UE centimetres, `f64`). Three-dimensional, centre to centre, no radius subtracted. The `× 0.01` makes it **metres**. A missing root component counts as the zero vector; an invalid target gives `f32::MAX`.

### 9.2 The test

```
if target == null: return false
if target == self or self.m_unitType != 0: return true            ; only players are range-checked here
weapon: f32 = 0.0
e6 = slot 6: if e6.ItemNum != 0 and e6.Duration > 0: weapon = f32(ITEMTABLE[slot 6].Range)
else e8 = slot 8: if e8.ItemNum != 0 and e8.Duration != 0: weapon = f32(ITEMTABLE[slot 8].Range)

if pSkillID == 0 or no MAGIC_TABLE row:                           ; basic attack
    limit = if weapon != 0.0 { weapon + 10.0 } else { 10.0 }
    return dist <= limit

if skill.Moral != 7 and skill.Moral > 4: return true              ; only self/friend/party (1..4) and enemy (7) are measured
match skill.Type1:
    2 => row = MAGIC_TYPE2[skill.iNum];  if row == null: return false
         return not ( f32(row.AddRange) + weapon + 50.0 < dist )
    3 => base = 10.0;   if skill.Range != 0.0: base = skill.Range;   return dist <= base + 10.0 + 0.0
    1 => base = weapon; if skill.Range != 0.0: base = skill.Range;   return dist <= base + 10.0 + weapon
    _ => base = weapon; if skill.Range != 0.0: base = skill.Range;   return dist <= base + 10.0 + 0.0
```

Units: `MAGIC_TABLE.Range` (metres, R3-06), `ITEMTABLE.Range`, `MAGIC_TYPE2.AddRange` and the constants 10 and 50 are all added without conversion and compared with the metre distance. So the item `Range` and `AddRange` act as metres here (a bow `Range` of 320..420 plus `AddRange` 100 plus 50 is far beyond any real distance: for arrows this client-side test is effectively always true; the real reach must be enforced elsewhere). `Moral` values 10 and above (areas) are never measured.

Examples: unarmed basic attack → 10 m. A club with `Range` r → `r + 10`. `Superior Impact` (`Type1` 1, `Range` 0) → `2 × weapon + 10`. `Holy Shock II` (`Type1` 3, `Range` 25) → 35 m. `Healing Spring` (`Moral` 2, `Type1` 3, `Range` 25) → 35 m. `Chosen` (`Moral` 4, `Type1` 4, `Range` 300000) → 300010 m. `Sprint` (`Moral` 1) targets the caster: true at once.

Replaces: `hdko-magic-engine.md` §5 **F17** (15 m + range ÷ 10) and `hdko-archer-mage-skills.md` §6 **A3** as far as the client gate goes. The server's own reach for arrows stays `guessed`.

## 10. `FlySkillConsume` (item 6) — body 0x145785920

`FlySkillConsume(MAGIC_TABLE pSkill)` (the row by value). Only for a player (`m_unitType == 0`).

```
count: u8 = 1
if pSkill.Type1 == 2 and MAGIC_TYPE2[pSkill.iNum] exists:
    count = low byte of NeedArrow;  if count == 0: count = 1
RemoveItem(self, pSkill.UseItem, count, 1, 0, 0)                  ; 0x1457aecf0: the ammunition item id and count
MSpChange(self, -pSkill.Msp)
if DAT_14beeb76c != 0 and not self.m_bInstantCast and pSkill.ReCastTime > 0.0:        ; tunable, compiled 1
    cd: f32 = pSkill.ReCastTime
    if (self.u8[+0x2c8c] & 0x40) != 0 and a per-skill override map (0x14beeb940) has pSkill.iNum: cd = that value
    self.cooldowns[+0x19d8][pSkill.iNum] = now + floor(f64(cd * 1.0e7 + 0.5))         ; 100 ns ticks; under the lock +0x19b0
```

Columns: ammunition item = `UseItem` (+0x6c), count = `MAGIC_TYPE2.NeedArrow` (1 when 0 or when the skill is not type 2), MP = `Msp` (+0x60), cooldown = `ReCastTime` seconds. `Rapid Arrow` → 1 × item 391010000, 7 MP, no cooldown (`ReCastTime` 0). `Tripple Shot` → 3 arrows, 35 MP. `Spectral Spear` (`NeedArrow` 0) → 1 × item 370008000, 150 MP, 60 s.

The captured MP costs (`Sprint` −2, `Superior Impact` −280, `Chosen` −480, `Healing Spring` −90) all equal `Msp`, the column this body charges; those four skills are not projectile skills, so they confirm the column, not this call site.

Confirms P5 of R3-06 and `hdko-archer-mage-skills.md` §6 **A5** (arrows consumed at the release) and **M6** as corrected (MP at the release).

## 11. Tunables used (compiled values; readers only)

| Address | Type | Value | Role |
|---|---|---|---|
| 0x14beeb520 | i32 | 32500 | basic-attack damage returned for an attacker with `m_bAuthority == 0` (basic attack path) |
| 0x14beeb528 | i32 | 1 | `GetMagicDamage` branch (§4.2) |
| 0x14beeb52c | i32 | 2 | type-1 `Type` 2 base value variant for the rogue line (§6.2) |
| 0x14beeb5a4 | f32 | 0.2 | spread range factor |
| 0x14beeb5a8 | f32 | 0.15 | reduced spread range factor |
| 0x14beeb5ac / 0x14beeb5b0 | f32 | 0.2 / 0.3 | arrow critical multiplier bounds |
| 0x14beeb660 | u8 | 85 | upper bound of the passive counters |
| 0x14beeb697, 0x14beeb699 | bool | 1, 1 | enable dungeon bonus, enable chance bonus |
| 0x14beeb76c | bool | 1 | enable the cooldown stamp in `FlySkillConsume` |
| 0x14beeb7c8 | f32 | 30.0 | rune critical cooldown, seconds |
| 0x14beeb7cc | f32 | 45.0 | item-trigger cooldown, seconds |
| 0x14beeb7d5 | bool | 1 | pass `SpellCount` to the triggers |
| 0x14beeb7f4 | i32 | 25 | rune critical bonus percent |
| 0x14beeb7ff, 0x14beeb800, 0x14beeb804 | bool, i32, i32 | 1, 150, 10 | priest-line target with INT above 150 takes +10 % |
| 0x14beeb808 | i32 | 10 | fixed damage of the disabled mode in §6.1 |
| 0x14beeb818 | i32 | 2000 | cap of the one-shot MP burn |
| 0x14c48def4 | i32 | 0 (uninitialised data) | arrow critical chance, written at runtime (O-3) |
| 0x14c48df24, 0x14c48df25 | bool | 0, 0 | disable the type-1 / type-2 spread |

Each becomes a `content.mechanic_setting` key with status `verified (client default)`, source = the address.

## 12. Open points, each with its next read

- **O-1, closed for the bonus arrays (Phase 4 Task 12):** `0x1457BF640` stores the `ITEMTABLE` byte of every counted slot at `+0x2DE8 + slot × 0x12` and sums it at `+0x30CA`; set rows add to both and to `+0x30C2/4/6`; the slot chances start at 10000. The resistance adds and scales below stay open.
- **O-1 item bonus arrays.** The writers of `+0x2de8` (per slot), `+0x30ca` (totals), `+0x30c2/4/6` and of the resistance adds `+0x2bb1..` / scales `+0x2bb7..`. Next read: the equip-apply callees of `MMONativePlayer_RecalcDerivedStats_body` 0x1457c1070 (0x1457bf640, 0x145778220, 0x145777ff0, 0x145777da0, 0x145778a90, 0x145779770): find the stores to `+0x2de8 + slot*0x12` and confirm amount = `ITEMTABLE` byte and which slots other than 6 and 8 can carry one.
- **O-2 item-skill triggers.** 0x1457c39c0 (on defence) and the weighted pick 0x145792090 (`MAGIC_TRIGGER` group) were not read. Next read: decompile both; they give the `ReceiveDamage…` columns' use and the group weights.
- **O-3 arrow critical chance.** `_DAT_14c48def4` is zero in the image. Next read: `get_xrefs_to 0x14c48def4` for its writer (a server-sent setting or a console variable).
- **O-4 types 3, 4, 5 and the riders — RESOLVED (2026-12-12, live BP read on the local emu; see `formulas-blueprint-magic.md`).** No body in the executable (§5.2) AND no logic in Blueprint: the native events are stubs (`script_bytes 0`) and the Blueprint overrides on `ModularPlayerCharacter_C`/NPC classes are **thin apply-relays (54–108 B)** that receive the already-computed values as event params (`MagicType3DotNpc(SetHp,pTarget)`, `MagicType4DamageEvent(Duration,Speed,Stun,Type,SkillID)`, `MagicType3DamageEvent(SkillID,Stun,TimeDamage)`, the RemoveEvents, `OnDamegeSkill(IsUnlockValue,SkillID)`) and only apply them — no arithmetic touches the params. `OnSkillStun`/`GetDamageNpcToPlayer` have 0 script + no BP override. No `MagicType5*`/`Resurrect` UFunction (type-5 = `ExecType5Buff`; heal amount arrives as a param like `SetHp`). ⇒ the type-3/4/5 damage/heal/DoT/status arithmetic is **server-side**; it stays `guessed` and the numbers are **observation-only** (capture the applied `SetHp`/Duration/Stun over a cast series). Full per-event bytecode-length evidence: `formulas-blueprint-magic.md`.
- **O-5 unnamed callees of the application chain.** 0x1457ac6f0 (combat-state touch), 0x145774810 (damage ledger), 0x1457b34c0 (HP notification), 0x1457b3ce0 (MP-first notification), 0x145780740 (zero-result notice), 0x1457bcfa0 (duration store and update), `ApplyTargetDamageServerNative` (thunk 0x14550A940). Next read: decompile each; 0x1457b34c0 and 0x1457bcfa0 name the wire records.
- **O-6 `IsDead`.** The virtual at vtable +0x1060. Next read: the `MMO_Native_Player` vtable entry 0x20c.
- **O-7 unreflected fields** listed OPEN in §2 (`+0x14d8`, `+0x14e4`, `+0x14ec/f0`, `+0x183c`, `+0x1840`, `+0xb90`, `+0xb98`, `+0x15cc/ce`, `+0x15d1`, `+0x29b2[]`, `+0x2aae/f`, `+0x2ab1[]`, `+0xf14/18`, `+0x30e3/4`, and in §7 the pointer `+0xaf8` and the death latch `+0x32b0`). Next read: the type-4 buff apply in Blueprint (O-4) or the saved-buff restore path that writes them. Until then a port implements the arithmetic with these as named inputs of value 0 (inactive), not as guessed buffs (R-PROTO-1).
- **O-8 server seeding and tunables.** The official values of §11 and the seeding of the streams cannot be read from the client. Confirmation = the K134 observation sessions (spread width 0.2 × base for a type-1 skill; N2 = 30 `Superior Impact` hits).

## 13. What this replaces

| Earlier formula (status `guessed`) | Where | Now |
|---|---|---|
| F8 type-1 skill damage | `hdko-magic-engine.md` §3.1, §5 | §6.2, verified |
| F8b, A1, A2 arrow damage and hit roll | `hdko-magic-engine.md` §3.2, §5; `hdko-archer-mage-skills.md` §6 | §6.3, verified |
| A5, M6 consumption at release | `hdko-archer-mage-skills.md` §6 | §10, verified |
| F17, A3 reach (client gate) | both studies | §9, verified |
| durability "−1 per hit" | `blockers.md` Batch A, `observation-offline.md` §7.2 | §8, verified, both captures reproduce |
| "GetMagicDamage = element loop / spell damage" | `blockers.md` Batch A, Batch B | §4, corrected |
| "apply order: mitigate → ApplyDamageServerNative → death" | `blockers.md` Batch A | §7, verified with the full order |
| F9, F10, F11, F12, M1–M4 (magic damage, heal, over time, rider resist) | both studies | **unchanged, still guessed**: no client body (§5.2, O-4) |

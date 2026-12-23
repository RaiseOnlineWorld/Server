# HDKO archer and mage skills: flows mapped onto the Rise tables and records (K138)

**Task:** research for plan Tasks 25, 28 and 31 (`docs/superpowers/plans/2026-12-11-phase-3-combat.md`), deeper than `docs/phase-3/hdko-magic-engine.md` on the two skill families the observation Priest cannot show: arrows (MAGIC_TYPE2) and mage spells (MAGIC_TYPE3 with their MAGIC_TYPE4 riders, and MAGIC_TYPE8 where mages use it). **Decisions and rules:** K138, K40, K33, K140 U-4, D-11, R-PROTO-1/2/7/10, R-ARCH-1/2/3/6/8, R-RUST-3, R-SEC-3. Written 2026-12-12. No code, no catalog change.

**Status of every HDKO point: design reference, not evidence (K138, K40).** HDKO ports the KO "2369" reference server. Its wire format is KO's and is never taken. Every value or formula below that comes from HDKO is `guessed (HDKO)` and needs a line in `docs/phase-3/guessed-values.md` when a task uses it (R-PROTO-10). Where a Rise row differs from KO, the Rise row wins.

**Short names** (those of `hdko-magic-engine.md`, plus four). `ME` = `C:/ko/hdko/Server/game/magic/MagicEngine.cpp`; `Upc` = `hdko/game/unit/Upc.cpp`; `Unit.h` = `hdko/game/unit/Unit.h`; `CM` = `hdko/game/math/CombatMath.cpp`; `K/` = `hdko/game/common/constants/`; `hdko-doc/` = `hdko/docs/server/`; `impl` = `hdko-doc/MagicEngine-implementation.md`. `magst` = `docs/phase-3/hdko-magic-engine.md`; `blk3` = `docs/phase-3/blockers.md`; `off3` = `docs/phase-3/observation-offline.md`; `proto3` = `docs/phase-3/observation-protocol.md`; `tables/` = `docs/data/tables/`; `ram/` = `data/builds/2026-12-04/dump_ram_*.jsonl`; `tcp.md` = `docs/protocol/tcp.md` (the catalog as a document). **New:** `fly` = the DataTable `DT_FlyVFXInfoDB` in `data/builds/2026-12-04/data/database/pak_mmo_datatables.jsonl` (source of `content.magic_flying_effect`); `dump` = `C:/riseonlinepoc/docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl` (the client object dump: classes, functions, parameters); `natmap` = `C:/riseonlinepoc/data/ufunction-native-map.json` (the native entry address of each native UFunction, as its exec thunk); `bparrow` = `C:/riseonlinepoc/data/raw/bps/Content__MMO__Projectile__BP_ProjectileArrow1.json` (name table of the projectile Blueprint). "2369 `:n`" is a line of the KO 2369 source as HDKO's comments quote it.

**Plain skill numbers** are used for readability (`plain = magic_id XOR 30249183`, `tables/magic.md:92`). Counts are over `ram/MAGIC*` of build 2026-12-04; "class skill" means a row whose `skill_page_id / 10` is a class 101..212 and whose plain number is below 300000.

**Verdicts:** **take**, **adapt** (the named part changes), **do not take**.

## 1. Findings to read first

Items 1 and 2 are the base the rest stands on. Items 3 to 8 are new in this study; none is a catalog change.

1. **The projectile leg is resolved statically, except its multiplicity** (`blk3:79-95`, peer decompile, a5671baa). Facts, not hypotheses:
   - c2s 0x21 is sent by the client at the **release**: `0x21/0x01` `[0x21][01][i32 skill_id][u64 target_actor_id][u8 target_realm]` with a target, `0x21/0x02` `[0x21][02][i32 skill_id]` without one. It carries no damage, no arrow count and no impact.
   - s2c 0x21 `[0x21][u8 caster_realm][u64 caster_id][u32 skill_id][u8 has_target](+[u8 realm][u64 id])`: the value is the skill id. The handler looks the magic row up, applies the effect and spawns the flying visual.
   - Order: c2s 0x19 phase 1 → cast bar → c2s 0x21 → s2c 0x21 → result records. A refusal is s2c 0x20 with `is_success` 0. A miss has no record.
   - KO's model per step: phase 1 confirmed, phase 2 (release and broadcast) confirmed, the fail path confirmed. **Open:** whether an effecting step exists once per arriving arrow. Section 5 gives the readings and what decides.
2. **The client drives the cast phases** (D-11; `magst` finding 1). Phases 1 and 3 travel on 0x19, the release on 0x21, a failure on 0x20.
3. **The shipping client names the server-side skill functions, with KO's names.** `dump`, class `MMO_Native_Player` (732 functions): `ExecuteSkill(SkillId, bLogWindow, pTarget, Location)`, `ExecType1Skill`, `ExecType2Skill(SkillId, pTarget)`, `ExecType3Buff(SkillId, Location, pTarget, ForceLocation)`, `ExecType4Buff`, `ExecType5Buff`, `GetMagicDamage(Damage, pTarget, SpellCountint, out AmountOfHPLeech, out AmountOfMPLeech, out AmountOfMPBurn, out AmountOfReflectDamage)`, `GetACDamage(Damage, pTarget)`, `GetHitRate(Rate) → byte`, `GetDamagePlayerAtackDamege(pActorTarget)`, `GetDamageNpcToPlayer`, `FlySkillConsume(pSkill)`, `SkillSlotCheckExistItem(pSkill)`, `CheckExistItem`, `RobItemItemID`, `ItemWoreOut(Type, Damage)`, `isInRangeSlow`, `isInAttackRange(pTarget, pSkillID)`, `isHostileTo`, `isAttackable`, `ApplyDamageServerNative`, `ApplyTargetDamageServerNative`. Class `MMOServerObjectMng` holds the server's senders: `SendPlayerOwnerMagicFx(Player, pTarget, Location, SkillNo, OpCode)`, `SendPlayerMagicArrowMultiCast(Player, pTarget, SkillNo)`, `SendPlayerBowAttackMultiCast(Player, TargetId, TargetType)`, `SendPlayerAttackMultiCast`, `SendSocketRemoveSkillLock`. `natmap` gives a native entry for each (for example `GetMagicDamage` 0x14552D7B0, `GetACDamage` 0x145523510, `GetHitRate` 0x14552A530, `ExecType2Skill` 0x14551EA00, `ExecType3Buff` 0x14551EAD0, `ExecType4Buff` 0x14551EC50, `FlySkillConsume` 0x145520610, `GetDamagePlayerAtackDamege` 0x145527130).
   - Status: the **names and parameter lists are verified** (object dump). Whether the bodies are present in the client build, or compiled out for a client, is **not read**. If they are present, Rise's own formulas and gate order can be decompiled, and every `guessed (HDKO)` formula of section 6 can be replaced without a Rogue or Mage capture. This is the most valuable hand-off of this study (section 10, A-1).
   - The parameter lists already show that Rise is not a copy of 2369: `GetMagicDamage` takes a spell count and returns four leech and reflect amounts; 2369's takes the target, the amount and the attribute (`ME:5821`).
4. **The projectile Blueprint decides the open reading.** `bparrow` (class `BP_ProjectileArrow1_C`, parent `MMOSpellBase`) lists in its name table: the overlap and hit events of its sphere, the custom event `FlyActorOverEvent(Target, IsHit)`, and calls of `isHostileTo`, `isDead3`, `isPlayer`, `IsDedicatedServer`, `GetDamagePlayerAtackDamege`, `MagicPacket`, `UnLockSkill`, `InitImpact`, with the members `NeedArrow`, `HitType`, `ArrowIndex`. `MagicPacket` is `SqlLiteBlueprintFunctionLibrary.MagicPacket(OpCode: byte, SkillId, pCaster, pTarget, Location, bIsAnim) → bool` (`dump`; `natmap` 0x1455E3CA0). So the projectile's graph contains a magic call with a phase byte, a hostility and death test of the actor it met, and a test whether it runs on a dedicated server. A name table gives no order: in which event the call stands, which phase value it passes, and on which side of the server test, is not read (the Blueprint bytecode is not on this machine). The native twin is `FlySkillProjectile` (`dump`: `OnSphereBeginOverlap` 0x145554FC0, `OnSphereHit` 0x145555220, `InitImpact`, `SpawnProjectileFlyActor(…, InArrowIndex, …)`).
5. **Rise's archer rows are not KO's** (section 4.4): no penetration shot; `Arrow Shower` and `Stunning Bolt` are ground-area type-3 skills with a cooldown, not five-arrow volleys; the only multi-arrow skills are `Tripple Shot` (3) and `Penta Shot` (5), with `Range` 10 and a single-enemy target type; 70 of 82 arrow skills carry `Range` 0, so the reach comes from the bow; single-arrow skills have real cooldowns up to 80 s.
6. **Rise's mage rows are not KO's either** (section 4.5): no spell needs a staff (`ItemGroup` 9 on all 224 spells); the 54 projectile spells are all single-target with `CastTime` 15, and no area spell has a projectile; 62 slows are named as the second effect while 63 stuns are type-4 rows the skill does not name; fire has no rider at all; no mage blink exists (type 8 holds party warps and `Escape`; the dash is type 18).
7. **`SuccessRate` as the rider chance is weak.** `magst` §3.3 proposed it from the stun and slow rows (2 to 30). The fire rows carry 25 to 30 on 56 of 75 skills and have no rider row at all. Either the column means something else, or fire has a status the tables do not show. It stays one registered guess; the decompile of `ExecType3Buff` / `ExecType4Buff` (finding 3) is the direct way to read which column is rolled.
8. **The bow's basic attack has its own event.** s2c 0x06 `attack_kind` 2 calls `OnSocketReceiveBowPlayerAttack(TargetPawn)` (`tcp.md:488`, guessed, client code), the server sender is `SendPlayerBowAttackMultiCast`, and `GetRSkillIDForArchers() → int` exists (`dump`): an archer's basic attack is probably a skill id (`Quick Shot`, plain 102003/107003/108003: no MP, no cooldown, one arrow). Its request carrier is open (c2s 0x06 with another first byte, or the 0x21 path). Task 24 owns it; nothing is built for it on this study (R-PROTO-1).

## 2. Archer flow in HDKO (type 2), end to end

### 2.1 Phase table

One KO packet per phase; the client sends all three. `Validate` (`ME:3573-4222`) is the one read-only gate of `magst` §2.2, run at every phase; only the archery deviations are listed.

| Phase | Client request | Server checks, in order | Server sends | State kept |
|---|---|---|---|---|
| 1 CASTING (bow drawn) | one packet: skill, target | `Validate` (`ME:4293`). Archery deviations: MP presence is checked here and at the release only (`ME:4108-4113`); the item presence gate is skipped for type 2 (`ME:4085-4089`); the range gate uses a flat 55 m for a skill whose required item is the base arrow (`ME:4175-4177`; `K/Magic.h:943`). Nothing is charged | the phase-1 packet to the neighbourhood (`ME:4296-4298`) | cast stamp per skill `{opened, checked, fly_failed}` (`ME:3345-3348`; `Upc:10434-10441`); cast anchor (`Upc:10424-10432`); moving latch (`Upc:10462-10499`) |
| 2 FLYING (release) | **one** packet per cast, however many arrows | (a) `Validate` again (`ME:4304`). Its cast-time gate at this phase: a quiver skill must be released 312 to 1300 ms after phase 1, +50 ms under an attack-speed buff (`ME:3415-3420`; `K/Magic.h:2394-2395`); any other projectile skill not sooner than `CastTime × 88.3` ms (`ME:3421-3426`; `K/Magic.h:2376`). The anchor is tested here, because the release is the landing opcode of a flying skill (`Upc:10510-10518`; `hdko-doc/MagicEngine.md:74`). (b) Release floor: a landed arrow blocks the next release for 250 ms; an early release is dropped silently (`ME:4313-4315`; `K/MagicUnit.h:96`). (c) MP presence (`ME:4327-4330`). (d) Arrows: count = `NeedArrow`, or 1 when it is 0 (`ME:4332-4333`); all must be present (`ME:4340-4343`) unless the infinity item is held (`ME:4337-4338`); all are removed (`ME:4344`). (e) MP charged once (`ME:4353`) | own MP (`ME:4354`); the bag change of the arrows (inside `ConsumeSkillItem`); the phase-2 packet to the neighbourhood (`ME:4364-4366`) | **ledger:** one record `{skill, time}` per paid arrow, only if the row has a flying effect (`ME:4358-4362`; `Upc:10199-10205`); the stamp marked checked (`ME:3428`) |
| 3 EFFECTING (an arrow connects) | **one packet per arrow that connects on the client**, naming that arrow's victim (`impl:86-87`, `:383`; `ME:5086-5088`) | `Validate` (`ME:4433`): the cast-time gate is skipped (`ME:3356-3358`), the MP and item gates are skipped, the cooldown gate applies. No charge when the row has a flying effect (`ME:4453`), no item (`ME:4447`). Then `ExecuteType2` (section 2.2). Then the cooldown stamp, **once per landing arrow** (`ME:4577-4599`; `ME:4537-4541` notes that KO's multi-arrow rows carry cooldown 0), the second effect type (`ME:4609`), no item | victim's HP; target HP and the number to the caster (`ME:4877-4885`); the phase-3 packet to the neighbourhood with a zero-damage marker on a miss (`ME:4652-4658`, `ME:5141-5145`) | ledger minus one record; a "landed arrow" record (`ME:5154`); the release floor (`ME:5153`); bow wear (`ME:5152`) |

### 2.2 `ExecuteType2`, in the code's order (`ME:5036-5156`)

| # | Step | HDKO file:line | Result when it fails |
|---|---|---|---|
| 1 | The type-2 row exists | `ME:5038-5041` | nothing, no announce |
| 2 | A bow or crossbow is in a hand, unless the skill is one of four thrown-knife ids | `ME:5046-5050`; `Upc:9644-9658` | nothing, no announce (arrows and MP already spent) |
| 3 | Weapons not disabled (disarm), same scope | `ME:5053-5055` | nothing |
| 4 | **A paid arrow is consumed:** expire records older than 2.5 s, erase one record of this skill | `ME:5080-5085`; `Upc:10207-10222`; `K/Magic.h:1229` | announced with the zero-damage marker; deals nothing |
| 5 | The target resolves | `ME:5089-5093` | announce only |
| 6 | Reach: distance ≤ `AddRange` % of the reach source. Source = the bow's item range (left hand first), or the skill's range for a row that needs no arrow, or twice the skill's range for the thrown knives | `ME:5060-5067`, `ME:5097-5102`; `Upc:10244-10263`; `K/Magic.h:1237-1238` | nothing, no announce |
| 7 | Hard cap of about 49 m | `ME:5105-5110`; `K/Magic.h:1243` | announce with the zero marker |
| 8 | Successive-hit suppression: a second landed arrow of the same skill within 500 ms deals nothing unless the victim is closer than about 6.3 m | `ME:5114-5121`; `K/Magic.h:1249-1250` | announce with the zero marker |
| 9 | Hit roll per arrow: `HitType` 1 or 2 rolls the row's `HitRate` flat (`HitRate > rand(0..100)`); `HitType` 0 rolls the relative rate `(hit ÷ evade) × HitRate / 100` through the nine hit bands | `ME:5136`; `CM:60-84`, `CM:187-194`; `K/Magic.h:1283-1295` | damage 0 |
| 10 | Damage (section 6, A1), then the PvP or PvE percent column | `ME:5129-5140`; `CM:163-177` | — |
| 11 | The shared damage path of weapon skills: zero is a complete no-op; HP, kill and reward as for a type-1 hit | `ME:5146`; `ME:4842-4892` | — |
| 12 | After a landed hit: wear the bow, stamp the release floor, record the landing | `ME:5152-5154` | — |

Type 2 never sweeps an area: one landing is one victim (`ME:5086-5088`).

### 2.3 How many packets each kind produces (KO 2369 as HDKO ports it)

| Skill kind | Phase 1 | Phase 2 | Phase 3 from the client | Server announces |
|---|---|---|---|---|
| Single arrow (`NeedArrow` 1) | 1 | 1 | 0 or 1 | 1 + 1 + up to 1 |
| Multi-arrow (KO `Multiple Shot`, 3) | 1 | 1 | 0 to 3, each with its own victim | 1 + 1 + up to 3 |
| Arrow shower (KO, 5) | 1 | 1 | 0 to 5 | 1 + 1 + up to 5 |
| Thrown knife (`NeedArrow` 0) | 1 | 1 | 0 or 1 | the same; one ledger record (`Upc:10200-10201`) |

The client fans the N projectiles; the server never knows which arrows flew, only which the client says connected. That is why 2369 needs the ledger (step 4), the suppression (step 8) and the release floor: without them a replayed phase-3 packet deals free damage at socket rate (`ME:5068-5075`).

### 2.4 The rules, with verdicts

| Subject | HDKO rule | Verdict for Rise |
|---|---|---|
| Pay at release, once | MP and all arrows at phase 2; phase 3 charges nothing (`ME:4316-4354`, `ME:4453`) | **take.** Rise's client reports the release and nothing else (finding 1) |
| Ledger of paid arrows | one record per arrow, consumed per landing, 2.5 s life | **adapt:** the record becomes a flight with a deadline (section 5.5). The 2.5 s is not taken: Rise has a velocity per projectile (section 4.6) |
| Bow requirement | checked at the landing, not at the cast gate; a missing bow wastes the arrows (`ME:5042-5050`) | **adapt:** Rise has `item_group` 7 on 78 of 82 arrow skills, so the bow is a cast gate (gate 8 of `magst` §2.2) and is tested again when the arrow resolves |
| Thrown weapons | four skill ids | **do not take** the ids. Rise states it in data: `NeedArrow` 0, its own `UseItem`, `item_group` 9, `Range` 30 (`Shuriken`, `Spectral Spear`) |
| Infinite ammunition | holding KO's infinity item waives presence and removal (`ME:4337-4338`; `K/Magic.h:960`) | **adapt:** Rise's item is `Quiver of Eternity` (391010101): its text asks for at least 5 arrows carried and says they are not used up. A guess from the text, one register line |
| Range per phase | phase 1 to 3: flat 55 m for quiver skills; at the landing: `AddRange` % of the bow's range, then the 49 m cap | **adapt:** Rise `AddRange` is 100 in every row; the bow's `Range` is 320 to 420 (unit open, section 4.4); `Range` 0 on the skill means the weapon decides. The numbers 55 and 49 are `guessed (HDKO)` |
| Cast time | an absolute window 312 to 1300 ms for quiver skills, not `CastTime` | **do not take** as a refusal. D-11: the cast-time check is lenient and logged. Rise's arrow rows carry `CastTime` 13, 10 or 15 |
| Release floor 250 ms | after a landed arrow | **adapt:** one deadline field; value guessed |
| Successive-hit suppression | step 8 | **do not take** while the server resolves the arrows itself; it exists only against client-reported landings |
| Cooldown | stamped per landing arrow | **adapt:** stamp once, at the release. Rise's single-arrow skills have cooldowns of 3.2 to 80 s on 32 of 82 skills; HDKO's own note asks for this move when an archery row has a cooldown (`ME:4537-4541`) |
| Hit and miss | per arrow; a miss is announced with a marker | **take** the per-arrow roll. A Rise miss has no record (finding 1) |
| Corpse | arrow 1 kills, later arrows do nothing and repeat no reward (`Unit.cpp:357-369`) | **take** (plan Review Focus 3) |
| Observers | one packet per phase; per landing one announce | Rise: s2c 0x19 phase 1, s2c 0x21 at the release; the landing records are section 5 |
| Stealth | a type-2 cast breaks it (`ME:4738-4744`) | **take** (Task 31) |

### 2.5 Fail paths

| Case | HDKO | HDKO file:line | Rise |
|---|---|---|---|
| Gate refusal at phase 1 or 2 | fail packet, nothing charged | `ME:4293`, `:4304` | s2c 0x20 `is_success` 0 (`failed_type` 1 for range, else 0) |
| Not enough MP at the release | fail (casting) | `ME:4327-4330` | s2c 0x20 |
| Not enough arrows at the release | fail (no effect) | `ME:4340-4343` | s2c 0x20; the client's own reason is `SkillHata` ItemError (local) |
| Release sooner than the floor | silent drop | `ME:4313-4315` | answer with 0x20 until `magst` H-8 is settled (guessed) |
| Release outside the archer window | silent unless the skill has a cooldown; the later landings are still processed and find no ledger record | `ME:3385-3395`; `hdko-doc/MagicEngine.md:96-101` | not refused (D-11) |
| No bow at the landing | silent, arrows lost | `ME:5048-5050` | refused at the cast gate instead (2.4) |
| Landing without a paid arrow | announce, zero damage | `ME:5080-5085` | deals nothing; no record |
| Out of reach at the landing | silent | `ME:5100-5102` | the arrow misses: no record |
| Miss | announce with a marker | `ME:5141-5145` | no record (`blk3:89`) |
| Dead target | no-op | `Unit.cpp:357-369` | no-op |

## 3. Mage flow in HDKO (type 3 with type-4 riders; type 8)

### 3.1 Phase table

A spell without a flying effect uses phases 1 and 3. A spell with one adds phase 2 between them (`impl:59-80`).

| Phase | Client request | Server checks, in order | Server sends | State kept |
|---|---|---|---|---|
| 1 CASTING | one packet: skill, target or ground point | the full `Validate` chain of `magst` §2.2 (`ME:4293`). An area target type always becomes a ground cast (`ME:4264-4268`). Nothing is charged | phase-1 packet to the neighbourhood | cast stamp, anchor, latch (as 2.1) |
| 2 FLYING (projectile spells only) | one packet at the release | `Validate` (`ME:4304`): cast time not sooner than `CastTime × 88.3` ms (`ME:3421-3426`); the anchor (the release is the landing opcode). **No charge:** the phase-2 charge block is for type 2 only (`ME:4326`) | phase-2 packet to the neighbourhood | stamp marked checked (`ME:3428`), so phase 3 does not time the cast again (`ME:3439-3441`) |
| 3 EFFECTING | one packet: when the cast bar ends, or when the projectile arrives | `Validate` (`ME:4433`): cast time `× 85.2` unless phase 2 checked it (`ME:3432-3460`); range to a single target is twice the raw range for a cast-bar skill (`ME:4164-4167`; `K/Magic.h:940`); the ground point of an area cast within range + 24 m (`ME:4206-4220`; `K/Magic.h:1005`). Then: the effect row exists (`ME:4441`) → MP (`ME:4467-4470`) → first effect type (`ME:4564`; a refusal stops here, `ME:4573-4576`) → cooldown (`ME:4577-4599`) → second effect type, the rider (`ME:4609`) → item (`ME:4639-4643`) → announce (`ME:4652-4658`) | per victim: HP packet, target HP to the caster; per area victim an own phase-3 packet (`ME:5401-5407`, `ME:1561-1574`); the cast-level phase-3 packet; a status tint to a victim with a damaging over-time slot (`ME:5814-5817`) | cooldown; over-time slots on the victims; buffs from the rider |

In KO a mage's projectile spell pays its MP when the projectile **arrives**, not at the release.

### 3.2 `ExecuteType3`, in the code's order (`ME:5253-5419`)

| # | Step | HDKO file:line |
|---|---|---|
| 1 | The type-3 row exists | `ME:5254-5257` |
| 2 | Collect the victims (3.3) | `ME:5294` |
| 3 | Area casts only: drop the caster, GMs, blinking or entry-protected players, other event rooms, units that are not attackable | `ME:5304-5328` |
| 4 | An area heal or heal over time always includes the caster, without a radius test | `ME:5334-5350` |
| 5 | Per victim, the amount: the row's `FirstDamage`; a damaging row of direct type 1 or 8 of a class skill runs the magic formula (section 6, M1) | `ME:5366-5371` |
| 6 | The PvP or PvE percent column | `ME:5379` |
| 7 | Fork on `Duration`: 0 → the direct switch; else the over-time path | `ME:5399-5400` |
| 8 | Area casts: one announce per victim that landed | `ME:5401-5407` |
| 9 | The cast-level answer: an area cast always announces, also with no victim | `ME:5414-5418` |

**Direct damage** (direct type 1, `ME:5437-5484`): one HP change through the shared magic path; a mage-armoured player reflects it (`ME:5480-5482`). **Over time** (`ME:5741-5819`): the first hit lands at once (`ME:5752`); if the target died, no slot (`ME:5753-5755`); the per-tick total is the row's `TimeDamage`, run through the magic formula once, at the cast, when it is damage and the element is not 4 (`ME:5775-5779`); `ticks = Duration / 2`, at least 1 (`ME:5790`); the slot is armed (3.5).

### 3.3 Area skills: how targets are collected (`ME:1441-1559`)

| Point | HDKO rule | HDKO file:line | Rise |
|---|---|---|---|
| Single cast | the one resolved unit | `ME:1452-1460` | `cast_mode` 1 |
| Which target types sweep | only the area types (party, party-all, area enemy, area friend, area all, self area, clan-all, enemy party, three self-centred ones); any other type matches nobody | `ME:1461-1491` | the mage and archer area rows are all `MORAL_AREA_ENEMY` (10): 56 mage skills, `Arrow Shower`, `Stunning Bolt`. Rise adds 35, 36, 37 (`magst` §2.1) |
| Centre | the client's ground point, already bounded by the gate (range + 24 m) | `ME:1514`, `ME:4206-4220` | `cast_mode` 2 point; R-PROTO-7 |
| Radius | the effect row's radius column, in metres | `ME:1511-1513` | `radius` in **centimetres** (`tables/magic_type_3.md:42`); mage rows 300 to 1200 |
| Radius 0 on an area row | the whole view range around the caster | `ME:1498-1514` | no mage area row has radius 0; **do not take** |
| Candidate filter | not dead (`ME:1532`); the relationship test of the target type per candidate (`ME:1542`), which also drops the caster of an enemy area | — | **take:** one router, used by the single gate and by the sweep |
| Maximum number of targets | **none.** Every candidate in the radius is hit | `ME:1530-1557` (no count) | Rise's rows have no such column (`tables/magic_type_3.md:36-44`); no cap is the guess |
| Friend or foe | by the target type, the nation and the zone's PvP rule (`ME:1638-1827`) | — | Task 24's `ZoneRules` |
| Rider radius | the type-4 row's own radius; if 0, the sibling type-3 row's (`ME:6126-6131`, `ME:480`); monsters are reached 3 m farther by a slow or stun (`K/Magic.h:438`) | — | Rise: both rows carry a radius, and they differ on 12 mage rows (4.5). The +3 m is `guessed (HDKO)` |

### 3.4 Element, resistance, staff

- **Element.** The row's attribute selects the target's resistance: 1 fire, 2 cold, 3 lightning, 4 magic, 5 disease, 6 poison (`ME:565-577`). Rise's `element` has the same numbers (`tables/magic_type_3.md:44`). The mitigation is `485 × amount / (resistance + 510)` (`ME:5921-5922`; `K/Magic.h:1408-1409`). The resistance is base plus buff add, times a percent debuff, plus a flat bonus (`ME:553-577`).
- **Caster side.** Mages scale by CHA (`ceil(amount × CHA / 102.5)`, `ME:5874-5879`); other classes fold attack and target defence in (`ME:5927-5934`). Gear and one buff add an elemental percent (`ME:5907-5917`).
- **Staff.** KO has no staff requirement for a spell. The staff changes the reach (+10 m instead of +9, `K/Magic.h:915`, `:929`) and the damage (staff terms that HDKO does not model, `ME:5832-5835`). Rise agrees on the first point by data: `item_group` 11 (staff) stands only on `Staff Strike` (type 1 alone, `Range` 4) and on the 24 staff strikes with a spell part (the `Breath`, `Wand` and `Baton` skills: type 1 first, type 3 second, `Range` 3); all 224 spells carry 9. What 9 means is open (`tables/magic.md:54`, question 3); it passes the weapon gate (plan Task 25).

### 3.5 Over-time slots (`Unit.h:799-814`, `:918-921`, `:1127-1175`)

| Field or rule | HDKO | Our tick form |
|---|---|---|
| Slot | `{skill, amount per tick, next tick time, ticks left, owner, element}` | the same, in the unit's effect state; changed only in apply |
| Arming | `per tick = total / ticks`; `next = now + 2 s` (`ME:5795-5804`; `K/MagicUnit.h:78-80`) | `Effect::ApplyDot { to, per_tick, ticks, every_ms, owner }` (plan Task 25) |
| Tick | when `now ≥ next`: apply, `next += 2 s`, `ticks −= 1`; erase at 0 | compute compares `next_tick_at` with the tick clock and emits the damage or heal; apply mutates |
| Ownership | the slot names its caster; the first damaging tick that empties the HP owns the kill (`Unit.h:1152-1154`) | `Effect::Damage` carries the owner; the kill credit follows D-4 |
| Resist per tick | none: the amount was scaled once (`impl:681-684`) | **take** |
| Number of slots | a growing list; 2369 has a fixed array (`impl:414`). The same skill cast twice arms two slots | open for Rise; one slot per skill and owner is our guess, one register line |
| End | an ended damaging slot clears the victim's tint (`Unit.h:1163-1170`); a cure removes slots; death clears them (`magst` §4.5) | Rise: `MagicType3DamageRemoveEvent(SkillId, Hepsi)` exists (`dump`); its carrier is open |
| Who is told | the tint goes to the victim only (`impl:442`) | s2c 0x25/0x01 is also self-only (4.7) |

### 3.6 Riders: slow, stun, blind

- **Chaining.** The rider is the second effect type, run after the cooldown stamp; its refusal is ignored (`ME:4606-4609`).
- **Per victim** (`ME:6036-6394`; `magst` §3.4): debuff blockers → the resist roll → remove the old entry of the same buff type → apply → announce that victim.
- **Resist roll** (`ME:5968-6034`; `K/Magic.h:1383-1386`): only when the victim is a player, the skill is hostile, and the buff type is a slow (6, 40) or a stun (47). `lands = rate > rand(0..10000) + resist_percent × 3`, with `resist_percent = min(resistance, 250) × 100 / 250`; cold resistance for type 40, lightning otherwise. A rate of 0 never lands. **A monster never rolls: every slow and stun lands on it.** A resisted victim gets no packet; MP, item and cooldown stay spent.
- **The rate** is KO's per-skill column `icelightrate`. Rise has no such column (`tables/magic.md:175`).
- **What the states do.** KO 2369's stun only changes the speed; HDKO also blocks casts (`magst` §4.6). Rise: slows are buff type 40 with `Speed` 30 to 65 and 10 to 20 s; stuns are buff type 47, 3 s, `Speed` 100; the blind of `Blinding` is buff type 20, 2 s.
- **KO's suppression rule** (2369 `:3459-3461`, quoted at `ME:5807-5810`): a lightning or ice damage spell on a player shows no over-time tint; it carries its stun or slow visuals instead. Rise's s2c 0x25 has exactly this split (4.7).

### 3.7 Type 8 for mages

HDKO's mage blink warps the caster to the client's ground point if the zone allows blinking (`ME:7306-7313`), bounded by the ground-point gate. **Rise has no mage blink.** The mage's type-8 rows are `Teleport` (bring a friendly player; warp type 12), `Escape` (to the chosen resurrection point; 1), `Recall` (the party to that point; 1) and `Swap` (swap places with a party member; 26, `Range` 100), `ram/MAGIC_TYPE8`; `tables/magic_type_8.md:74-79`. The dash `Fast as Lightning` (plain 110776) is type 18, action 5 (`tables/magic_type_18.md:80`). All but `Escape` need a party (Phase 6).

### 3.8 Fail paths

| Case | HDKO | HDKO file:line | Rise |
|---|---|---|---|
| Any gate at phase 1, 2 or 3 | fail, nothing charged | `ME:4293`, `:4304`, `:4433` | s2c 0x20 |
| Moved during the cast bar | fail (casting) at the landing opcode | `Upc:10510-10518` | s2c 0x20 (`CastAnchorToleranceCm`) |
| Too early | fail only if the skill has a cooldown, else silent | `ME:3385-3395` | logged, lands (D-11) |
| Ground point too far | fail | `ME:4214-4220` | s2c 0x20 `failed_type` 1 |
| Area cast with no victim | announced, all costs spent | `ME:5414-5418` | the landing record with the point; costs spent |
| Target died before the landing | the damage path does nothing | `Unit.cpp:357-369` | no-op |
| Rider resisted | no packet for that victim | `ME:6205-6207` | open; no record invented |
| First hit killed | no over-time slot | `ME:5753-5755` | the same |
| Magic immunity buff | damage 0 | `ME:5844-5846` | Rise buff types from 165 up: Task 28 |

## 4. Rise inventory: types 2 and 3

### 4.1 Counts per class line

`skill_page_id` = class × 10 + category (`tables/magic.md:98-104`); Lunaskar pages 10xx, Protean 20xx with the same counts unless noted.

| Family | Type 2 as first effect | Type 3 as first effect | Type 3 as second effect | Projectile (`FlyingEffect` ≠ 0) |
|---|---|---|---|---|
| Rogue | 80 (2 without a row: `Thunderbolt` 107566, 207566) | 14 | 16 (the arrow skills with a fire, poison or lightning part) | 80 type 2; 2 type 18; 2 with no effect type |
| Warrior | 2 (`Spectral Spear` 106572, 206572) | 12 | 6 | 2 |
| Mage | 0 | 224 (2 without a row: `Hatred` under plain 1, `Thunder Shock` 209703) | 24 (the staff strikes) | 54 |
| Priest | 0 | 124 (94 restore, 30 damage or MP burn) | 0 | 0 |
| Monster and event (plain 300000 to 399999) | 0 | 154 | 0 | 49 |
| Items and other | 0 | 82 | 0 | 4 |
| **Total** | **82** skills, **86** rows | **610** | **46** | type 2: 82; type 3: 107 |

Type-2 rows per Lunaskar page (43 rows per nation): 1020 first job 2; 1070 2; 1075 Archer tree 13; 1080 2; 1085 Archer tree of the master class 22; 1086 `Shuriken` 1; 1065 `Spectral Spear` 1. Six rows belong to skills that name only type 3 (`Arrow Shower` ×4, `Stunning Bolt` ×2; `tables/magic_type_2.md:64`).

Mage type-3 skills per nation (124): category 0 (pages 1030, 1090, 1100) 12; Fire (5) 38; Ice (6) 36; Lightning (7) 38.

### 4.2 Columns used

| Table | Column (`content` name) | Values on the class rows | Unit, status |
|---|---|---|---|
| `magic` | `cast_time` | arrows: 13 (62 skills), 10 (16), 15 (4); mage: 15 (158), 10 (48), 13 (12), 11 (6), 0 (24 staff strikes) | unresolved (`tables/magic.md:56`, `:212`); D-11 |
| `magic` | `cooldown_seconds` | arrows: 0 (50), 3.2 to 80 (32); mage: 0 to 30; 180 on `Blinding` | seconds, verified |
| `magic` | `cast_range` | arrows: 0 (70), 10 (8), 30 (4); mage: 25 (102), 35 (38), 33, 30, 28, 10, 5 (32), 3 | metres; 0 = self or weapon (`tables/magic.md:61`) |
| `magic` | `item_group` | arrows: 7 bow (78), 9 (4); mage: 9 (224), 11 staff (24) | guessed (`tables/magic.md:54`) |
| `magic` | `required_item_id` | 391010000 `Arrow` (76), 370007000 `Shuriken` (2), 370008000 `Spear` (2), 0 (2); mage: 0 | verified |
| `magic` | `target_type` | arrows: 7 enemy (82); mage: 7 (192), 10 area enemy (56) | `SkillMoral`, verified |
| `magic` | `flying_effect` | section 4.6 | verified |
| `magic` | `success_rate` | arrows: 5 to 100; mage: fire 25 to 30 (56 of 75), ice mostly 2 to 15, lightning mostly 3 to 15 | meaning open (finding 7) |
| `magic_type_2` | `hit_type` | 0 (46 rows), 2 (38), 4 (2) | guessed (`tables/magic_type_2.md:37`) |
| `magic_type_2` | `hit_rate` | 100 (72), 99 (6), 80 (8) | guessed |
| `magic_type_2` | `additional_damage` | 110 to 1300 | guessed; a percentage by 4 texts (`:39`, `:78`) |
| `magic_type_2` | `additional_range` | 100 (86) | guessed |
| `magic_type_2` | `required_arrow_count` | 1 (74), 3 (4), 5 (4), 0 (4) | verified |
| `magic_type_2` | `additional_damage_against_<class>` | the four columns of the existing classes equal `additional_damage` except on 17 rows (4.3) | guessed |
| `magic_type_3` | `direct_type` | mage: 1 (236), 8 (10); rogue: 1, 9, 26, 113, 201 | verified per value (`tables/magic_type_3.md:74-94`) |
| `magic_type_3` | `first_damage`, `damage_over_time` | mage: 181 direct only, 18 over time only, 47 both | verified; the over-time value is the total |
| `magic_type_3` | `duration_seconds` | mage: 0 (179), 20 (51), 10 (12), 2 (4) | seconds, verified |
| `magic_type_3` | `radius` | mage area rows: 300, 500, 650, 700, 850, 900, 1000, 1200 (24) | centimetres (`:42`) |
| `magic_type_3` | `element` | mage: fire 83, ice 82, lightning 81 | guessed (`:44`) |
| `magic_type_4` | `buff_type`, `duration_seconds`, `movement_speed_percent`, `radius` | mage riders: 40 (62), 47 (63), 20 (2) | `tables/magic_type_4.md:39-40`, `:120-128` |

### 4.3 Special rows

| Skill (plain) | What is special | Source |
|---|---|---|
| `Tripple Shot` (107515, 108515), `Penta Shot` (107555, 108555) | the only multi-arrow skills: 3 and 5 arrows, `Range` 10, target type 7 (one enemy), cooldown 0, projectile velocity 3500 | `ram/MAGIC`, `ram/MAGIC_TYPE2`, `fly` |
| The same four | second-job rows: `additional_damage` 250 and 500 against 100 in every class column; master rows 110 and 120 in all columns. Whether a value is per arrow or per volley is open | `tables/magic_type_2.md:79` |
| `Arrow Shower` (107530, 108530), `Stunning Bolt` (108568) | type 3 only, direct type 26 ("placed or falling effect"), area enemy, radius 300, 650 and 750, `Range` 30, cooldown 90 and 120 s, no projectile; each owns an unnamed type-2 row with one arrow. `Stunning Bolt` owns a type-4 stun row (3 s, radius 500) | `tables/magic_type_3.md:86`; `ram/` |
| `Fire Shot`, `Toxic Touch`, `Fire Burst`, `Thunderbolt`, `Explosive Bolt` | type 2 with a type-3 second effect: fire or poison damage, partly over 10 or 20 s; `Explosive Bolt` has `hit_type` 4 and a type-3 row of direct type 201 with radius 500, element lightning | `ram/`; `tables/magic_type_3.md:94` |
| `Frost Arrow`, `Critical Bolt`, `Spectral Spear` | type 2 with a named type-4 rider: slow (type 40, 10 or 5 s, speed 65) or blind (type 20, 2 s) | `ram/MAGIC_TYPE4` |
| `Thunderbolt` (108566) | the text promises a 2 s stun; the skill has no type-4 row, only a type-3 lightning row of −100 | `ram/` |
| `Fatal Arrow` (108573) and its twin (108574) | trigger: six hits within 15 s, at least 2 s apart, cast 108574, a type-2 skill with no `UseItem` and no MP | `ram/MAGIC_TRIGGER`; `tables/magic_trigger.md` |
| `Fire Burst` (108545) | trigger: two hits reset the opponent's charges (execution type 100) | `ram/MAGIC_TRIGGER` |
| `Shuriken` (108656), `Spectral Spear` (106572) | thrown: no bow, own item, `Range` 30, projectile life 6 s | `ram/`, `fly` |
| `Fire Surge` (109557) | `flying_effect` 193 has no row in the projectile table; the master version (110557) has no projectile | `tables/magic_flying_effect.md:58` |
| `Stormbringer` (109760) | `damage_over_time` −700 with duration 0: no slot can be armed | `ram/MAGIC_TYPE3` |
| `Freezing Breath` | duration 2 with no over-time amount | `ram/MAGIC_TYPE3` |
| Rider radius differs from the damage radius | `Glacial Blow` 650 and 700; `Ice Spray`, `Lightning Spray` 1200 and 1000; `Static Cloud` 1200 and 850; `Ice Spike` 0 and 5 | `ram/MAGIC_TYPE3`, `ram/MAGIC_TYPE4` |
| Lightning and ice spells without a rider | `Thunder Strike`, `Static Blast`; `Frozen Kiss`, `Frost Wave`, `Venom` | `ram/` |
| `Arrow` 391010000 (kind 120, stackable); `Quiver of Eternity` 391010101 | the ammunition; the quiver's text: carry at least 5 arrows, they become "eternal" | `ram/ITEMBASE`, `ram/ITEMEXT_22` |
| Bows (kind 70, 43 base rows) and crossbows (71, 8) | item `Range` 320, 340, 350, 360, 380, 400, 420; `Delay` 150. Staves (110): `Range` 10, `Delay` 200 | `ram/ITEMEXT_*`; `tables/item.md:48-49` |

### 4.4 Archer rows: Rise against KO

| Subject | KO / HDKO | HDKO file:line | Rise | Rise source |
|---|---|---|---|---|
| Hit types | 0 relative, 1 penetration (raw attack, no defence), 2 flat | `K/Magic.h:1283-1291`; `CM:163-171` | 0, 2 and 4; **no 1**. 2 = the "accurate" and critical shots; 4 = `Explosive Bolt` | `tables/magic_type_2.md:37` |
| Arrow shower | type 2 with 5 arrows, fanned by the client | `ME:4321-4322` | type 3, direct type 26, a ground area with a cooldown | 4.3 |
| Multi-arrow range | the bow's reach | `ME:5063-5064` | `Range` 10 on the four rows | `ram/MAGIC` |
| Reach of a single arrow | bow range × `AddRange` %; gate reach 55 m | `ME:5060-5102`; `K/Magic.h:943` | `Range` 0, `AddRange` 100, bow `Range` 320 to 420 (unit open; decimetres would give 32 to 42 m, a guess) | `tables/item.md:49`, `:254` |
| Cooldown of arrow skills | 0 on the live multi-arrow rows; throttled per type instead | `ME:4537-4541`, `ME:5068-5070` | 0 on 50 skills, 3.2 to 80 s on 32 | `ram/MAGIC` |
| Thrown weapons | four ids, range doubled, no bow | `ME:5046-5062`; `K/Magic.h:1918` | by columns | 4.3 |
| Damage columns | one percent plus a PvP and a PvE percent | `impl:139-143` | one percent plus five per-class columns; the PvP and PvE percents exist only as operator settings | `tables/magic_type_2.md:42-46`; `tables/magic.md:179-180` |
| Arrow item | 391010000; infinity item 800606000 | `K/Magic.h:947`, `:960` | 391010000; `Quiver of Eternity` with its own rule | 4.3 |
| Weapon kinds | bow 70, crossbow 71 | `hdko-doc/AttackValidation.md:50` | the same numbers | `ram/ITEMBASE` |
| Cast time | 15 on KO's `Arrow Shower` (tenths of a second); judged by an absolute window, not by the column | `K/Magic.h:2391-2395` | 13, 10, 15; unit open | `tables/magic.md:56` |
| Second effect | — | — | 16 skills chain type 3, 6 chain type 4 | 4.3 |

### 4.5 Mage rows: Rise against KO

| Subject | KO / HDKO | HDKO file:line | Rise | Rise source |
|---|---|---|---|---|
| Status chance | per-skill column `icelightrate`, out of 10000 | `ME:591-596`; `impl:126` | no column; `SuccessRate` is a weak candidate | finding 7 |
| Stun rows | the second effect names type 4 | `ME:4609` | 63 mage stun rows are **not named** (`Type2` 0); 62 slows and 2 blinds are named | `tables/magic.md:144`; 4.2 |
| Fire | not read in this study | — | no rider row; `SuccessRate` 25 to 30 all the same | `ram/` |
| Radius | metres | `ME:1511-1513` | centimetres | `tables/magic_type_3.md:42` |
| Projectile spells | pay at arrival (phase 3) | `ME:4326`, `ME:4467` | 54 spells, all `CastTime` 15, single enemy, `Range` 25 to 35; the client sends no arrival request by the static pass | finding 1; 4.6 |
| Area spells | any type 3 with a flying effect takes the flying phase | `impl:67` | 56 spells, none with a projectile; landed as s2c 0x19 phase 3 with the point (3 captured pairs) | `magst` finding 1 |
| Staff | reach bonus by id list; damage terms | `K/Magic.h:929` | no requirement on spells; staff strikes are type 1 + type 3 with `item_group` 11 | 3.4 |
| Blink | type 8, warp 26 | `ME:7306-7313` | none; 26 = swap | 3.7 |
| Direct types | 1, 8 and many more | `impl:394-410` | mage: 1 and 8 only | 4.2 |
| Over-time step | 2 s | `K/MagicUnit.h:78` | most texts say 2 s; durations 10 and 20 s | `tables/magic_type_3.md:100` |
| Short-range spells | — | — | 32 spells with `Range` 5 and `CastTime` 10, most with cooldown 0.3 (`Ice Shock`, `Thunder Shock`, `Pyromancer` and their kind) | `ram/MAGIC` |
| Reflect armours | buff type 25 | `hdko-doc/PvpCombatMechanics.md:35-48` | buff type 25, 120 s (`Reflecting Blaze`, `Glacial Reflection`, `Reflection of Lightning`); Rise text for 25: "reflects physical damage" | `tables/magic_type_4.md:122` |

### 4.6 Projectile data

`content.magic_flying_effect` (`tables/magic_flying_effect.md:39-43`; rows from `fly`). The client SDK also has `FlyVFXInfoServerDT {Velocity, Life}`, named as the server-side form of this table (`:22`).

| Users | `velocity_x` | `life` | Flight time at the usual distance (if the unit is cm/s, a guess) |
|---|---|---|---|
| Single arrows (19 effects, 70 skills) | 5555 | 20 | 36 m: 0.65 s |
| `Tripple Shot`, `Penta Shot` | 3500 | 20 | 10 m: 0.29 s |
| `Shuriken`, `Spectral Spear` | 3600 | 6 | 30 m: 0.83 s |
| `Fire Ball`, `Fire Bolt`, `Fire Wave`, `Burning Ray`, `Freezing Ray` | 3300 | 20 | 35 m: 1.06 s |
| Ice spells (`Ice Ball`, `Ice Bolt`, `Glacial Wave`, `Ice Surge`) | 2400 | 20 | 35 m: 1.46 s |
| Lightning spells (`Thunder Wave`, `Thunder Crush`, `Vampiric Shock`, `Lightning Surge`) | 2600 | 20 | 35 m: 1.35 s |
| `Seal of Magic` | 2500 | 20 | 25 m: 1.00 s |

`fly_sleep` is 0 on every effect a class skill uses.

### 4.7 The Rise records, with their open points

| Record | Known | Source | Open |
|---|---|---|---|
| c2s 0x19 | phase byte (1, 3), `cast_mode`, skill, target or point; client function `ServerPlayerMagicAttack(SkillId, Target, Location, PartID, TargetId, OpCode)` | `blk3:69`; `dump` | static send path (peer residual) |
| s2c 0x19 | phase byte, caster, skill, a position, optional secondary target; server sender `SendPlayerOwnerMagicFx(…, OpCode)`; client event `OnSkillOwnerFx(…, OpCode)` | `tcp.md:967-984`; `dump` | catalog names (Task 16) |
| c2s 0x21, s2c 0x21 | finding 1; client function `ServerPlayerMagicAttackArrow(SkillId, pTarget)`; server sender `SendPlayerMagicArrowMultiCast(Player, pTarget, SkillNo)`; client event `OnArrowMagic(SkillNo, magicTable, pTarget)` | `blk3:79-95`; `tcp.md:1017-1056`; `dump` | never captured; multiplicity (section 5) |
| s2c 0x20 | result and refusal; `is_success` 0 makes the client call `FUN_1456A9560(SkillNo)` first | `tcp.md:1013` | `FUN_1456A9560` has two readings in this repository: "skill cooldown and lock release" (`tcp.md:1013`) and "the local arrow-fan and MP step" (`blk3:85`). The same function is called at the start of the 0x21 sender (`tcp.md:1056`). Section 10, A-4 |
| s2c 0x25/0x01 | `[0x25][01][i32 skill]`: the local player; `MagicType3DamageEvent(SkillId, Stun = false, TimeDamage = true)` | `blk3:119`; `tcp.md:1097-1105`; `dump` | never captured; whether a heal over time also sends it |
| s2c 0x25/0x02, 0x03 | `[0x25][sub][u64 actor][u8 realm][i32 skill]`: stun; stun with over-time damage | `blk3:119` | never captured. There is **no** form "another actor, over-time damage without a stun": observers are not told of a plain over-time effect, as in KO (3.5) |
| s2c 0x23 | type-4 buff with remaining ms, speed and a `stun` byte | `off3:221-230` | the `stun` byte is 1 in 317 of 317 frames, none a stun |
| s2c 0x16 | `[0x16][u64 actor][u8 type][u32 value]`; c2s 0x16 `SendRemoveSkillLock(SkillId)` | `tcp.md:904-921` | role in the cast flow (`magst` H-8) |
| Freeze | `SetFrezePlayer(isFreze, colldown, SkillId)`: single slot, 1 to 5 s; `OnSkillStun(SkillId, Vaule)` | `blk3:132-134`; `dump` | which record raises it for a type-3 stun |
| HP | s2c 0x15/0x02, 0x07, 0x84; `MagicType3DotNpc(pTarget, SetHp)` | `blk3:116`; `dump` | a monster's HP between hits (plan S8) |
| Ammunition | `UpdateInventoryNativeRobItemClinet(slot, Amount, IsRemove)` | `dump` | carrier of a consumed stack (Task 19) |

## 5. Projectile wire hypothesis for Rise

### 5.1 Step table

"Fact (static)" rests on the peer's decompile (`blk3:79-95`); it was never captured, so the catalog status stays `guessed` until a capture. "Hypothesis" is this study's mapping of HDKO's phase onto the Rise record; each names the client-code fact that confirms or refutes it.

| # | Step | HDKO phase | Rise record | Status | Confirms or refutes |
|---|---|---|---|---|---|
| P1 | The cast opens: all gates, nothing charged | 1 CASTING | c2s 0x19 phase 1 → s2c 0x19 phase 1 to the caster and observers | fact (captured for non-projectile casts; static for the order) | — |
| P2 | The release | 2 FLYING | c2s 0x21/0x01 (target) or 0x21/0x02 (no target), one per cast bar | fact (static) for the record and its moment | — |
| P3 | A projectile cast sends **no** c2s 0x19 phase 3 when its cast bar ends | (KO sends phase 2 here too) | — | hypothesis | the client's cast-bar end handler: one branch on the magic row (`FlyingEffect` ≠ 0, or `Type1` = 2) that calls the 0x21 sender **instead of** `ServerPlayerMagicAttack` with `OpCode` 3. Refuted if both are sent |
| P4 | Which skills take the 0x21 path: every skill with a `flying_effect` (82 type-2 and 54 mage type-3 class skills), not only arrows | 2 FLYING is for "type 2, or type 3 with a flying effect" (`impl:67`) | c2s 0x21 | hypothesis | the same branch condition. `CreateFlySpell(Target, SkillId, SkillMagicTablo, BowAtack, Location)` and `FlySpellOlustur(…, NotFlyConsume)` on `ModularPlayerCharacter_C` (`dump`) take any magic row, which supports it. Refuted if the branch tests `Type1 == 2` |
| P5 | The release is the charging and gating point: cast-time and anchor checks, range to the target, MP, all arrows, the cooldown | 2 FLYING (archery pays here); KO mages pay at phase 3 | on c2s 0x21: own MP (s2c 0x08/0x01 as in the captured casts), the ammunition change, then s2c 0x21 | hypothesis | the body of `MMO_Native_Player::FlySkillConsume(pSkill)` (0x145520610) and its callers: what it removes and when. The handler of s2c 0x21 runs "notifies the server component" on the caster's client (`blk3:87`): which function that is |
| P6 | Observers and the caster get one s2c 0x21 per release; the client spawns the projectile, or N of them from `NeedArrow`, by itself | 2 FLYING rebroadcast | s2c 0x21 | fact (static) for the record; hypothesis for "one per release, N visuals" | in `MMO_Native_Player_ApplyMagicAttackArrow` (0x1457aade0): the number of calls of the spawn function per message and whether it reads `MAGIC_TYPE2.NeedArrow`. `FlySkillProjectile` holds `ArrowIndex` and the type-2 row (`dump`), which supports N visuals per message |
| P7 | **The landing is decided by the server:** it keeps a flight per paid arrow and resolves each at its arrival time | 3 EFFECTING, without a client packet | none from the client | hypothesis (reading S of 5.2) | `FlySkillProjectile::OnSphereBeginOverlap` (0x145554FC0) and the Blueprint's `FlyActorOverEvent`: on the owning client they must not reach the 0x19 sender. Confirmed if the `MagicPacket` call sits behind the dedicated-server test of `bparrow`, or if `MagicPacket` (0x1455E3CA0) is not a sender at all. Refuted if the owning client's overlap calls `ServerPlayerMagicAttack` with `OpCode` 3 |
| P8 | The arrival time is distance ÷ `velocity_x` of the skill's projectile row, never longer than `life` | KO has a flat 2.5 s ledger life | — | hypothesis | the server-side table `FlyVFXInfoServerDT {Velocity, Life}` exists for this purpose (`tables/magic_flying_effect.md:22`). Observation: the time between c2s 0x21 and the HP record at two distances |
| P9 | Hit and miss per arrow at arrival; a miss sends nothing | 3 EFFECTING step 9 | the hit's records | fact (static) for "a miss has no record"; hypothesis for the roll | `GetHitRate` (0x14552A530), `ExecType2Skill` (0x14551EA00) |
| P10 | The records of a landed arrow: the HP record of the target; riders as s2c 0x23 (named type 4) or s2c 0x25/0x02, 0x03 (a type-3 stun); the weapon wear | 3 EFFECTING sends | s2c 0x15/0x02 and the observer HP record; 0x23; 0x25; 0x34 | hypothesis | no static source; the closing capture (5.3) |
| P11 | Whether a landing also sends s2c 0x19 phase 3 | per-landing announce | s2c 0x19 phase 3 or nothing | open | `SendPlayerOwnerMagicFx` callers on the server side of `ExecType2Skill`; the capture |
| P12 | The result s2c 0x20 of a projectile cast follows the release | — | s2c 0x20 after s2c 0x21 | hypothesis | the 0x21 sender calls `FUN_1456A9560` itself (`tcp.md:1056`); if that is the lock release, the client does not wait for a 0x20 after the release. The capture gives the position of the 0x20 |
| P13 | A release without a target (0x21/0x02) costs the arrows and hits nothing | — | s2c 0x21 with `has_target` 0 | hypothesis | our server has no collision world (K18); the official one may let the projectile hit what it meets |

### 5.2 The open point: an effecting step per arrow

HDKO's multi-arrow handling exists because the KO client reports each connecting arrow (2.3). The static pass shows the Rise release carries no arrow count and no impact, and cannot show how many messages a volley produces. Three readings; the example is one `Tripple Shot` (plain 107515: 3 arrows, `Range` 10, one enemy target) on a monster that survives.

| Reading | Idea | c2s | s2c to all | Arrows paid | Damage |
|---|---|---|---|---|---|
| **S, server flight** (this study's hypothesis) | the release buys N flights; the server resolves all N against the release's target at the arrival time; the client fans N visuals from the row | 0x19 phase 1 ×1; 0x21/0x01 ×1 | 0x19 phase 1 ×1; 0x21 ×1 | 3, once, at the release | up to 3 hit rolls at one moment; S1: one HP record per landed arrow; S2: one summed record |
| **K, KO landing** | the release buys N ledger records; each client projectile that reaches a hostile actor sends an effecting request for that actor | 0x19 phase 1 ×1; 0x21/0x01 ×1; **0x19 phase 3 ×0 to 3**, each naming its own victim | 0x19 phase 1 ×1; 0x21 ×1; 0x19 phase 3 per accepted landing | 3, once, at the release | one roll per request; arrows may hit different actors; a fourth request finds no record |
| **M, one release per arrow** | the client sends the release once per spawned arrow | 0x19 phase 1 ×1; **0x21/0x01 ×3** | 0x19 phase 1 ×1; **0x21 ×3** | 1 per release, or 3 at the first | one roll per release |

What speaks for S: the release has no arrow index and no impact; the miss has no record; a server-side velocity table exists; the projectile Blueprint contains a dedicated-server test and a call of a damage function; Rise's two multi-arrow skills name a single enemy and a 10 m range. What speaks for K: the projectile graph contains a `MagicPacket` call (finding 4), which is KO's shape if it stands in the overlap path of the owning client. Reading K and reading S are the same server logic with a different trigger: under K the client's request consumes the paid arrow, under S the tick does. So the unit's state is designed once (5.5).

### 5.3 What decides

**Static (peer, cheapest first):**

1. Callers of the 0x21 sender `FMMOClinetSocket_Send0x21_MagicAttackArrow` (0x14566AFC0; UFunction `ServerPlayerMagicAttackArrow`, `natmap` 0x145563BB0): one call per cast, or a call inside a loop over `NeedArrow` or per spawned projectile. A loop is reading M.
2. `SqlLiteBlueprintFunctionLibrary::MagicPacket` (0x1455E3CA0): whether it ends in the 0x19 socket sender (a client request) or in `ExecuteSkill` and the `ExecType` functions (server logic), and what it does for the phase values 2 and 3.
3. `FlySkillProjectile::OnSphereBeginOverlap` (0x145554FC0) and `OnSphereHit` (0x145555220): what they call for a hostile, living target on the owning client. A call that reaches `ServerPlayerMagicAttack` with `OpCode` 3 is reading K. Only `InitImpact` and a destroy is reading S.
4. `BP_ProjectileArrow1_C.FlyActorOverEvent(Target, IsHit)`: the byte literal passed to `MagicPacket`, and its side of the `IsDedicatedServer` branch.
5. In the s2c 0x21 handler: the number of projectiles spawned per message.

**Capture (only if the static pass leaves it open; K140 U-4):** a Rogue casts `Tripple Shot` five times and one single-arrow skill ten times (five from about 5 m, five from about 30 m) on a monster that survives. Count per cast: c2s 0x21, c2s 0x19 phase 3, s2c 0x21, s2c 0x19 phase 3, HP records, the arrow stack before and after, the place of the s2c 0x20. Measure c2s 0x21 → first HP record at both distances: a delay that grows with the distance (about 0.09 s and 0.54 s at 5555 per second) is the server flight of P8. One Mage cast of `Fire Ball` at 35 m (about 1.06 s) repeats it for type 3 and shows whether the mage path uses 0x21 (P4).

| Observation | S | K | M |
|---|---|---|---|
| c2s 0x21 per `Tripple Shot` | 1 | 1 | 3 |
| c2s 0x19 phase 3 after the release | 0 | up to 3 | 0 |
| s2c 0x21 per cast | 1 | 1 | 3 |
| Delay from release to damage grows with distance | yes | yes (the client's flight) | yes |
| Damage arrives with no client packet before it | yes | no | yes |

### 5.4 What stays R-PROTO-1

The landing records of a projectile (P10, P11), the place of the 0x20 (P12), and the multiplicity. The release request, the release gates and the s2c 0x21 broadcast are resolved statically, with named fields and no unknown one; whether a task may write them before a capture is the controller's decision (the catalog status is `guessed`, never captured).

### 5.5 State for our tick, common to S and K

- `OpenCast` as in the plan (D-11). The release request is judged against it like a landing: same skill, cast time (lenient), anchor.
- A third validation stage: `CastStage::Release`. It runs the chain of `magst` §2.2 with the landing rules, then charges MP and ammunition, stamps the cooldown, and creates the flights. It clears `OpenCast`.
- `Flight { magic, target, released_at, arrives_at, expires_at }`, one per paid arrow, in the caster's combat state, changed only in apply. `arrives_at = released_at + distance / velocity`; `expires_at = released_at + life` (both from `content.magic_flying_effect`). A skill whose projectile has no row is treated as having no projectile data (`tables/magic_flying_effect.md:58`): its flight time is zero, so it resolves in the tick of its release; one register line.
- Reading S: the compute pass over units with flights resolves each flight when the tick clock reaches `arrives_at`: target alive, attackable and not protected (else nothing), bow still equipped, distance within the reach times a slack, hit roll, damage → `Effect::Damage` and the rider effects. Reading K: a phase-3 request for the skill consumes one unexpired flight and runs the same resolution; a request without a flight deals nothing. Either way an expired flight is dropped in the expiry pass, and a unit without flights costs nothing.
- A release floor `next_release_at` (a deadline compared at the release) replaces HDKO's stamped floor.
- No timer object, no callback: every item above is a deadline field compared in compute (R-ARCH-1/2).

## 6. Formulas as starting points

Every row is `guessed (HDKO)`. Constants become `content.mechanic_setting` keys with a register line. "Needs" says what must be observed; the Priest column says whether the observation character can produce it.

| # | Formula | HDKO file:line | Rise inputs | Needs | Priest? |
|---|---|---|---|---|---|
| A1 | Arrow damage: `hitB = attack × 200 / (defence + 240)`; `t = trunc(hitB × AddDamage / 100)`; `t = trunc(t × 1.8)`; `damage = trunc(t × 0.6 + rand(0 .. t / 10) + 0.99)`. KO's penetration form (raw attack) has no Rise row | `CM:163-177`; `K/Magic.h:1279` | attack by `magst` F1 with DEX and the bow factor of `content.class_coefficient`; `additional_damage`, or the class column against a player | hit values of a single-arrow skill on a surviving monster, at two `additional_damage` values. The texts do not fit the column (`Long Shot` "150%" = 248; `Bloodwind` "320%" = 275; `tables/magic_type_2.md:78`), so the 1.8 and 0.6 are doubtful | no: bow skills need `item_group` 7 and a Rogue page. A Rogue from level 1 (`Quick Shot`), or the decompile of `ExecType2Skill` and `GetDamagePlayerAtackDamege` |
| A2 | Arrow hit roll: `hit_type` 0: `(hit ÷ evade) × HitRate / 100` through the nine bands; `hit_type` 2: `HitRate > rand(0..100)`, so 100 misses 1 time in 101, 99 two, 80 twenty-one | `CM:60-84`, `:187-194`; bands `CM:32-42` | `hit_rate` 100, 99, 80; `hit_type` 4 has no KO meaning | miss counts of a type-0 and a type-2 skill on one monster | no. A Rogue, or the decompile of `GetHitRate` |
| A3 | Reach: `AddRange % × bow range`; gate reach 55 m; hard cap about 49 m | `ME:5060-5110`; `K/Magic.h:943`, `:1243` | bow `Range` 320 to 420, `AddRange` 100 | the largest distance at which the client fires and the server lands | no. A Rogue; or `isInAttackRange`, `CheckValidDistanceSkill` (client, `dump`) |
| A4 | Timings: release 312 to 1300 ms after the open; 250 ms floor after a landed arrow; paid arrow valid 2.5 s | `K/Magic.h:2394-2395`, `:1229`; `K/MagicUnit.h:96` | `cast_time` 13, 10, 15; velocity and life of 4.6 | the times between c2s 0x19 phase 1, c2s 0x21 and the damage | no. A Rogue |
| A5 | Bow wear per landed arrow; arrows consumed at the release | `ME:5152`, `ME:4344` | weapon durability; `Arrow` stack | s2c 0x34 and the stack change per cast | no |
| M1 | Magic damage: `total = first_damage`; mage: `ceil(total × CHA / 102.5)`; `× magic power / 100`; elemental percent; `485 × total / (resistance + 510)`; non-mage: `(attack × 40 / (defence + 240)) × (damage / 80)` (`impl:641-646`); spread `rand(0 .. d / 2) × 0.1 + d × 0.85 − magic power`; against a player `÷ 3`; cap 32000 | `ME:5821-5966`; `K/Magic.h:1407-1412`, `:1437` | `first_damage`, `element`, CHA, the six resistances of `npc_stat` and of items (`FireR` … `CurseR`), buff type 8 and 10 rows | hit values of one spell on a monster with a known resistance | **partly.** The Priest line owns magic damage spells: `Holy Shock I`, `II`, `III` (plain 112003, 112008, 112018; element 4; page 1120, a free category). They give the non-mage branch with the magic resistance. The mage's CHA branch, the elements 1 to 3 and the staff need a Mage, or the decompile of `GetMagicDamage` (whose Rise parameters already differ from 2369's, finding 3) |
| M2 | Resistance: `(base + buff add) × percent / 100 + bonus × percent / 100` per element | `ME:553-577` | as M1 | as M1 | as M1 |
| M3 | Over time: step 2 s; `ticks = duration / 2`; `per tick = total / ticks`; a damaging total with an element other than 4 is scaled by M1 once, at the cast; no roll per tick. Example: `Burnout` −280 over 20 s = −28 every 2 s | `ME:5741-5804`; `K/MagicUnit.h:78-80`; `impl:660-684` | `damage_over_time` (the total), `duration_seconds` 10 or 20 | the HP records and s2c 0x25 of one over-time effect | **yes, for the step and the split:** `Holy Shock III` (−10 over 10 s, element 4, so unscaled in KO) on a monster, and a heal over time on the Priest itself (`Vigor`, `Remedy`: 20 s). It would be the first captured s2c 0x25. The scaling of a fire, ice or lightning total needs a Mage |
| M4 | Rider chance on a player: `rate > rand(0..10000) + min(resistance, 250) × 100 / 250 × 3`; cold resistance for a slow, lightning for a stun; a monster never resists | `ME:5968-6034`; `K/Magic.h:1383-1386` | no rate column in Rise | how often a 3 s stun lands on a monster with one lightning spell (`Lightning Shock` 109009, `tables/magic.md:213`) | no. A Mage; or the decompile of `ExecType3Buff` and `ExecType4Buff`, which shows the column that is rolled |
| M5 | Area: every valid candidate inside the radius around the bounded point; no cap; the full amount to each | `ME:1441-1559` | `radius` in centimetres | the victims of one area spell on a group of monsters | no. A Mage (`Fire Blow`, level 32) |
| M6 | A projectile spell pays its MP at arrival | `ME:4326`, `ME:4467` | Rise: at the release (P5), a hypothesis against KO | the MP record's place between c2s 0x21 and the damage | no. A Mage |

The approved protocol has one Priest and no step for `Holy Shock` (`proto3` §4.4, §10). An extra step of ten `Holy Shock II` casts and five `Holy Shock III` casts on the Beast, and three casts of a heal over time below full HP, would settle M3's step and split and half of M1. Adding it is the controller's and the user's decision (section 10, A-3).

## 7. Translation: HDKO construct → our tick

| HDKO construct | What it does there | Our form |
|---|---|---|
| The client's phase-2 packet handled on the caster's thread; MP and arrows removed at once | release | an inbound command; compute validates with `CastStage::Release` and emits `Effect::SpendMp`, the ammunition `Consume` (D-1; Task 19's `consume::ammo`), `Effect::StartCooldown`, `Effect::ReleaseProjectile { flights }`; apply mutates and writes s2c 0x21 |
| `flyingArrows_` with a 2.5 s age test at each landing packet | bounds the landings | `Flight` records with `arrives_at` and `expires_at`, compared in compute (5.5) |
| `archeryReleaseFloorMs_` stamped after a landed hit | rate floor | `next_release_at`, compared at the release |
| `landedArrows_` and the 500 ms suppression | against replayed landings | not built under reading S; under reading K the flight's consumption already bounds it |
| Cast stamps with `checked` and `fly_failed` latches | join phases 2 and 3 | `OpenCast`; under reading S the release ends the cast, so no latch is needed |
| Per-victim loop that calls the victim's methods | immediate mutation | effect rows return `Vec<Effect>` per victim; the damage apply arm detects the kill (plan Task 24) |
| Area pool from the map under a lock | victims | the interest grid query around the bounded point inside compute, on the read-only view |
| Over-time slot with `nextTickMs` | ticks in the unit's effect pass | 3.5 |
| Buff with `endMs`; freeze by a buff type | expiry | Task 28's `BuffSet` and the single freeze slot with `until` |
| Server-wide random generator | rolls | the instance's injected generator, passed to every roll (R-ARCH-8) |
| Skill id lists (thrown knives, staff skills, sure stuns, drains) | KO content rules | none; Rise states these in columns (4.3) |

## 8. Per-task checklist

### Task 25: cast flow, types 2 and 3

Read first: `ME:4301-4368` (release), `ME:5036-5156` (type 2), `ME:3324-3461` (cast time per phase), `ME:1441-1559` (area), `ME:5253-5419`, `ME:5741-5819` (type 3), `Upc:10199-10222`; `impl:59-91`, `:377-449`, `:660-684`; `hdko-doc/MagicEngine.md:66-101`.

- [ ] Add the stage `Release` to the one validation function; it shares the landing gates and is the only stage that charges a projectile cast.
- [ ] Archery gate deviations: MP presence at the open and at the release; ammunition presence and removal at the release only; the bow at the cast gate and again at the resolution; `Range` 0 means the weapon decides.
- [ ] Pay once: MP, `required_arrow_count` arrows (1 when the column is 0 and the item is not the arrow: the thrown weapon), the cooldown at the release.
- [ ] `Flight` records as in 5.5; expiry by deadline; a projectile without a row has a zero flight time.
- [ ] Resolution per arrow: target alive, attackable, not protected; reach; hit roll; damage; zero is a complete no-op; a corpse takes nothing and repeats no reward.
- [ ] A miss writes no record (`blk3:89`).
- [ ] The second effect of an arrow skill (type 3 on 16, type 4 on 6) runs per landed arrow, after the damage.
- [ ] Type 3: per-victim amount; fork on `duration_seconds`; the first hit before the slot; no slot on a dead target; the over-time total scaled once.
- [ ] Area: the point bounded before any charge; candidates from the grid; the relationship router per candidate; each valid target once; no cap; an area cast with no victim still costs and still lands its record.
- [ ] Riders: the type-4 row by `magic_id` whether named or not; one roll per victim; the chance source is one registered guess (finding 7).
- [ ] Rows that cannot work are loaded and do nothing, each with a log line: `Stormbringer`'s over-time part, `Thunderbolt`'s missing stun row, the two `Thunderbolt` skills without a type-2 row. `Fire Surge`'s projectile 193 resolves with a zero flight time.
- [ ] `Arrow Shower` and `Stunning Bolt` are type-3 area casts (direct type 26); their type-2 rows are not executed as arrows until an observation says what they do. Whether they consume an arrow (their `UseItem` is the arrow) follows the item gate of the chain.
- [ ] Triggered casts (`Fatal Arrow` 108574) take the same path with no MP and no item, as their rows say.
- [ ] Stops on R-PROTO-1: the landing records of a projectile, the place of the 0x20, the multiplicity (5.4); the bow's basic attack (finding 8).

### Task 28: riders in the buff model

Read first: `ME:5968-6034`, `ME:6036-6140`, `ME:480-545`; `K/Magic.h:438`, `:1383-1386`.

- [ ] A slow from a spell is an ordinary type-40 entry with the row's `Speed` and duration; it goes through the one speed fold.
- [ ] A stun from a type-3 spell fills the single freeze slot; its duration is the type-4 row's (3 s), clamped like the client (1 to 5 s).
- [ ] The resist roll is a pure function of the rate, the victim's resistance and one random number; a monster never resists (guessed).
- [ ] A refreshed slow replaces the old entry before the new one is applied (`magst` §3.4).
- [ ] The rider's radius is its own column; the sibling radius is used only when it is 0.
- [ ] Which record announces a type-3 stun (s2c 0x25/0x02 and 0x03, or also 0x23) is open: nothing is written on a guess.
- [ ] The blind (buff type 20) is Rise's own meaning; nothing from HDKO.
- [ ] The reflect buffs (type 25) are loaded; their effect waits for an observation.

### Task 31: type 8 and type 18 for these classes

Read first: `ME:7102-7120`, `ME:7306-7313`, `ME:7503-7511`.

- [ ] No mage blink is built; warp type 26 is Rise's swap.
- [ ] `Escape` (warp type 1, self) uses the town-return path; `Teleport`, `Recall` and `Swap` need a party and are refused until Phase 6.
- [ ] The dash (`Fast as Lightning`, `Slide`: type 18, action 5) takes HDKO's one rule: a destination that comes from the client is bounded.
- [ ] A cast of type 1, 2, 3 or 7 breaks both stealth states (`ME:4738-4744`); for a projectile skill the release counts as the cast.

## 9. Do-not-take list (additions to `magst` §7)

1. **Wire:** KO's three-phase packet, its per-landing packet, the zero-damage marker, the status tint packet. Rise: 0x19, 0x21, 0x20, 0x25.
2. **The client-reported landing as a fact.** It is reading K; the static pass shows no impact field.
3. **Penetration shots** (`hit_type` 1): no Rise row.
4. **Arrow shower as a volley.**
5. **The thrown-knife id list, the staff id list, the sure-stun id list, the drain id list.** Rise uses columns.
6. **The archer cast window 312 to 1300 ms and the 88.3 and 85.2 floors** as refusals (D-11).
7. **The flat 2.5 s arrow life.** Rise has a velocity and a life per projectile.
8. **The successive-hit suppression and its 500 ms window** under reading S.
9. **The cooldown stamp per landing arrow.**
10. **`icelightrate`** and its out-of-10000 scale as a Rise fact.
11. **Radius in metres; radius 0 as "the whole view".**
12. **The mage blink; the Kurian rush.**
13. **The infinity-arrow rule as written.** Rise's quiver has its own text.
14. **MP at arrival for projectile spells.**
15. **The 1.8 archer multiplier as more than a starting value:** the Rise texts contradict the column readings it would need.

## 10. Open points and hand-offs

| # | Point | Evidence | Owner |
|---|---|---|---|
| A-1 | The client names the server-side skill functions (finding 3). Read whether the bodies exist, starting with `GetMagicDamage` (0x14552D7B0), `GetHitRate` (0x14552A530), `GetACDamage` (0x145523510), `ExecType2Skill` (0x14551EA00), `ExecType3Buff` (0x14551EAD0), `ExecType4Buff` (0x14551EC50), `FlySkillConsume` (0x145520610). If they do, they replace section 6 and `magst` §5 | `dump`, `natmap` | peer; then the controller for the register |
| A-2 | The multiplicity of the projectile leg | section 5.3 | peer (static list of 5.3), then a capture only if open (K140 U-4) |
| A-3 | A `Holy Shock` and heal-over-time step for the Priest in session A | section 6, M1, M3 | controller, user (the protocol is approved) |
| A-4 | `FUN_1456A9560`: lock release or arrow step | `tcp.md:1013`, `:1056`; `blk3:85` | peer |
| A-5 | Which skills take the 0x21 path (P4) | section 5.1 | peer |
| A-6 | The record that announces a type-3 stun, and whether a heal over time sends s2c 0x25/0x01 | 4.7 | peer (`ClinetType3Stun`, `MagicType3DamageEvent` in `ModularPlayerCharacter_C`); session A with A-3 |
| A-7 | The bow's basic attack: request carrier and `GetRSkillIDForArchers` | finding 8 | peer; Task 24 |
| A-8 | `additional_damage` per arrow or per volley on the multi-arrow rows; the meaning of `hit_type` 4 | 4.3 | a Rogue capture, or A-1 |
| A-9 | The unit of the item `Range` (bows 320 to 420) | `tables/item.md:254` | A-1 (`isInAttackRange`), or a capture |
| A-10 | One over-time slot per skill and owner, or stacking | 3.5 | observation |

This document is not yet in `docs/README.md` (R-PROC-5); the index line is the controller's. `graphify-out/` was not updated by this study (only this file was written).

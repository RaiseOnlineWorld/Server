# Native code_addrs harvested live (trial-17, 2026-12-23) — for the Ghidra static pass

`read_function_code` on the running 17.0.0 client (pid 28084) gives each reflected native
UFunction's **module-relative code address** (base 0x140000000), stable and 1:1 with the
Ghidra image. This is the live-only step; the decompiles/answers (B5/B6/B8/B10/C7/SK) are the
static pass that follows, off these addresses. All on class `MMO_Native_Player` unless noted.

## Combat / damage (B5, B6)
| function | code_addr | use |
|---|---|---|
| `GetMagicDamage` | 0x14557D7D0 | skill/magic damage — reads MAGIC_TYPE1 AddDamage/ComboDamage |
| `GetDamageNpcToPlayer` | 0x145576FF0 | NPC→player damage (PvE→player scaling) |
| `GetACDamage` | 0x145573880 | basic-attack / AC damage |
| `ApplyTargetDamageServerNative` | 0x14555CD30 | applies damage to target (halving order vs players) |
| `ApplyDamageServerNative` | 0x14555CA60 | damage application entry |
| `getCriticalSkillMultiplierWithGearScore` (MMOUtility) | 0x1455C9BC0 | B10 critical multiplier table |
| `GiftVerCpp` (MMOEventRoom) | 0x14558D110 | B8 gift version |

## Skill / buff / proc (SK-1..SK-7)
| function | code_addr | use |
|---|---|---|
| `CanAttack` | 0x14555EE00 | **SK-3**: blind/stun gating — can the unit attack/cast (K281) |
| `ExecType1Skill` | 0x14556EC10 | TYPE1 (direct damage) execution |
| `ExecType2Skill` | 0x14556ECE0 | TYPE2 execution |
| `ExecType3Buff` | 0x14556EDB0 | TYPE3 (DoT/area) |
| `ExecType4Buff` | 0x14556EF30 | TYPE4 (stat buff/debuff) — blind(20), BuffType 2/7 |
| `ExecType5Buff` | 0x14556F000 | TYPE5 (resurrection kind) |
| `ExecuteCurse` | 0x14556F130 | **SK-4** Confuse / curse |
| `ExecuteItemSkillTrigger` | 0x14556F200 | **SK-2** item/set proc (MAGIC_TRIGGER) |
| `ExecuteSkill` | 0x14556F2F0 | skill execution dispatch |
| `SkillRangeDebugClient` | 0x1455BFF10 | P8-Q3 (thunk → vtable+0xF20 impl) |

## Crafting / profession (C7, B5-crafting)
| function | code_addr | use |
|---|---|---|
| `Client_CraftingProcessSpeedChange` | 0x145564F50 | C7 — thunk, reads speedValue byte → vtable+0xFA8 (writes +0xACA) |
| `getFinalEarnExpByCrafting` | 0x1455CA5D0 | craft XP formula |
| `getFinalSuccessTimeByCrafting` | 0x1455CAA70 | craft speed/time |
| `getFinalCooldownByCrafting` | 0x1455CA420 | craft cooldown |
| `getFinalLoseGoldByCrafting` | 0x1455CA800 | craft gold cost |
| `getFinalRuneCostPrice` | 0x1455CA9B0 | rune cost |

## Not reflected / no native addr (need a Ghidra string/vtable hunt, not read_function_code)
`HasActivePremium`, `GetDayToTimeDiff` (B1 clock), `UserStatusBlind` send-site, the native
combat-damage helpers that are inlined, `OnCraftingProcessSpeedBonus` (BP event),
`MagicType3DotNpc` (BP event). The vtable impls behind the exec thunks (+0xFA8 for the +0xACA
write, +0xF20 for SkillRangeDebug) need a live pawn vtable read (no live instance was
resolvable this session) or a Ghidra vtable trace.

Evidence: UE5CEDumper read_function_code on trial-17 pid 28084. Addresses are module-relative
RVAs (game data), no network addresses / player data / keys.

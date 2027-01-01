# DT_SkillActorInfo — the 17 skill-actor classes and their replicated (net) fields

**Build:** 2026-12-23. **Method:** offline cue4parse export (`DT_SkillActorInfo` row classes +
each class's `PropertyFlags`). Read-only.

## The 17 classes (from `MMO/DataTables/Skill/DT_SkillActorInfo`, 30 rows → 17 distinct actors)

`LunaskarShield_C`, `Shield_FX_BP_C` (Priest_Shield_FX); `MageLR_C` (85Skill); `Posion_C`
(BossActors); `AlanDispel_C`, `AlanICE_C`, `Aura_C`, `AuraHP_C`, `DonerekVurma_C`, `FireTrap_C`,
`GateSkill_C`, `HealShield_C`, `MagicAura_C`, `Mantar_C`, `ProteanGate_C`, `ZAr_C` (YeniSkiller);
`MageIceTrap_C` (SkillActor). (`DonerekVurma_C` derives from the skill-actor base `Type18Actor_C`.)

## Own replicated (CPF_Net) properties per class

Scanning each class's own properties for the `Net` flag (BP-added replicated vars; `Parm` excluded):

| class | own net fields |
|-------|----------------|
| **DonerekVurma_C** | `DamageVur` : Bool (RepNotify) |
| **Mantar_C** | `EffectPlay` : Bool (RepNotify) |
| **ZAr_C** | `Move` : Bool (RepNotify) |
| all other 14 (LunaskarShield, Shield_FX_BP, MageLR, Posion, AlanDispel, AlanICE, Aura, AuraHP, FireTrap, GateSkill, HealShield, MagicAura, ProteanGate, MageIceTrap) | **(none)** |

## Answer

These skill-effect actors are **almost entirely non-replicated at the BP level**: 14 of 17 add **zero**
own replicated properties, and the other 3 each add **exactly one replicated `bool` with RepNotify**
— a trigger flag (`DamageVur` = deal-damage tick, `EffectPlay` = play effect, `Move` = move). They
otherwise rely on the common skill-actor base (`Type18Actor_C`) and standard `Actor` replication
(transform) — the actors are spawned/driven by the skill cast, not by rich per-actor state. So a
server that replicates these needs at most the single trigger bool for DonerekVurma / Mantar / ZAr;
the rest carry no BP net state. (Base-class `Type18Actor_C` / `Actor` replicated members are shared
and not re-counted here; this table is each class's own additions.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

# SK-1 — placed skill actors / DT_SkillActorInfo (static, 2026-12-23)

The TYPE18 placed-skill-actor "numbers" (SK-1) come from the pak DataTable
`DT_SkillActorInfo` (`RiseOnline/Content/MMO/DataTables/Skill/DT_SkillActorInfo.uasset`),
extracted from `data/database/pak_mmo_datatables.jsonl`. **30 rows**, columns:
`ActorName, ActorDescription, SkillActor (BP class), ActorType`.

Each row key = the skill id; `SkillActor` = the Blueprint spawned when that skill places its
actor; `ActorType` 0 = trap/aura/field, 1 = gate/teleport/knockback. Combined with
`MAGIC_TYPE18` (skillID, skillType, **lifreTime**, **radious** — the actor lifetime + radius,
226 rows in the decrypted DB), this fully defines a placed skill actor: MAGIC_TYPE18 gives the
lifetime/radius, DT_SkillActorInfo gives which BP to spawn and its type.

## Rows (skill id → SkillActor BP, ActorType)
| id | ActorType | SkillActor BP |
|---|---|---|
| 1 | 0 | MageIceTrap |
| 300500 | 0 | PuzzleActors/BossActors/Posion |
| 300501 | 0 | Priest_Shield_FX/Shield_FX_BP |
| 300502 | 0 | Priest_Shield_FX/LunaskarShield |
| 300503 | 0 | YeniSkiller/HealShield |
| 300504 | 0 | YeniSkiller/GateSkill |
| 300505 | 0 | YeniSkiller/Mantar |
| 300506 | 0 | YeniSkiller/AuraHP |
| 208572 / 108572 | 0 | YeniSkiller/Mantar |
| 210574 / 110574 | 0 | YeniSkiller/FireTrap |
| 210674 / 110674 | 0 | MageIceTrap |
| 110773 | 1 | YeniSkiller/GateSkill |
| 210773 | 1 | YeniSkiller/ProteanGate |
| 110821 / 210821 | 0 | YeniSkiller/MagicAura |
| 206573 / 106573 | 1 | YeniSkiller/DonerekVurma (spin/knockback) |
| 212572 / 112572 | 0 | YeniSkiller/Aura |
| 212573 / 112573 | 0 | YeniSkiller/AlanDispel (area dispel) |
| 212675 / 112675 | 0 | YeniSkiller/AuraHP |
| 500038 | 0 | YeniSkiller/ZAr |
| 211575 | 0 | 85Skill/MageLR |
| 210678 / 110678 | 0 | YeniSkiller/AlanICE (area ice/slow) |

The `1xxxxx` / `2xxxxx` pairs are the two nations' copies of the same skill (Lunaskar vs
Protean), pointing at the same or nation-specific BP (e.g. GateSkill vs ProteanGate). `ActorType
1` entries (GateSkill/ProteanGate/DonerekVurma) are the gate/teleport/knockback actors; the rest
are traps/auras/fields (Healing Circle=AuraHP, Shocking Footsteps/Whirlwind via these BPs, the
3 "hidden slows" = the AlanICE/area entries).

## For the server
The server spawns the actor BP named here for a TYPE18 skill, lives it `MAGIC_TYPE18.lifreTime`
with `radious`, and applies its periodic effect server-side (the client only renders the BP —
the apply is server-side per the skill-engine stub finding). DT_SkillActorInfo is a client pak
DataTable, so our server seeds the id→BP→type map from it.

Evidence: `data/database/pak_mmo_datatables.jsonl` DT_SkillActorInfo (30 rows); MAGIC_TYPE18
from the decrypted DB. BP/asset names are game data; no network addresses / player data / keys.

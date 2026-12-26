# Batch 1h — Lullaby sleep magic (P9-172): DB spec + wire carrier (2026-12-25)

Data from the decrypted 17.0.1 game DB (`pakchunk0-game-2026-12-23.decrypted.sqlite`,
tables `MAGIC` / `MAGIC_TYPE7`). Wire opcodes from the official 17.0.1 session-1 capture via
ro-pcap `walk-tcp` (zone TCP :26000). No ids/names/IPs.

## Lullaby fully specified (two variants, both MAGIC_TYPE7 = state/sleep)
| variant | magic iNum | item/skill | duration | success | cast | notes |
|---|---|---|---|---|---|---|
| **Lullaby Potion** | 30029283 | UseItem **650012550**, Skill 0 | **60 s** | 100% | CastTime 0 | "Puts monsters to sleep in a selected area for 60s. Doesn't work on bosses." TargetEffect 300214, MagicIcon 501052 |
| **Lullaby (skill)** | 30155864 | Skill **1117**, lvl 54 | **20 s** | 50% | CastTime 15.0 / ReCast 9.4 | Msp 250, ItemGroup 9, TargetEffect 10168. Variants 30156976/30321656/30322640 = skill 2117/1127/2127 |

`MAGIC_TYPE7` row (30029283): `byRadius 1200, shHitrate 100, shDuration 60, shDamage 0,
byTargetChange 2, byVisoin 100, byStateChange 0` — area 1200, 100% hit, no damage, affects
monsters (sibling sleep magics: Sleeping Potion 30029282 60s, Sleep 30155949 20s, plus
Tinding/Trovoke state magics in the same table).

## Lullaby itself is NOT in session-1
The captured character is a **physical-DPS class**, not a Priest: the only c2s `0x19 skill_cast`
ids in the whole session were **Sprint 30150349 (×180)** (MAGIC_TYPE4, +50% run 10s),
**Maim 30159047** (type1, 150% dmg+slow), **Frenzy 30159075** (type4, +AP/−DEF 20s),
**Endurance 30158931** (type3, +1000 HP/10s). No Lullaby/Sleep (MAGIC_TYPE7) cast, and no
Lullaby-potion item (650012550) use. So the sleep **abnormal's byte form is not in this capture.**

## Magic-type → wire opcode mapping (observed from the buffs that WERE cast)
Cast path (all magic): **c2s `0x19 skill_cast`** → **s2c `0x19 skill_cast_phase_broadcast`**;
per-target effect rides **s2c `0x14 actor_skill_effect`**. By magic Type1:
- **TYPE4** (Sprint/Frenzy self-buff) → **s2c `0x23 magic_type4_damage`** (+0x14). Observed 91/127×.
- **TYPE3** (Endurance timed heal) → **s2c `0x25/0x01 magic_type3_time_damage_self`**. Observed 9×.
- **TYPE7** (Lullaby/Sleep **state**) → the sleep state is applied as an actor state, i.e.
  **s2c `0x18 actor_state_flag_broadcast`** (a sleep flag per target, held for the DB duration —
  60 s potion / 20 s skill). **Wake-on-hit** = that state cleared; session-1 shows the sibling
  wake path **c2s `0x18/0x03 stand_up_request`** and s2c `0x18` flag clears. (0x16
  `skill_lock_removed_broadcast` is cast-lock release, not the sleep state.)

## Status
Mechanics: RESOLVED from the DB (durations, radius, hit, no-boss, potion vs skill). Wire carrier:
cast = 0x19, type→opcode map empirically grounded on the session's TYPE4/TYPE3 buffs; the
TYPE7 sleep flag on 0x18 is the expected carrier, to be byte-confirmed on a capture where a
Lullaby/Sleep is actually used (none in session-1 — wrong class).

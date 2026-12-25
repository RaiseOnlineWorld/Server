# Monster / NPC skills (K224) — do monsters cast, and what?

Our `npc_stat` holds 243 monsters and **not one has a skill id** (`magic_1..3` NULL, G-P3-51), so our monsters never cast. This note gathers proven monster-cast evidence from the captures and the client data so the gaps can be filled (online/HDKO is handled by the peer, not here).

## Slice 1 — captures (what the wire shows)

### Which capture sessions hold fights
Only **one** decoded combat capture exists: `combat-m1.jsonl` (golden `2026-12-04/phase3/official`, from `phase3-official-20261212-173003...pcapng`). It holds **3 kills** (F1–F3), all the **Mountain Harpie** (Dorion). `combat-sit.jsonl` is a sit action (TCP 0x18), not a fight. The other raw captures in `C:\riseonlinepoc\captures\` (`proxy-20261210-*` = official Task-13 town/HTTP session, `full-proxy-20261206-*`, `phase3-anvil-*`, `phase3-official-20261212-191847`, `session1/2/3-game`) are **not decoded into combat records**; extracting monster casts from them would need a dedicated ro-pcap combat pass (not done here).

### Monster casts seen: NONE (clean negative, this capture)
Skill casts ride **TCP zone opcode 0x19 (op25)** (caster→target). In all 3 kills, **every 0x19 cast is the PLAYER casting** (player actor id `0x1cc2870`); the Mountain Harpie actors (`0x17b`, `0x178`) appear **only as targets**, never as a caster. Per kill: F1 13 casts, F2 12, F3 2 — all player→harpie. Record shape: c2s `19 01 01 <casterId> <targetId> …` (player requests), s2c `19 00 01 … <id>` (result). So in the one combat capture we have, **the monster (Mountain Harpie) never casts a skill** — it only takes damage (TCP 0x08 HP updates, decreasing to death) and dies.

### Effects a monster puts on the player: NONE seen
No s2c buff/debuff/magic-effect record (TCP 0x18 magic, 0x23, 0x25) is applied to the player by a mob in any golden jsonl. The only 0x18 is the player's own sit (`combat-sit`, c2s 0x18/0x02). So no monster-applied buff/debuff is observed.

### So, for the wire
- **Mountain Harpie (Dorion): observed NOT to cast** (melee only) across 3 kills — but this is a weak, low-rank field mob and 3 kills is a small sample; treat as "no cast seen for this mob", not "proven never casts".
- **Every other monster: "never seen"** — no capture contains their fights. The distinction the peer asked for: Mountain Harpie = *seen, no cast*; all others = *not captured*.

## Slice 2 — client data: monsters ARE tied to their attacks, as MONTAGES (not skill IDs)
The client's `MonsterInfoDb` (data/database/monster-info.jsonl, 1104 rows) carries each monster's attack behaviour under **`ai.AttackSetting`**:
- `ai.AttackSetting.Melee.AttackMeleeBehaviorConfig.Animations[]` and `ai.AttackSetting.Ranged.AttackRangedBehaviorConfig.Animations[]` = lists of **AnimMontage** refs (the monster's actual attacks), plus `BehaviorType` (Enum_BehaviorType), `BeyondDistanceTriggers`, `DelayTrigger`, audio.
- `aiSummary`: `behaviorTree = /Game/MMO/AI/AIBehaviorToolkit/Blueprints/BehaviorTree/BT_GenericAI`, `aggroDistance`, `attackMeleeDistance`, `attackRangedDistance`, speeds, group config.
- `meleeSkillWaitDelay` / `rangeSkillDelay` = `[min,max]` seconds between skill uses (generic `[1,20]` on the rows checked).
- VFX linkage: `DT_MonsterVFXInfoDB` (+ `DT_Protean{Female,Male,Warrior}_VFXInfoDB`) tie monsters→visual effects.

So the **monster→"skill" link exists client-side as montages**, NOT as a skill-ID table (there is no monster skill-id row anywhere; consistent with G-P3-51 `magic_1..3` NULL). What the client does NOT have is the **skill semantics** (damage, effect, projectile, cooldown, debuff) — that is server-side and is the part online/HDKO must fill.

**Of 1104 monsters: 25 have a Ranged attack config (projectile/"caster"), 849 are melee-only, 230 have no attack config** (doors, hearts, statues — e.g. "Castle Of Defense Door", "Hearth of the Castle"). The distinct caster montages:
| montage | monsters |
|---|---|
| `HARPY_catchPrey_Montage2` | Harpy, Scavenging/Ravenous/Cunning/Crimson Harpy, Mountain Harpie (dive-grab) |
| `new_harpy_Anim_skill01_wind_Montage` | Harpy Queen, Wingrend (wind skill) |
| `Deadman_Anim_Deadman_attack001_Montage` | Oracle, Soothsayer |
| `Skull_King_animation_Anim_Skull_King_Attack_001_Montage` | Undead King, Lord of the Undead |
| `attack3_Montage` | Black Mummy |
| `Alper06_Snake_Anim_Anim_Attack01_AgreeSkillFly` | Young Amphibian |
| `SoulsGuide_Anim_Hit_Montage` | Soul |

(Melee-only mobs each still have melee attack montage(s) — their basic attack — in `AttackMeleeBehaviorConfig.Animations`.)

## Slice 3 — by zone (priority order; "caster" = has a Ranged montage)
Zone monster counts (worldMaps): **Protean 92, Lunaskar 89, Dorion 57, Death Valley 42**, Hagard 40, Haddar 40, Isle-of-Conquest 32, 65LVLMap 23, Kaleb 22, Swamp 19, Clan 16, Svaland 15, SevenFold 12, SoloDungeon 12, Arden 10, … (NarunTower floors 1 each).

Priority zones — ranged casters (their skill montage); everything else in the zone is melee basic-attack:
- **Protean (92 mobs, 6 casters):** Oracle, Soothsayer (`Deadman_attack001`); Harpy, Scavenging Harpy, Ravenous Harpy (`HARPY_catchPrey2`); **Harpy Queen** (`skill01_wind`).
- **Lunaskar (89, 5):** Oracle, Soothsayer (`Deadman_attack001`); Harpy, Scavenging Harpy, Ravenous Harpy (`HARPY_catchPrey2`).
- **Death Valley (42, 6):** Black Mummy (`attack3`); Scavenging/Ravenous Harpy (`HARPY_catchPrey2`); **Undead King** (`Skull_King_Attack_001`); Oracle, Soothsayer (`Deadman_attack001`).
- **Dorion (57, 0 casters):** all melee — matches the capture (Dorion Mountain Harpie never cast). Dorion is the low-level field; no ranged/skill monsters.

**Open for online/HDKO (handed to peer):** the **skill semantics** behind each caster montage (what `HARPY_catchPrey`, `skill01_wind`, `Deadman_attack001`, `Skull_King_Attack_001`, etc. actually DO — damage type/amount, range, projectile, any debuff/effect, cooldown), and whether any **melee-only** mob has a special that is not expressed as a Ranged montage. The client gives the montage + AI distances/delays; it does not give the effect numbers.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Montage → magic table? NO (answer to peer's skill-work question)
Checked whether the 25 ranged-caster montages tie to a row of the magic/skill table (animation column, projectile, Niagara, notify naming a magic row):
- **None of the 7 distinct caster montages** (`HARPY_catchPrey_Montage2`, `new_harpy_Anim_skill01_wind_Montage`, `Deadman_Anim_Deadman_attack001_Montage`, `Skull_King_animation_Anim_Skull_King_Attack_001_Montage`, `attack3_Montage`, `Alper06_Snake_Anim_Anim_Attack01_AgreeSkillFly`, `SoulsGuide_Anim_Hit_Montage`) **appears in ANY DataTable** — not in any magic/skill table's animation column.
- The skill DataTables that exist are **player** tables (`DT_SkillActorInfo`, `DT_SkillAnimLockDB`, `DT_SkillTreeInfoDB`, `DT_SkillQuestInfoDB`, `DT_AOESkillsDecals`, `DT_TriggerSkillPoolWithItem`, `DT_EventDefaultSkills`) — none keyed to monsters.
- So **monster casts are montage-only, referenced solely by `MonsterInfoDb.ai.AttackSetting`; they are NOT linked to the (player) magic/skill table.** Any projectile/Niagara/AnimNotify a montage spawns lives **inside the montage `.uasset` notify tracks** (under `/Game/Monster/Monsters/<Mob>/Animation/…`) and/or in **`DT_MonsterVFXInfoDB`** (monster→VFX), not in a magic-table row. To get a caster's projectile/effect you parse the montage asset's AnimNotify tracks + DT_MonsterVFXInfoDB, not a skill-table join. (Confirms there is no monster→skill-id/magic-row mapping client-side.)

---
# CORRECTION (2026-12-22, peer K224) — monsters DO have skill ids, via `agreeHpTurns`
The slices above were **wrong** where they said "no monster→skill-id mapping client-side / montage-only". That missed **`MonsterInfoDb.agreeHpTurns`** (= `content.npc_agree_mode`). It is the monster's **special-action trigger table** and it carries real **magic ids**. Montages in `ai.AttackSetting` are the **basic melee/ranged attack**; `agreeHpTurns` is the **specials/casts**.

## The `agreeHpTurns` structure (field meanings — Q-task 1)
`agreeHpTurns: [ { AgreeModeList: [ <AgreeMode> … ] } ]`, each `<AgreeMode>`:
- **`Info`** = `AgreeTringerInfo::` trigger kind — **HPTringer** (fires when HP crosses a share), **TimeTringer** (fires after a fixed wait), **RandomTimeTringer** (fires on a random interval). (counts across data: HPTringer 265, RandomTimeTringer 165, TimeTringer 159.)
- **`Mode`** = `AIAgreeModeAtack::` action kind: **CenterRegionSkill 124, FlaySkill 102, TargetRegionSkill 100, RandomRegionSkill 31, AtakSkill 29, MultiAtackSkill 12** (all = cast `ModeSkillId`), **SpawnMonster 132 / DeadSpawnMonster 7 / MonomentDeadt{Human,Orc}Spawn 2 / RangeHelpMonster 5** (summon adds), **FleeMode 25**, **RangeAgree 18**.
- **`ModeSkillId`** = the **magic-row id** the monster casts for the skill modes (the 29951xxx / 29979xxx range). **138 monsters carry a non-zero ModeSkillId across 109 distinct magic ids.**
- **`HpPercent` / `MinHpPercent`** = the HP-share window for an HPTringer (e.g. 0.5, 0.3, 0.8, 0.9 = 50/30/80/90 %).
- **`HpTringerMin/MaxWaitSeconds`, `TringerWaitSeconds`, `HpTringerWaitSeconds`** = trigger timing; **`RandomMin/MaxWaitSeconds`**, **`RangeAgree*WaitSeconds`** for the random/range variants.
- **`MaxTringerCount`** = how many times this trigger may fire (1–2 for HP specials; 100/1000 = effectively unlimited for the repeating timed casts).
- **`SpawnAIList: [{SpawnMonsterID, SpawnMonsterCount, SpawnRadius, Lifetime, RandomPercent, WaitTime}]`** = the adds a Spawn* mode summons (e.g. Zombie Axeman→12002, Necromancer→12029).
- **`RegionSkillCount`, `TringerRadius`, `RangeAgreeDistance`, `RandomMaxPlayerAtack`, `DeBuffAgreeMode`(bool), `SendNotityf`(bool), `HelpMonsterID`, `TringerAnim`, `TringerNotityfFx`, `TringerNotityfNiagra`** = region-cast count, AoE radius, range-trigger distance, player-count gate, whether the cast is a debuff, whether to notify the client, the help-monster id, and the trigger anim/FX/Niagara.

So a boss like **Diabolic Dragon (12036)** casts magic `29951070` (CenterRegionSkill, RandomTime), `29951069` (TargetRegionSkill, Time), `29951068` (CenterRegionSkill, HP 50 %); **Centaur Chieftain, Lizard Dragon, Cobra King, Overlord, Phoenix, Wyvern, Spider Queen, Bloodspiller, Frosthorn, Gor'Khan, Macebearer** etc. each have their 29951xxx skill set on HP/time triggers.

**What the server does when a turn fires** is server-side AI (not in the client binary): on the trigger (HP-share crossed / timer), it runs the `Mode` — casts `ModeSkillId` at the region/target (Center/Target/Random region, Flay, single/multi Atk) or summons `SpawnAIList`, optionally sends a client notify (`SendNotityf`) + the trigger anim/FX. The per-skill **effect numbers** (damage/debuff/duration) live in the magic row keyed by `ModeSkillId` (server magic table) — the client ties the monster→magic-id here but not the effect values (those are the online/HDKO handoff, now keyed by the real magic ids, not montage names).

**Supersedes** the earlier "Montage → magic table? NO" and the slice-2 "no skill-id table" conclusions: the montage finding stands only for the **basic attack**; the **specials are `agreeHpTurns.ModeSkillId` → magic rows** (109 ids). See also `docs/research/web/2026-12-22-monster-skills.md` §2 (peer).

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## Curse caster — zone-TCP decode status (2026-12-22)
Ran `scripts/decode_proxy_zone_pcap.js` on the 12 Dec official capture (fixed key + the stream's own 0x78 nonce; **official server IP redacted — never committed**). It decoded the **Lunaskar2000** zone stream (10648 s2c frames) to a local `logs/decoded/…` jsonl (DeathValley6000 had 0 frames in this capture). Record kinds present (no nonce/player data here):
- **`0x19` skill-cast** s2c (caster id + skill handle) — casts ARE on the wire.
- **`0x23` effect-APPLY** s2c — the buff/debuff record (NOT 0x25/0x26 in this stream). Structure `23 <sub> <handle=0x13> <0> <targetActorId:4> <b> <b> <0000> <float value, e.g. 0x42c8=100.0> <4B>`. Two actor-id ranges appear: a single `0x01CC2558` (the local player) and a **cluster `0x01CA3xxx`** (several distinct ids = other actors/monsters), with effect `sub` 0xE7/0xEA/0xEB.

**So effects/casts are confirmed on the wire** (this corrects "no cast seen" at the capture level — the earlier combat-m1 sample just had none). **But the precise "46× Curse I + 4× 29979224 → caster" correlation is not yet pinned here:** `29979224` (0x01C97D18) is **not a literal in this 12 Dec Lunaskar stream** (likely in the 6/10 Dec sessions, or the curse rides an `effect-id`/`sub` rather than the raw magic-id), and tying each `0x23` to a **monster caster + npc-id (from the spawn record) + distance + inter-cast time + duration + value** needs (a) the effect-id→Curse-name map (which `sub`/id = Curse I and = 29979224) and (b) the per-actor spawn-record (position/npc-id) join. **Peer has these records already decoded (they cited the 46/4 counts); fastest close = peer shares which `sub`/effect-id = Curse I / 29979224 (and which session), then this join is mechanical.** The decode pipeline and the record layout above are ready for it.

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

## On-hit effects of ordinary monsters: the curse of the harpies (official capture of 2026-12-12)

Read with `ro-pcap walk-tcp` from all six zone TCP streams of the session (64,195 records). **Proven by the capture:**

- No monster sent a skill cast: all 616 s2c 0x19 records have a player as caster. A monster's action is s2c 0x26 `ai_play_montage` (type 5, index 0 to 2, `skill_id` none): 351 of them.
- All 50 applications of a curse on the player (s2c 0x14 `actor_skill_effect`, then 0x08/0x03 with `UserStatusPoison`, then 0x25/0x01 with the skill id) follow such an ordinary swing within 140 capture frames. So the curse is an **effect on a hit**, not a cast of its own.
- By monster (swings in view, curses):

| Monster | Level | Swings | Curses | Share | Skill |
|---|---|---|---|---|---|
| Mountain Harpie | 60 | 237 | 46 | 19.4 % (95 %: 15 to 25 %) | 29979225 Curse I |
| Cunning Harpie | 63 | 25 | 4 | 16 % (5 to 36 %) | 29979224 Curse II |
| Stalker | 51 | 44 | 0 | 0 | |
| Flame Rock, Gloomgong, Bandit Mage, Treant, Poisonous Rock, Venom Golem, Lizardman, Ogre | 49 to 70 | 45 together | 0 | too few swings to say | |

**Reading (guessed):** a chance of 20 % per swing for both harpies. Swings that missed are counted in, and a curse may refresh a running one, so the chance per landed hit can be higher. The rows of the magic table hold the damage over time (5,000 and 10,000 over 200 s, ticks every 2 s) and `success_rate` 100; the chance to fire is therefore not in the row. Other rows named after a general skill (Curse III to IX, Stun, Bash, Strike) most likely work the same way for other monsters; which ones is not known.

---
## RETRACTION + correct Curse picture (2026-12-22, peer solved it)
**RETRACT** the "Curse caster — zone-TCP decode status" section above (the `0x23` layout with `sub 0xE7/0xEA/0xEB` and the `0x01CC2558`/`0x01CA3xxx` actor clusters): **that decode used the wrong nonce** (my scan finding 0 was the tell), so those bytes are garbage — ignore them. The correct tool is **`tools/ro-pcap/src/tcp_walk.rs`** (`read_nonce_frame`; cipher from the frame after the nonce; zlib envelopes); a built `ro-pcap.exe` (`walk-tcp --capture <file> --from 1 --to 9999999`) is the right way for every zone question.

**Correct result (peer, ro-pcap walk-tcp on the 12 Dec capture):**
- **The curses are ON-HIT effects, not casts.** No monster sends `0x19` (skill cast). All 50 curse applications **follow an ordinary monster melee swing (`0x26`)** — the hit carries the effect.
- **`0x25 / 0x01`** holds **only the skill id** (the applied effect's magic id), **no caster field** — so the caster is "whoever just swung (the 0x26)".
- **Curse I = magic id 29979225** — **Mountain Harpie, 46 in 237 swings**. **Curse II = magic id 29979224** — **Cunning Harpie, 4 in 25 swings**. (So ~19% and ~16% on-hit proc rates, from this sample.)

## Where the server decides a hit carries a skill (on-hit proc) — native question
**It is a SERVER-side NpcTable field, not in the client.** The client `MonsterInfoDb` has **no on-hit magic/skill/proc field** — Mountain Harpie / Cunning Harpie carry only `meleeSkillWaitDelay`/`rangeSkillDelay` (generic), and the `ai.AttackSetting` montages (basic attack) + `agreeHpTurns.ModeSkillId` (the HP/time-triggered REGION specials, a different system). There is **no client field that attaches an on-hit curse/stun/bash to a melee swing.** So the on-hit proc is decided by the **official NpcTable's `magic_1..3` (with a per-slot chance)** — exactly the columns our `npc_stat` has as NULL (G-P3-51). To know which other monsters curse/stun/bash on hit, we need the **official server NpcTable `magic_1..3` + chance** (server data to author/import); it cannot be derived from the client. (The 0x26-hit → 0x25/01 skill-id-apply is the only client-visible trace, after the fact.)

Co-Authored-By: Claude Opus 4.8 <noreply@anthropic.com>

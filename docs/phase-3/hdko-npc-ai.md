# HDKO study: NPC, monster AI, spawn, death, loot hooks, shop, effect and event systems mapped onto Rise

**Decision:** K138 (HDKO is the first design reference of Phase 3, NPC systems included). **Tasks served:** 14, 18, 20, 21, 23, 26, 30 of `docs/superpowers/plans/2026-12-11-phase-3-combat.md`. **Written:** 2026-12-12.

**Status of every HDKO point: design inspiration, never evidence (K40, K33, R-DATA-6, R-PROTO-10).** HDKO is a Knight Online (KO 2369 lineage) server. Its wire format is not Rise's: no opcode, packet layout or field name of HDKO appears in this document as something to implement. Every number and formula in an HDKO column below is **`guessed (HDKO)`**; the "Confirm by" column or sentence names the official observation that would confirm or replace it. A value used in code gets a line in `docs/phase-3/guessed-values.md` (section 11 lists the candidates).

**Short names.** `hdko/…` = `C:/ko/hdko/Server/…` (read-only). `tables/…` = `docs/data/tables/…`. `#a4`, `#b8`, … = steps of `docs/phase-3/observation-protocol.md`. "S2-L walk" = the UDP walk of `session2-game` that `docs/phase-3/blockers.md` R3-05 still owes. Towers, time bosses and monuments are not repeated here: see [hdko-towers-time-bosses.md](hdko-towers-time-bosses.md) (D-10, Phase 7). Skills, buffs and the cast state machine belong to the HDKO magic-engine study of K138, [hdko-magic-engine.md](hdko-magic-engine.md) (written in parallel with this one; its HDKO sources are `hdko/docs/server/MagicEngine.md` and `MagicEngine-implementation.md`).

**HDKO sources read.** Docs under `hdko/docs/server/`: `AiTick-threading.md`, `MonsterAggression.md`, `NpcAggro-2369-audit.md`, `NpcEffect.md`, `NpcEventSystem.md`, `NpcShopSystem.md`, `Cadences.md`, `LootSystem.md`, `DeathSystem.md`, `CombatReward.md`. Code: `hdko/game/unit/{Monster.h, Monster.cpp, Npc.h, Npc.cpp, TickContext.h, Unit.cpp}`, `hdko/game/world/{MonsterConfig.h, ActorFactory.cpp}`, `hdko/game/map/{Map.cpp, Map.h}`, `hdko/game/core/GameServer.cpp`, `hdko/game/systems/{CombatReward.cpp, LootSystem.cpp, LootSystem.h, NpcShopSystem.cpp, NpcEventSystem.cpp, MonsterDeathSystem.h}`, `hdko/game/math/LootMath.cpp`, `hdko/game/common/constants/{Npc.h, Item.h, Magic.h, Session.h, Zone.h, Trade.h}`.

**Rise sources read.** `docs/phase-3/{blockers.md (R3-03, R3-04, R3-05, R3-06, R3-08), observation-offline.md, enum-review.md}`; `tables/{npc_template, npc_stat, npc_ai_setting, npc_ai_behavior, npc_ai_trigger, npc_agree_mode, npc_agree_spawn, npc_server_template, spawn_point, spawn_point_entry, spawn_point_location, npc_shop_item}.md`; `docs/data/event-spawn-model.md`; `catalog/enums/{blueprint.toml, rise/npc_world.toml, rise/quest.toml}`; `catalog/udp/classes/npc_c.toml`; `catalog/tcp/opcodes/{movement, actor}.toml`; the row data `data/builds/2026-12-04/data/database/monster-info.jsonl` (1104 rows; the counts in sections 1 to 4 were computed from it for this study); `crates/ro-game/src/{unit.rs, interest/, movement/broadcast.rs, zone/level_actors.rs}`, `crates/ro-content/src/{npc.rs, shop.rs, drop.rs}`.

**Labels used in the rulings.**
- **Rise** — Rise data, the wire or Rise's Blueprint bytecode defines the behaviour. Implement from it; HDKO is not consulted.
- **Take** — Rise has nothing; HDKO's structure is taken. Its values stay `guessed (HDKO)`.
- **Adapt** — HDKO's idea is kept and rewritten for the tick model or for Rise data.
- **No** — not taken (section 9).

---

## 0. The one-page answer

Rise is not KO with new names. Its monsters run a **data-driven behaviour machine** (`BT_GenericAI` of the AI Behavior Toolkit, 13 behaviours, per-behaviour triggers) stored per template in `content.npc_ai_setting`, `npc_ai_behavior` and `npc_ai_trigger`, and its spawners follow rules read from Rise's own Blueprint bytecode. HDKO's hand-written brain (`Monster::Tick`) therefore supplies the **execution skeleton and the bookkeeping** Rise's data does not carry, and never the rules Rise's data already states.

| Area | Rise decides (source) | HDKO fills the gap |
|---|---|---|
| Which states exist, which transition fires | `Enum_BehaviorType`, the behaviour configs and triggers (`tables/npc_ai_*.md`) | the order of one think pass; the dead, stunned and "no observer" gates |
| Aggro radius, aggressive or passive, flee on hit | Idle config triggers: within-distance and `Damage` message triggers | the candidate filter (dead, invisible, GM); nearest-first choice |
| Give-up distance and leash | AttackMelee beyond-distance trigger; `idle_maximum_slot_distance`; `EChaseGiveUpReason` | nothing (HDKO's trace-start anchor and no-damage clocks are not taken) |
| Speeds, wander radius and pause | `npc_ai_behavior.movement_speed`, `idle_maximum_random_location_distance`, `idle_random_location_delay` | nothing (units still open) |
| Damage ledger, target switch, struck interrupt | only hints (`EQuestTaskUpValueTypes::EveryDamagedUser`, `TargetsConsiderationRadius`) | the ledger, the keep-or-switch rule, the "react on the next pass" rule |
| Attack interval, skills | `npc_stat.attack_delay` and `magic_1..3` (no values yet), the template's skill waits, the `npc_agree_mode` turns | one shared action clock; the edge-latched HP trigger |
| Spawn placement, respawn time, corpse time | `spawn_point*` tables and the bytecode rules (`event-spawn-model.md` §1.2) | the respawn reset list; "schedule once" timers |
| Kill credit, loot roll timing, ownership | hints only (`LootRights`, `box_life`, `quest_task_up_type`, `DropBox_C`) | one reward funnel per corpse; roll at death; lean box contents |
| Shop | the RPC pair and structs of R3-03, the client price rules (`tables/npc_shop_item.md` §2c, §2d) | the validation order and the interaction gate |
| Scheduling | spec §9.3, §10 (single-writer tick) | activity gate, allocation-free scans, staggering |

---

## 1. HDKO's NPC model, set against Rise's AI tables and enums

### 1.1 Types and gates (HDKO)

| HDKO kind | What it is | Where |
|---|---|---|
| `Npc` | a static body: spawn body, HP, patrol route of its spawn row, respawn fields; no brain | `hdko/game/unit/Npc.h:117`, patrol `:513-531`, respawn fields `:487-489` |
| `Monster : Npc` | a body with the AI brain; built for every monster-table row and for every NPC-table row that fights | `hdko/game/unit/Monster.h:48`; `MakeMonster` `hdko/game/world/ActorFactory.cpp:187`, `MakeCombatNpc` `:258` |
| `MapObject` | gates, levers, artifacts: timed object logic, no combat brain | `hdko/game/core/GameServer.cpp:861-870` |
| `ENpcBrainRole` | whom a brain hunts: MonsterBrain, NationNpc, Guard, Tower, Healer, Minion | `hdko/game/unit/Monster.h:31-46` |

HDKO decides aggression with **three gates and one column** (`hdko/docs/server/MonsterAggression.md` §1): (1) the row gets a brain at all (`NpcTemplateFights`, `ActorFactory.cpp:140`), (2) the brain is aggressive: `aggressive = !(actType 1..4)` (`hdko/game/world/MonsterConfig.h:41`), (3) it has a sight radius (`search_range > 0`, `MonsterConfig.h:61-63`). All AI parameters are flattened onto the monster once at spawn (`ConfigureMonsterAi`, `MonsterConfig.h:34-87`).

### 1.2 The HDKO state machine

`EMonsterState` has four values (`hdko/game/unit/Monster.h:21-26`); death, sleep and external control are flags beside it. All timings are `guessed (HDKO)`; sections 2 to 5 name the observation that confirms each one (mostly `#a4`: the delay before the first chase move, the attack interval and the point where the monster gives up; `#a2` and `#b9` for the respawn).

| State | Entered when | Left when | Timing | Where |
|---|---|---|---|---|
| Idle | spawn or respawn; arrived home; a patrol route owns the body | a target is taken (scan, strike, pack shout) | think every 300 ms (`kMonsterThinkIntervalMs`, `constants/Item.h:153`); one wander step every 3–6 s (`:154-155`) | `Monster.cpp:607-630`, wander `:995-1022` |
| Chase | a target is set and it is farther than the attack range | in range → Attack; give-up → Returning; target dead, stealthed or GM → Returning | one step per think; give-up radius and 12 s / 6 s no-damage clocks (§2) | `Monster.cpp:161-260`, step `:861-899` |
| Attack | target within `attackRange + bulk` | target out of reach → Chase; target lost → Returning | one action per `attackDelayMs` + 0–150 ms; first action delayed 0–300 ms (§4) | `Monster.cpp:647-860` |
| Returning | no target and farther from home than the attack range | within attack range of home → Idle; a scan finds a target → Chase | one step per think, body blocking ignored; scans at the walking cadence | `Monster.cpp:624-645` |
| Dead (`IsDead()`, no enum value) | HP 0 | the respawn sweep revives the same body | waits `respawnDelayMs`, counted from the first sweep that sees the corpse (§5) | `Monster.cpp:134-136`, `hdko/game/map/Map.cpp:506-552`, `Monster.cpp:24-46` |
| Fainted (flag) | a sleep effect landed | its time ends | no decisions; the think clock is not consumed, so it reacts at once afterwards | `Monster.cpp:140-146` |
| External (flag) | an admin controller took the brain | handed back | brain off; combat stays authoritative | `Monster.cpp:137-139`, `Monster.h:186-190` |

**One think pass, in order** (`Monster::Tick`, `Monster.cpp:128-900`). This order is the part worth taking over:

1. Timed effects of the unit (DoT, HoT, buff expiry), also for a monster that will not think (`:129`).
2. Stop if dead, externally driven or fainted; stop if the think clock has not elapsed (`:134-150`).
3. Activity gate: is any player near (`:152-159`)? It gates only the acquire scan, never retention, chase or return.
4. **Retain** the current target: still alive, visible, not a GM; apply the give-up rules while chasing (`:161-260`).
5. **Resolve a strike** recorded since the last pass from another attacker: keep or switch (`:262-314`).
6. **Acquire** if there is no target: scan the neighbourhood, nearest candidate wins (`:315-499`).
7. **Pack shout** if a strike asked for one (`:501-535`).
8. No target → patrol route, else walk home, else idle and wander (`:607-645`).
9. Target → spend the action on a skill if the dice say so (`:657-819`), else swing if in reach (`:821-860`), else step toward the target (`:861-899`).

### 1.3 Rise's own model

Rise does not have this brain. Every template row of `MonsterInfoDb` carries an `AISetting` for the behaviour tree `BT_GenericAI` (`tables/npc_ai_setting.md:40`), with ten behaviour configurations (`tables/npc_ai_behavior.md:35-44`) and their trigger lists (`tables/npc_ai_trigger.md:35-42`). The behaviour kinds are `Enum_BehaviorType` (`catalog/enums/blueprint.toml:240-257`, values equal `EAIBehaviorType`, `catalog/enums/rise/npc_world.toml:46-64`). The behaviour component replicates nothing but `bReplicates` and `bIsActive` (`BP_BehaviorComponent_C`), so **the behaviour state is never on the wire**: observers see only movement, attacks, HP and animations.

Use of each behaviour in the 1104 rows of build 2026-12-04:

| Value | Behaviour | Use in the data | Phase 3 |
|---|---|---|---|
| 0 | Idle | initial behaviour of 1068 rows; `idle_type` RandomLocation in 1018, Stationary in 86 (`npc_ai_setting.md:62`) | yes |
| 1 | Follow | initial behaviour of 33 rows (the pet templates 100001 Rabat, Kitty, Puppy …) | no (pets, Phase 4) |
| 2 | Flee | 25 rows go Idle → Flee on a `Damage` message (Chicken 55006, Zebra, Stag); `FleeMode` in 25 agree modes | yes: the Chicken is the monster of 11 of the 12 captured kills |
| 3 | Patrol | active in 1 row; `patrol_type` is Lop in all rows | no |
| 4 | Seek | active in 35 rows (the pets; Seek → GotoBox) | no |
| 5 | AttackMelee | the combat behaviour of 1090 rows | yes |
| 6 | AttackRanged | 26 rows leave melee for it beyond a distance; 27 rows have ranged triggers | only if a served monster uses it |
| 7, 8, 9, 10 | Defend, Hit, Investigate, StopAll | 6, 9, 8 and 3 rows | no |
| 11 | GotoBox | the pets' transition after Seek (loot pets) | no |
| 12 | SleepNpc | no row names it; `NPC_C.IsNpcSleep` is a replicated property and `EMonsterRankTypes::UnsleepMonster` exists | candidate for the activity gate (open, §2 row 6) |

What the rows of the observed monsters say (values in cm; the reading of the trigger lists is ours until the behaviour tree is decoded, G-P3-02):

| Template | Aggro (Idle, within-distance trigger) | On `Damage` message | In AttackMelee | Speeds | Leash and wander |
|---|---|---|---|---|---|
| Beast 40021 | enemy `Player` within 500 → AttackMelee | → AttackMelee | melee distance 500; target beyond 5000 → Idle | idle 300, melee 700 | slot distance 7000; RandomLocation, radius 1500, delay 5 |
| Manki 52009 | none (passive) | → AttackMelee | melee distance 350; beyond 8000 → Idle | idle 150, melee 700 | slot distance 7000; radius 1500, delay 5 |
| Monkster 52010 | none (passive) | → AttackMelee | melee distance 200; beyond 5000 → Idle | idle 200, melee 700 | slot distance 7000 |
| Chicken 55006 | none (passive) | → **Flee** | (melee config present, not reached) | idle 300 | slot distance 20000 |

### 1.4 HDKO state ↔ Rise behaviour ↔ Task 21 `AiState`

| HDKO | Rise | Task 21 `AiState` | Ruling |
|---|---|---|---|
| Idle + `Wander()` | Idle with `idle_type` Stationary or RandomLocation | `Idle`, `Wander` | **Rise**: only RandomLocation rows wander |
| Chase + Attack | one behaviour, AttackMelee: approach at the config's speed, attack inside `attack_melee_distance` | `Chase`, `Attack` | **Adapt**: keep the two server states, drive both from the AttackMelee config |
| Returning | no behaviour of its own: Idle after the beyond-distance trigger, or a leash break (`EChaseGiveUpReason::LeashBreak`, `npc_world.toml:82-89`) | `Return` | **Adapt** |
| — | Flee (25 rows, Chicken) | missing in the plan's enum | **Rise**: add a flee state, or register that Phase 3 monsters with a Flee trigger stand still when hit |
| — | AttackRanged | `Attack` with the ranged distance | **Rise**, only when a served monster needs it |
| dead flag | `PlayerResHpType::DEAD` on `NPC_C.m_bResHpType`; `Hostility::Dead` (client-computed) | `Dead` plus `NpcLife` | **Take** the flag-beside-the-state shape |
| fainted flag | sleep and stun effects (Task 28) | none yet | **Take** the rule: effects tick, decisions stop, the think clock is not consumed |

**Design point for Task 14.** Take HDKO's flattening (`ConfigureMonsterAi`): build one compact profile per template at load from the ten configs and their triggers (aggro trigger, damage reaction, give-up distance and target behaviour, melee and ranged distance, speed per behaviour, leash, wander type/radius/delay, group type/radius, consideration radius, line-of-sight flag), so that the per-tick AI reads flat fields and never walks trigger lists. A load-time report line should flag a row whose aggro distance exceeds its give-up distance (HDKO's "aggro and instantly disengage" trap, `MonsterAggression.md` §6).

---

## 2. Target acquisition and aggro

| # | Topic | HDKO (`guessed (HDKO)`) | Rise | Ruling | Confirm by |
|---|---|---|---|---|---|
| 1 | Aggro radius | `search_range` in metres; 0 = never self-acquires (`MonsterConfig.h:61-63`; scan `Monster.cpp:426-469`) | the Idle config's `WithinDistanceTriggers` row: `distance`, `actor_tag`, `scan_type`, `line_of_sight`, `behavior_to` (`npc_ai_trigger.md:35-42`). 744 rows have one, and in 735 of them it leads to AttackMelee: 500 cm in 505 rows, 3000 in 146, 10000 in 64 (tag `PawnAtack`), 200 in 13 (9 rows carry an empty trigger back to Idle). `npc_stat.search_range` (`npc_stat.md:71`) has no value | **Rise.** The radius is the trigger's distance; `search_range` is used only once a row is observed | `#a4`: the distance at which a Beast (500 cm) starts toward the standing character |
| 2 | Aggressive or passive | `actType` 1–4 passive, everything else aggressive; HDKO's own value 8 = aggressive + pack (`MonsterConfig.h:41-59`) | a row is aggressive when its Idle config has a within-distance trigger to an attack behaviour (735 rows); 369 rows have none. `npc_stat.act_type` is unresolved and not loaded (`npc_stat.md:39`) | **Rise.** Never read `act_type` as KO's map | `#a4`, `#a12` |
| 3 | Who is a candidate | nation difference (`Npc.h:131-204`); skip dead, stealthed, GM, transformed players (`Monster.cpp:431-447`) | the trigger's `actor_tag` (`Player`, or `PawnAtack` in 64 rows) and `scan_type` (`Enum_ScanType`: Tag, TagDusman, TagDost, Dusman = enemy, Dost = friend; `blueprint.toml:311-320`); monsters carry nation 3 `NONE` in their 0x03/0x05 entry (`observation-offline.md` §3) | **Rise** for the class of target; **Take** the filter list: dead, invisible, GM; ours in addition: blinking (K111) and `can_be_attacked()`. "Transformed" is not taken | — (our rule) |
| 4 | Scan cadence | think 300 ms; a standing body scans every think, a walking body at most every 1000 ms (`constants/Npc.h:40-52`, `Monster.cpp:327-335`) | none (the tree's service interval is not exported) | **Adapt**: one interval, the plan's `AiScanIntervalMs`, with a per-NPC `next_scan_at`. The two-clock split is not taken | `#a4`: delay between entering the radius and the first chase move bounds the interval |
| 5 | Dwell before the pull | 1000 ms in the radius before committing (`constants/Npc.h:54-59`, `Monster.cpp:470-494`); HDKO's own invention, absent from KO | none | **No** | `#a4` would show a delay if the official server had one |
| 6 | Activity gate | scan only when a player is in the 3×3 cells of 48 m (`Monster.cpp:152-159`, `Map.cpp:399-414`, `:431-435`); a map without players skips every brain (`Map.cpp:455-490`); retention, chase and return are never gated (`AiTick-threading.md:48-65`) | a sleep notion exists (`SleepNpc`, `IsNpcSleep`, `UnsleepMonster`); its rule is unknown | **Adapt** (D-6): the gate radius is the larger of the row's aggro and give-up distances plus `AiActivityMarginCm`; chase and return are not gated | S2-L walk: is `IsNpcSleep` ever set on a monster open |
| 7 | Hate list | a **membership set** of everyone who damaged this body, cleared only at respawn (`Monster.h:96-109`, `:272-276`, `Monster.cpp:90-99`). No sums: HDKO pays the last hitter (§6). Healing adds nothing | `EQuestTaskUpValueTypes::EveryDamagedUser` (`catalog/enums/rise/quest.toml:85-91`, `npc_stat.md:91`) shows the official server keeps the list of damagers per monster; `Enum_MessageTag::Damage` | **Take** the ledger and its life (one body life); **Adapt**: keep damage sums and the first-hit time, because D-4 credits the top damager | not observable alone; stays guessed |
| 8 | Passive monster fights back | a strike with no target takes the attacker at once (`Monster.cpp:917-926`); a passive brain re-takes someone in its ledger who is still in sight (`Monster.cpp:406-452`) | the Idle config's `MessageTriggers`: `Damage` → AttackMelee in 955 rows, → Flee in 25, → Idle in 11; 110 rows have no message trigger (`npc_ai_trigger.md:42`) | **Rise** decides what a hit does (attack, flee, ignore); **Take** the ledger re-take for "target lost, attacker still near" | `#a2` on a passive monster (Manki, `#b7`) |
| 9 | Struck interrupt | every hit zeroes the think clock, so the reaction comes on the next pass (`Monster.cpp:912`) | none | **Take**: applying damage sets the NPC's next think to now | — (latency only) |
| 10 | Target switch | struck by another attacker while engaged: one roll 0–100 picks an arm: [0,50) keep if the current target's last hit was harder; [50,80) keep if the striker is farther; [80,95) keep if the current target has the lower defence; else switch (`Monster.cpp:967-990`, `constants/Npc.h:86-97`). Decided on the next pass (`Monster.cpp:262-314`) | no rule; `targets_consideration_radius` (3500 in 998 rows, `npc_ai_setting.md:43`); `prioritize_list` false everywhere | **Take** as the starting rule, as one pure function with the seeded RNG, limited to units inside `targets_consideration_radius` (**Rise**) | not reachable in sessions A–C (two attackers needed): stays guessed |
| 11 | Chase give-up | anchor = the point where the chase began; radius = `tracing_range` if the target damaged the monster, else `search_range` + 5 m; 12 s without incoming damage (6 s for a player target) drops the target (`Monster.cpp:208-246`, `constants/Npc.h:61-84`) | (a) AttackMelee `BeyondDistanceTriggers`: target beyond `distance` → Idle (5000 cm in 910 rows, 6000 in 62, 8000 in 34) or → AttackRanged (26 rows); (b) `idle_maximum_slot_distance`, the maximum distance from the spawn slot (7000 in 860 rows, 5000 in 172, 20000 in 24; `npc_ai_setting.md:64`); (c) `EChaseGiveUpReason` Unreachable, LeashBreak | **Rise.** Give up when the target is beyond the trigger distance, or when the monster is beyond the slot distance. `AiLeashCm` is only the fallback of a row without a value. HDKO's anchor and clocks: **No** | `#a4` end: run from a Beast and note where it turns (5000 from the player, 7000 from its slot) |
| 12 | Return | walks home at the chase step, ignores body blocking, may re-acquire on the way; natural regeneration 3 % of maximum HP every 15 s, in or out of combat; no heal on return (`Monster.cpp:624-645`, `hdko/game/unit/Unit.cpp:656-672`, `constants/Npc.h:9-14`) | `idle_maximum_slot_speed` (10000 in 1095 rows, unit open: a candidate for the speed back to the slot, `npc_ai_setting.md:65`) | **Adapt**: `Return` to the spawn placement. The plan's "full heal on return" is **our** guess, not HDKO's; register it as such | `#a4`: read the Beast's HP on the target frame after it gave up |
| 13 | Pack assist | a struck monster with friends (or a boss) hands its target to idle, same-family monsters within its `tracing_range`; a fighting monster keeps its own target (`Monster.cpp:501-535`, `:943-965`) | `idle_group_type` (`TagTrigerGroup`: NOGroup in 1094 rows, Family in 10), `idle_group_radius` (2000), `idle_group_move_type` (`npc_ai_setting.md:59-61`); `Enum_MessageTag::Help`; agree mode `RangeHelpMonster` | **Rise**: only the 10 Family rows (Oracle, Soothsayer, Black Mummy, Soul, two castle actors) assist, inside `idle_group_radius`; **Take** who answers (alive, idle, same family) and the hand-over (target copied, think clock reset). Skip the feature if Task 14's report shows none of them spawnable | — |
| 14 | Guard, tower, healer, minion brains | `ENpcBrainRole` routing (`Monster.cpp:336-405`, `:537-605`) | towers are Phase 7 (D-10) | **No** in Phase 3 | — |

**Clarification for Task 21.** The plan says "aggression from the agree-mode and behaviour rows". The agree rows (`npc_agree_mode`) are scripted turns of bosses (HP and time triggers, §4), not the aggression switch. Aggression is the Idle config's within-distance trigger (row 1). Line of sight (`attack_require_line_of_sight` true in 8 rows, trigger `line_of_sight` true in 13) cannot be judged without collision data: treat it as satisfied and register that (same footing as D-5).

**Traps HDKO documents, worth a test each** (`MonsterAggression.md` §12, `AiTick-threading.md:102-105`): the first think after boot made every monster wander at once (start the wander and think clocks with a random phase); a wander step silently decides which pass notices a player (tests that are not about aggro latency spawn Stationary monsters); hostility must be asked in one place (HDKO lost a target one pass after taking it because retention used another test than acquisition, `Monster.cpp:182-194`).

---

## 3. Movement

### 3.1 HDKO (`guessed (HDKO)`)

None of these numbers is taken (3.3). What would confirm or replace them is the monster movement already in the captures: points M-1 to M-4 and M-7 of 3.4.

- **Step per think.** `stepDist = clamp(speed2 × 30, 100, 400)` cm per 300 ms think, i.e. 3.3–13.3 m/s (`MonsterConfig.h:84-86`). Movement is a straight line toward the target (`Monster.cpp:861-869`): HDKO has no pathfinding either, which matches D-5.
- **Stand-off.** The monster stops at `attackRange + bulk` (body radius, floored at 60 cm), so a pack forms a ring (`MonsterConfig.h:65-75`, `Monster.cpp:821-824`).
- **Body blocking is a courtesy.** A blocked step probes two side steps of about 52°, then overlaps rather than freeze (`Monster.cpp:870-890`, `Map.cpp:364`); strict blocking made "only one monster of the pack ever attacks". Return-home ignores blocking; wander respects it.
- **Wander.** Every 3–6 s one step toward a random point within four steps of home (`Monster.cpp:995-1022`).
- **Patrol.** A route of the spawn row, walked in a loop or once (`Npc.cpp:112`).
- **What observers get.** One move message per step with a speed code (30 chase, 15 stroll), written by the monster itself and skipped when no player is near (`Npc.cpp:150-165`, `:247-255`). The position still changes; a player arriving later gets it from the spawn.

### 3.2 Rise

- **Speeds** are per behaviour: `npc_ai_behavior.movement_speed` (`npc_ai_behavior.md:40`): Idle 300 in 649 rows (200, 150, 250 next), AttackMelee 700 in 1043 rows (350, 900), the others 600. Unit: "UE units per second by convention", unresolved (G-P3-02). `npc_stat.speed`, `speed_1..3` (`npc_stat.md:56-59`) have no values and no unit.
- **Distances** (cm): `attack_melee_distance` 500 in 555 rows, 200 in 363 (`npc_ai_setting.md:45`); `idle_maximum_random_location_distance` 1500 in 1065 rows (`:63`); `idle_random_location_delay` 5 in 1075 rows, unit open (`:66`); `flee_distance` 1000 (`:53`).
- **Wire.** A monster's movement is s2c TCP 0x02/0x02 `position_smoothsync_broadcast` with `actor_kind` 1 (`catalog/tcp/opcodes/movement.toml:204-213`; `blockers.md` R3-05): the same SmoothSync state record Phase 2 writes for players (`crates/ro-game/src/movement/broadcast.rs`), with the monster's actor id. `BP_NPC_Base_C` is a dynamic actor with an 80 m cull distance, `NetUpdateFrequency` 5 Hz and a minimum of 2 Hz (R3-05, live CDO).

### 3.3 Our design

- **Take** HDKO's straight-line chase, stand-off and "the entity writes its own move" (R-PROTO-6); **Adapt** the stepping: the canonical position advances every tick by `speed × dt` toward the goal (20 Hz), not in 300 ms hops. Compute emits `Effect::NpcMove { npc, to, speed_cm_s }`; apply moves the unit and relocates it in the interest grid.
- **Broadcast.** The NPC writes its SmoothSync state from its `Unit` at most once per 200 ms while it moves (guessed from the CDO's 5 Hz), plus one state when it stops. Nothing is written for an NPC without observers (HDKO's audience check; ours is an empty observer index). Owner timestamp and world time come from the injected clock and increase strictly per actor.
- **Rise decides** the speed of each state (config speed of the behaviour), the stand-off (`attack_melee_distance`), the wander (type, radius, pause) and the flee distance. HDKO's step clamp, wander pause and wander radius are not taken.
- **Body blocking** is not taken in Phase 3 (no evidence that the official server separates monsters).

### 3.4 Open points (movement)

| # | Open point | How to close |
|---|---|---|
| M-1 | Unit of `movement_speed` (cm/s?) | the velocity and the position deltas of captured 0x02/0x02 `actor_kind` 1 states (S2-L, S3-L hold walking monsters); Task 15a's tools |
| M-2 | Broadcast cadence of a moving monster and whether the rest flags are set when it stops | same frames: arrival intervals per actor |
| M-3 | Which SmoothSync parts a monster state carries (velocity, movement mode) | same frames |
| M-4 | Facing while chasing and attacking | same frames; `#a4` |
| M-5 | Whether the UDP actor also replicates movement (`ReplicatedMovement` of `NPC_C`) | S2-L walk (R3-05) |
| M-6 | Height without a navmesh (D-5): a straight line over a slope leaves the ground. HDKO sends no height and lets its client snap; whether Rise's client snaps is unknown | E2E-B on our client; until then keep the spawn height while idle and blend toward the target's height while chasing (our guess, registered) |
| M-7 | Unit of `idle_random_location_delay` and of `idle_maximum_slot_speed` | S2-L walk (pause between wander moves); `#a4` (speed of the return) |

---

## 4. Attack cadence and monster skills

### 4.1 HDKO (`guessed (HDKO)`)

Confirming observation for everything in this list: `#a4` (about 70 attacks of one Beast: record, interval, spread), and `#a4` on a casting monster for the skill rules.

- **One action clock.** A swing and a cast share `nextAttackMs = now + attackDelayMs + rand(0..150 ms)` (`Npc.h:429-430`, `Monster.cpp:743`, `:828`). `attackDelayMs` is the row's attack delay, 1200 ms when the row has none (`ActorFactory.cpp:210`, `constants/Item.h:146`). The first action of a body is delayed by `rand(0..300 ms)` so that a pack does not hit in the same pass (`Monster.cpp:647-655`, `constants/Npc.h:16-24`).
- **Skill or swing.** A monster with skills spends the action on a cast when: its row is a pure caster (`directAttackMode == 1`), or a roll passes: 1000 in 5000 (20 %), 1428 in 5000 (28.56 %) for mode 6 (`Npc.cpp:518-522`, `Monster.cpp:729`). A monster below half HP casts its self heal instead (`Npc.h:424`, `Monster.cpp:730-732`). Otherwise the slot is picked by a roll of 0–400: below 30 the second skill, below 60 the third, else the first, each only if the target is inside the skill's range (`Npc.cpp:524-545`).
- **Scripted summon.** A boss row summons when its HP crosses 75, 50 and 25 %; each line fires once per life, every crossed line is latched even if one hit crosses several, and the latch resets at respawn (`Monster.cpp:697-728`, `Monster.h:204-216`, `constants/Magic.h:699-710`).
- **Structure.** Skill rows are flattened into slots at spawn (`Npc.h:49-66`); what the monster layer cannot run (buff, strip, summon) is reported as an event and executed by the magic engine after the pass (`Monster.cpp:806-815`, `TickContext.h:43-57`).

### 4.2 Rise

- **Basic attack interval:** `npc_stat.attack_delay` (`npc_stat.md:55`, unit unresolved, NULL until observed; the actor member is `AtackTime`). **Reach:** `attack_melee_distance`, `attack_ranged_distance` (`npc_ai_setting.md:45-47`); `npc_stat.attack_range` has no value.
- **Skills:** `npc_stat.magic_1_id..3` (`npc_stat.md:61-63`, NULL until observed; actor members `MagicSkill1..3`). The wait between skills is on the template: `melee_skill_wait_delay_minimum` / `_maximum` (1 and 20 in 1102 rows) and `range_skill_delay_*` (`npc_template.md:64-67`, unit unresolved): a random wait, not a per-swing dice roll.
- **Scripted turns:** `npc_agree_mode` (240 templates, 589 modes; `npc_agree_mode.md:35-59`): trigger kind `AgreeTringerInfo` (HP 265, random time 165, time 159), action `AIAgreeModeAtack` (SpawnMonster 132, CenterRegionSkill 124, FlaySkill 102, TargetRegionSkill 100, …), `magic_id`, `maximum_trigger_count`, HP thresholds, waits in seconds, and the summon list `npc_agree_spawn` (`npc_agree_spawn.md:33-41`). The turn a monster is in travels as `ai_hp_turn` (0x03/0x05 entry, 0x84/0x09; the link is guessed).
- **Wire of a monster's swing: unknown.** No capture holds a hit taken by the recorded character (`observation-offline.md` §4), and s2c 0x26 and 0x84 were never emitted in the 15 streams (§2 there). Candidates: s2c 0x06 `player_attack_event` with the monster as attacker, the victim's own HP as s2c 0x08/0x00, `NPC.Multi_PlayMontage` or tcp 0x26 `ai_play_montage` for the animation; for skills s2c 0x19, `NPC.AIFlyAtack(SkillId, Location, TargetPawn, isTargetEffect)`, `MultiCastAgreeAlanSkill`, `MultiCastAgreModePlayAnim`. `#a4` (about 70 Beast attacks) settles the record, the interval and its spread.

### 4.3 Rulings

| Point | Ruling |
|---|---|
| One action clock for swing and cast | **Take** (`next_swing_at` of `AiState::Attack`) |
| Interval | **Rise** (`attack_delay` once its unit and value are observed); until then the plan's registered default. HDKO's 1200 ms is one possible default, `guessed (HDKO)`; confirm by `#a4` |
| Pack stagger | **Adapt**: the first swing of a body is delayed by a seeded random part of one scan interval; no new mechanic key. The per-swing jitter is not taken (the spread of `#a4` shows whether the official server has one) |
| Skill choice | **Rise**: a skill is due when its template wait (random between minimum and maximum) has elapsed and the target is in range. HDKO's cast chance and slot weights are a fallback only for a row that has skills but no usable wait; `guessed (HDKO)`; confirm by `#a4` on a casting monster |
| Monsters of Phase 3 | with `magic_1..3` NULL for every row, a Phase 3 monster uses the basic attack only until a row is observed (Task 35) |
| Scripted turns | **Rise** for triggers, actions and counts; **Take** HDKO's latch discipline for HP triggers (edge-triggered, every crossed line latched, reset at respawn). They need the magic engine (Tasks 25, 31); Task 21 lists the spawnable monsters that have turns and leaves them inert with a register line unless the brief says otherwise |
| Skill execution | **Adapt**: the AI emits `Effect::NpcAttack` or a cast effect; Tasks 24 and 25 resolve it in apply (HDKO's deferred cast event) |

---

## 5. Spawn and respawn

### 5.1 HDKO (`guessed (HDKO)`)

Confirming observations: `#a2` (kills in place: the time until the same monster is back) and `#b9` (a corpse and its box left alone).

- **Spawn row** (`npc_positions`): zone, template id, kind (monster table below 100, NPC table from 100 with a move type), position in metres, range, count, respawn seconds, direction, patrol path, room (`hdko/game/core/GameServer.cpp:771-905`).
- **Placement:** each body at a random point of the square ± range around the position, range 2 m when the row has none (`GameServer.cpp:825`, `:839-840`). That point becomes its permanent `home` (`Npc.h:487`).
- **Respawn:** delay = the row's seconds, 15 s when the row has none (`GameServer.cpp:826`, `constants/Item.h:147`). A sweep every third AI pass (about 0.9 s) stamps `respawnAt` on the first pass that sees the corpse and revives the **same body** when it is due (`Map.cpp:506-552`). There is no separate corpse time: the dead body stays until it is revived.
- **Reset at respawn** (`Monster.cpp:24-46`): full HP, facing, target, state, think and attack clocks, chase bookkeeping, damage ledger, patrol index, summon latch; a random boss re-rolls its point and takes that point's reload time (`Monster.cpp:48-73`).
- **Summons** have a lifetime instead of a respawn and are worth no experience, loyalty, gold or drop (`ActorFactory.cpp:219-225`, `Map.cpp:519-524`).
- **Lesson:** the due stamp must be cleared at the revive, or the body is revived again on every pass (`Npc.cpp:240-243`).

### 5.2 Rise (from the Blueprint bytecode unless marked; `docs/data/event-spawn-model.md:42-48`)

- **Field slot** (`BP_SpawnerSlot_C`, 1891 of 2257 spawners): 15 s after the level begins it spawns `Count` monsters of each entry at random navigable points inside `Radius`. A monster respawns only if `Map Npc` is true, after `RegTime` seconds, or after random(`RegTime`, `MaxRegTime`) when `MaxRegTime` is larger. Its body stays `DisappearTime` seconds (5, 6, 10 or 60).
- **`IsLoadDB`:** on 1981 of 2227 spawners the official server replaces monster, count and times with its own rows, so the level values are `guessed` until observed (`tables/spawn_point_entry.md` status line and decision 3).
- **Boss** (`bossSpawner_C`, 64 spawners): killed at begin-play, so it does not appear at boot; delay random(RespawnTime, MaxRegTime) with RespawnTime itself drawn once; random location of its list (`spawn_point_location`) and random yaw; on channel 3 and up only with about 10.9 % chance; `Is Dungeon` bosses never respawn.
- **The actor respawns itself.** `AICharacter_C` carries `ReSpawn`, `RespawnTime`, `MaxRTime`, `OnDeathDisappearTime`, `SpawnLocation`, `SlotRadiou` and `deadPawn` (members listed in the seed's dropped list, `docs/phase-0/acceptance-report.md:192-195`). That fits the capture fact that none of the 137 closed `BP_NPC_Base_C` channels was closed as `Destroyed` (`observation-offline.md` §6) and the plan's registered guess "the respawn reuses the actor and its NetGUID".

### 5.3 Mapping

| HDKO spawn row | Rise | Note |
|---|---|---|
| row | `content.spawn_point` (with `spawn_group`, `zone_spawn_group`) | the zone comes from `zone_spawn_group`, never from the slot |
| template id, count | `spawn_point_entry.npc_id`, `count` (`spawn_point_entry.md:40-41`) | several entries per point |
| position + range (square, metres) | `spawn_point.position_*`, `radius` (cm, class default 5000; `spawn_point.md:45-49`) | Rise: a random navigable point; ours: uniform in the disc (D-5), seeded |
| respawn seconds | `respawn_time_seconds`, `maximum_respawn_time_seconds` (`spawn_point_entry.md:43-44`) | Rise has a random range, HDKO none |
| — | `disappear_time_seconds` (`:45`) | corpse time; HDKO has none |
| direction | `spawn_point.yaw` (`spawn_point.md:48`; NULL in 2,159 rows, G-P3-05) | |
| "never respawns" = delay 0 | `spawn_point.is_map_npc` false; `is_enabled` false = never spawns (`spawn_point.md:50-51`) | |
| random boss points | `spawn_point_location` | boss rules of 5.2 |
| summon lifetime | `npc_agree_spawn.lifetime` (`npc_agree_spawn.md:36`) | with the scripted turns |
| patrol path, move type | none in Phase 3 | no patrol |

### 5.4 Rulings for Task 18

1. **Respawn delay is one-sided (Rise).** Delay = `RegTime` when `MaxRegTime` ≤ `RegTime`, else uniform in [`RegTime`, `MaxRegTime`]. The plan's "`respawn_ms` ± `respawn_spread_ms`" must be read as `respawn_ms` + uniform(0..=`respawn_spread_ms`) with `respawn_spread_ms` = `MaxRegTime` − `RegTime`; a symmetric spread would respawn earlier than Rise ever does.
2. **Corpse then respawn, or both from the death? Open.** The level values of a field slot (Azurak: `RegTime` 20, `DisappearTime` 60) allow both readings: sequential (80 s, the plan's choice) or both timers from the death (the respawn ends the corpse after 20 s). Keep the plan's sequential rule as a registered guess. Confirm by `#a2` (the time from a kill's s2c 0x15/0x02 to the same actor's next sign of life) and `#b9` (the 4th box and corpse left alone).
3. **Take the reset list** of HDKO's respawn for the transition back to `Alive`: HP and MP full, `AiState::Idle`, target and cooldowns cleared, damage ledger cleared, buffs and DoTs removed, scripted-turn counters cleared, new placement drawn. The ledger is cleared at the respawn, not at the death, so that the kill credit can still read it in apply.
4. **Take "schedule once".** The respawn time is stamped once, in the apply of the death; `SpawnManager::due(now)` reads a time-ordered queue instead of sweeping every NPC (R-RUST-7). A late tick releases each due NPC once, never a burst (`Cadences.md` "Edge-triggered").
5. **`is_map_npc` false** → spawned once, removed after its corpse time, never respawned. **`is_enabled` false** → never spawned.
6. **Leash anchor.** `idle_maximum_slot_distance` is "the maximum distance from the spawn slot": measure it from the spawn point's position, not from the drawn placement (our reading of the name, registered).
7. **Boss spawners need a ruling.** D-10 excludes towers and time bosses only. The 64 `bossSpawner_C` points (Dorion holds Ent and Wraith) follow the boss rules of 5.2, which differ from field slots. Task 14's `spawnable` report must either implement those rules or drop the class with a report line; the controller decides.
8. **First spawn.** Rise spawns field slots 15 s after the level begins; `populate` at instance start differs only during the first seconds after boot. Optional parity, no register line needed if `populate` schedules the first spawn 15 s after the start.

---

## 6. Death, reward and loot ownership hooks

### 6.1 HDKO (`guessed (HDKO)`)

The confirming observation of each rule is in the table of 6.3.

- **One funnel.** Every damage path (swing, skill, DoT, pet) ends in `CombatReward::RewardMonsterKill(killer, victim)`, once per corpse (`hdko/game/systems/CombatReward.cpp:100`; callers `hdko/game/core/GameSession.cpp:3714`, `hdko/game/magic/MagicEngine.cpp:1861`). Its order: experience, loyalty points, ground loot at the corpse, the "monster killed" event (quests, achievements, death chains), the announcement (`hdko/docs/server/CombatReward.md` "What it is"). The victim announces its own death before that.
- **Credit goes to the last hitter.** HDKO keeps no damage sums: "the last hitter takes the whole value" (`CombatReward.cpp`, the loyalty block; `Monster.h:96-103`). KO 2369 split by the damage list; HDKO dropped that. A DoT kill credits the DoT's owner (`TickContext.h:75-80`), a pet kill its owner.
- **A corpse takes no damage** and rewards nothing twice (`hdko/docs/research/2026-08-03-phase1-combat-exp-hp.md` P1.1; `hdko/game/unit/Unit.cpp:132`).
- **Party share:** members alive and within 50 m of the corpse; experience pool = experience × ladder × (1 + 0.3 × (members − 1)), ladder ×2 / ×1.5 / ×1.2 when the monster's level exceeds the party's average by 8 / 5 / 2; each share in proportion to the member's level, rounded up; loyalty the same with 0.2 and no ladder (`CombatReward.cpp:40-70`, `:184-232`).
- **Loot is rolled at the death**, inside the kill path (`hdko/game/systems/LootSystem.cpp:42`): gold = the row's money × rand(70..100) % (`hdko/game/math/LootMath.cpp:13-22`); every slot rolls on its own on a 0–10000 scale (`LootMath.cpp:27-35`); a group slot gives one member, uniformly (`:45-52`). The box stores only (item id, count); the item becomes real at the pick-up, after the free slot was checked (`hdko/docs/server/LootSystem.md` "State owner", "Methods").
- **Ownership:** the killer, and the party the killer was in at the drop (`LootSystem.cpp:719-728`); it never opens to others and the box never expires (`hdko/game/map/Map.h:159-177`). In a party, gold is split by level among the members within 50 m of the drop and items go round-robin (`hdko/docs/server/LootSystem.md` "Party loot").

### 6.2 Rise hooks

- **A kill on the wire** (12 of 12 captured kills): s2c 0x15/0x02 `name_message_hp_2` (HP 0, the value = −HP before the hit) and s2c 0x06 `player_attack_event` in one frame; the monster's channel stays open and is never closed as `Destroyed` (`blockers.md` R3-08; `observation-offline.md` §1.3, §6).
- **Death state:** `NPC_C.m_bResHpType` with `PlayerResHpType::DEAD` (2) and the 0x84/0x02 record are candidates; neither was captured for a monster (`enum-review.md` 1c; R3-08).
- **Reward members:** the actor has `LootExp`, `LootLoyalty`, `LootCoin`, `LootActionPoints`, `LootRights`, `BoxLifeTime`; the table has `experience`, `loyalty`, `money` (floats), `action_point`, `maximum_gold_drop_level`, `maximum_experience_drop_level`, `quest_task_up_type`, `box_drop_type` (`npc_stat.md:46-47`, `:74`, `:88-92`); the template has `box_life` (0 in 1085 rows, 180 in 18, 120 in 1; `npc_template.md:59`).
- **Loot box:** the replicated actor `DropBox_C`; `TryToLootBox` → `OpenLootContainer` → `ServerLootItemGet(SlotIndex, OpenBox)` → `ClientReceiveLoot`; `ELootErrorCodes` has the party codes (`blockers.md` R3-04). One box per kill was seen (S3-L: 8 kills, 8 opens).
- **Death chains** are Rise data: agree mode `DeadSpawnMonster` (7 rows).

### 6.3 Rulings

| Point | Ruling | Confirm by |
|---|---|---|
| One reward funnel, once per body life | **Take**: `Effect::KillCredit` is produced exactly once by the death (Task 26); experience (Task 27) and drop (Task 30) hang on it | logic (tests of Review Focus 3) |
| Order experience → loyalty → loot → kill hooks | **Take** as the apply order; the wire order of the official messages is separate | `#a2`, `#a5`, `#b9` |
| Who gets the credit | D-4 keeps the **top damager** of the ledger. That is KO 2369's rule; HDKO itself pays the last hitter, so D-4's source line ("HDKO `MonsterAggression.md` §4") names only the ledger. Tie → the earlier first hit (deterministic). Both rules give the same result for a solo kill | not observable alone; E2E-C shows only our rule |
| Corpse takes no damage; a queued hit on a dead target does nothing | **Take** | logic |
| Loot roll at the death, with the injected RNG, results stored lean in the box, item and serial created at the pick-up commit | **Take**: it is D-1's Exchange and D-2 | session C |
| Gold | **Rise**: the float `money` and the rule of P-GOLD. HDKO's 70–100 % is the starting guess, `guessed (HDKO)`; its 32000 clamp is **No** | session C (P-GOLD) |
| Ownership window, then open to all | not HDKO (its rights never lapse): the plan's `LootOwnershipMs` is our guess; `LootRights` is the Rise name of the idea | `#b9`, E2E-C |
| Box life | **Rise** where `box_life` is non-zero (unit open, seconds by magnitude); else the plan's `LootBoxLifeMs` | `#b9` (the 4th box) |
| Party shares, round-robin, 50 m | Phase 6; keep "who is eligible" as its own function so Phase 6 can replace it. All `guessed (HDKO)` | Phase 6 observation |
| Quest credit for every damager (`EveryDamagedUser`) | Phase 5; the ledger's member list is its input, which is one more reason to keep the ledger until the respawn | Phase 5 |
| Death chains and summons on death | **Rise** (`npc_agree_mode`), with the scripted turns | — |

---

## 7. NPC shop, effect and event systems

### 7.1 Shop (Task 23)

HDKO's flow: the click is answered with a "shop open" that carries the selling group; the buy request names group, NPC and lines with the client's chosen bag slot; the server validates, places and answers with the new gold (`hdko/docs/server/NpcShopSystem.md`; `hdko/game/systems/NpcShopSystem.cpp:48-78` NPC gate, `:80-262` buy, `:265-366` sell).

| Step | HDKO (`guessed (HDKO)`) | Rise | Ruling |
|---|---|---|---|
| Opening the shop | server reply with the selling group | no server step: the client has `SellingGrup` from `InitNpcClinet` and the list in its own table | **Rise**: nothing to send |
| Request | group + NPC id + lines with a bag slot | `SendServerShopBuying(BuyingPacket{ItemId, Count}[], ShopNpc)`, `SendServerShopSelling(SellinPacket{ItemId, slot, Count, ItemRuinSlot}[], ShopNpc)` (R3-03) | **Rise** |
| Order of the checks | empty request → NPC resolves, is a merchant, in range, its group equals the requested one → the group has a list → pass 1 over all lines (ids, counts, slots, duplicates) → pass 2 per line (item in the list, price with overflow guard, slot conflict) → total within the cap → enough gold → commit | — | **Take the order**: request shape → player state → NPC gate (7.3) → list → all lines valid → prices in checked `i64` → cap, gold, weight, free slots → one Exchange. Nothing is applied before every line passed |
| Range | 11 m (`kMaxNpcRange`, `constants/Trade.h:365`) | `NpcMesafeError`, distance open | value `guessed (HDKO)` until `#b8` |
| Refusal reasons | one "busy" code hid four causes (unknown id, not a merchant, out of range, wrong group) and cost an hour of debugging (`NpcShopSystem.cpp:98-103`) | `BuyingError(ErrorLog i32)`, codes open (R3-03) | **Take the lesson**: a typed `ShopRefusal` per cause, logged at `debug`, whatever the client is told |
| Destination slot | chosen by the client; the reply carries none | the server places and tells the client (`UpdateInventoryNativeGiveItem`) | **No**: the server chooses (stack, else first free slot) |
| Buy price | the item's buy price | item `BuyPrice` × pieces (`npc_shop_item.md` §2c) | **Rise** |
| Sell price | buy price / 6, the full price for marked items | `BuyPrice` / 5 × (100 + sell percent) / 100, the full price when `SellPrice` = 1 (`npc_shop_item.md` §2c, §2d) | **Rise**: divisor 5, not 6 |
| Sell checks | the bag slot must hold that item; not untradeable, sealed, duplicated or expiring; count available (`NpcShopSystem.md` "TRADE_SELL details") | the `slot` and `ItemRuinSlot` of `SellinPacket` come from the client | **Take**: verify the slot holds `ItemId`, ignore the client's rune data and use the server's item, refuse equipped, locked and test-shop items (K59) |
| Flag of a bought item | from the item's data, never hard-coded (`NpcShopSystem.md` "The bought item's flag") | — | **Take** |
| Gold over the cap | clamps | — | **No**: refuse (plan, Global Constraints "Money") |
| Repair, buy-back, loyalty shops, merchant tariff | same system in HDKO | repair is Task 22 | later phases or not Rise |

### 7.2 NPC effect

HDKO shows a visual effect **on an NPC** with a small message that the NPC writes itself and broadcasts to its neighbourhood (`Npc::WriteEffect`, `Npc::PlayEffect`, `hdko/game/unit/Npc.cpp:257-268`; `hdko/docs/server/NpcEffect.md`). Its uses: a craft success or failure on the craftsman, a restored monument, a quest verb. An effect on the **clicking player** is a different message.

- **Reusable now:** the shape "effect attached to an NPC, named by an id, written by the entity, sent to its observers" is `Effect::NpcAnimation { npc, kind }` (declared by Task 18, applied by Task 20). The Rise carriers are the `NPC_C` multicasts `Multi_PlayMontage`, `Multi_PlaySound`, `MultiCastAlanEmiter`, `MultiCastAlanNiagra`, `MulticastAgreeReSpawmEmit`, `MulticastAgreeReSpawmNiagara`, `MultiCastAgreModePlayAnim` and tcp 0x26 `ai_play_montage`. Which one the official server sends for which event is open (R3-05); none was captured.
- **Keep two effects:** "on the NPC" and "on the player who interacted" stay separate variants, as in HDKO.
- **Later phases:** craft effects (Phase 4), monument effects (Phase 7), the quest verb (Phase 5).

### 7.3 NPC event system

HDKO dispatches a click on an NPC by the NPC's type and answers with the window to open; a dead clicker, a busy clicker (trading, own stall, gathering) or an NPC that is missing, dead or farther than 11 m is dropped silently (`hdko/game/systems/NpcEventSystem.cpp:45-75`; `hdko/docs/server/NpcEventSystem.md` "Entry gates").

- **Rise differs:** the client opens the windows itself from `InitNpcClinet.NpcType` (22 merchant, 21 potion merchant, 31 bank, 16 item holder; `npc_stat.md:40`). The server only sees the function requests, each carrying an NPC reference (`ShopNpc`, `pTargetNpc` of `BankaGoldIslemServer`, `Server_ExchangeItemRun`).
- **Reusable for Task 23:** one **interaction gate** for every NPC-bound request: the reference resolves to a placed NPC of this level (never trusted, as `ServerGetNpcClinet` already does in `crates/ro-game/src/zone/level_actors.rs`); the player is alive and not busy (a pending Exchange counts as busy); the distance is inside the range; the NPC's type allows the function. HDKO's "busy" predicate lives on the player entity and is shared by every gate: do the same.
- **Later phases:** the default quest greeter and the dialogue chain (Phase 5, Lua produces Effects only, R-ARCH-11); bank (Phase 4); clan NPC (Phase 6); king, siege and victory gate (KO features, Phase 7 at most).

---

## 8. Translation table: HDKO construct → our architecture

| HDKO construct | Where | Ours |
|---|---|---|
| one AI thread with a 300 ms loop and one task per map on a pool | `GameServer.cpp:1459-1494`; `hdko/game/world/World.cpp:674`; `AiTick-threading.md:8-33` | the instance's own tick (20 Hz, spec §10); AI is a compute-phase system `ai::tick(view, now, out)`; no pool, no thread |
| per-monster think clock (300 ms) | `Monster.cpp:147-150` | a `Timestamp` per NPC from the injected clock; interval `AiScanIntervalMs`; started with a random phase so thinks spread over ticks |
| the pass budget and its telemetry | `AiTick-threading.md:76-88` | a per-tick budget: at most N thinks per tick (configuration) with a round-robin cursor, the rest think next tick; metrics `ro_ai_active_npcs`, thinks per tick, budget overruns |
| map lock and entity lock, fixed lock order | `AiTick-threading.md:35-46` | none: compute reads `InstanceView`, apply mutates (R-ARCH-2, R-ARCH-3) |
| a strike is recorded under the entity lock and resolved on the next pass | `Monster.cpp:902-941`, `:262-314` | the apply of the damage effect writes the ledger and the last strike on the NPC and sets its next think to now; the next compute decides keep or switch and the assist |
| event stream of the pass (move, attack, cast, respawn, effect) sent after the lock is released | `TickContext.h:58-104` | `Effect`s (`NpcMove`, `NpcSetState`, `NpcAttack`, `NpcAnimation`, `SpawnNpc`, `DespawnNpc`) applied in order; the replicate phase sends |
| the entity writes its own packets | `Npc.cpp:247-255`, `:325-383` | the same rule (R-PROTO-6) |
| a cast the monster layer cannot run is deferred to the engine | `Monster.cpp:806-815` | the effect is resolved by Tasks 24 and 25 in apply, with limited depth (spec §9.3) |
| cross-map work after the join (rewards, event bus) | `GameServer.cpp:1312` | inside an instance: apply hooks; across instances: messages to World |
| event bus "monster killed" | `hdko/game/systems/MonsterDeathSystem.h` | the `on_unit_killed` hook of spec §8, fired in apply |
| region grid of 48 m cells, 3×3 neighbourhood | `constants/Session.h:64-68` | `InterestGrid::candidates` with the radius the query needs (`crates/ro-game/src/interest/grid.rs:88`) |
| "is a player near" from a cell set rebuilt once per pass | `Map.cpp:399-414`, `:431-435` | a player-cell set built once per tick from the grid; the activity gate is one lookup (D-6) |
| map without players: brains skipped, effects and respawns still run | `Map.cpp:455-490` | an instance without players skips `ai::tick`; respawn timers and effect expiry still run |
| allocation-free neighbour visit; references valid only inside the pass | `AiTick-threading.md:67-74` | iterate the candidates without collecting; scratch buffers owned by the AI system and reused (R-RUST-7); arena keys instead of references |
| shared pointers and "find by id" | `TickContext.h:113` | `UnitRef` with generational keys; a stale key resolves to nothing (spec §9.2) |
| `…AtMs` fields compared with the pass time | `Monster.h:163-202` | `Timestamp` fields in `AiState`, `NpcLife` and `CombatState`; no tokio timer inside the tick |
| edge-triggered latches (summon ladder, minute and hour boundaries) | `Monster.h:204-216`; `Cadences.md` "Edge-triggered" | per-NPC trigger counters for scripted turns, reset at respawn; a late tick fires once |
| respawn sweep over every actor on every third pass | `Map.cpp:506-552` | a time-ordered respawn queue read each tick |
| thread-local RNG | `hdko/game/common/Rng.h` | the instance's injected, seeded RNG (R-ARCH-8) |
| templates read at boot, swapped whole on reload; live bodies keep their values until respawn | `MonsterAggression.md` §10 | the content snapshot read once at tick start; entities re-resolve by id (spec §10) |
| metres × 100, squared integer ranges | `MonsterConfig.h:35` | Rise distances are centimetres in `f32`; compare squared distances |

---

## 9. Do-not-take list

1. **Anything of HDKO's wire:** spawn, in/out, region, move, attack, magic, dead, item drop, item get, bundle open, NPC event, shop, effect and experience messages, their sub-codes, layouts and widths, and every Hungarian field name (K40, R-PROTO-2, R-RUST-5). Rise records are named in sections 2 to 7.
2. **Threads, pools, mutexes, strands, shared pointers, entity self-locking** (R-ARCH-1/2/3).
3. **The `actType` map and HDKO's value 8**, the 2026-08-15 "every monster aggressive" data pass with its range floor and cap, and every range value of HDKO's tables: Rise has its own triggers.
4. **The dwell**, the two scan clocks, the trace-start leash anchor, the "+5 m undamaged" bonus and the 12 s / 6 s give-up clocks.
5. **Brain roles** guard, tower, healer, lane minion, nation NPC, the pursuit brain, the saw blade, and every zone special (neutral-zone suppression, the grind-zone shout ban, event altars). Towers are Phase 7 (D-10).
6. **Movement numbers:** the 300 ms step and its clamp, the wire speed codes, the wander pause and radius, body blocking with side steps, patrol routes.
7. **Cast dice** (20 % and 28.56 %, slot weights) as a default; the 75/50/25 % summon ladder; the "self heal below half HP" rule. Rise's skill waits and agree turns replace them.
8. **Spawn defaults:** range 2 m, respawn 15 s, attack delay 1200 ms as silent defaults; the square scatter; "home never changes". A missing Rise value stops on R-PROTO-1 or is a registered default, never a silent one.
9. **Regeneration of 3 % per 15 s** unless a monster's regeneration is observed.
10. **Reward rules:** last-hitter credit (D-4 says top damager), the party pool and ladder, the jackpot, the 32000 gold clamp, the inclusive 0..10000 roll as written (`RandInt(0, 10000) > percent` lets a 0.01 % slot fire twice as often as intended; Task 36 fixes the scale), composed "grade code" items.
11. **Loot rules:** rights that never lapse, boxes that never expire, auto-loot, pet loot, round-robin and level-weighted gold (Phase 6 at the earliest).
12. **Shop rules:** the client-chosen destination slot, the sell divisor 6 and the premium divisor 4, the gold clamp, the tariff, loyalty shops, buy-back.
13. **Admin-driven AI** (`aiExternal`) and the bench numbers of `AiTick-threading.md` (they describe another engine).

---

## 10. Per-task checklist

### Task 14 — content (AI configuration, stats, spawns)

- **Read first:** `hdko/game/world/MonsterConfig.h:34-87` (flatten once), `hdko/game/unit/Npc.h:49-66` (skill slots resolved at spawn), `hdko/docs/server/MonsterAggression.md` §1, §2, §6.
- **Take:** flatten `npc_ai_setting`, `npc_ai_behavior` and `npc_ai_trigger` into one profile per template (section 1.4); the brain gate as `NpcStat::is_combat_ready`.
- **Rise decides:** every distance, speed and transition; `Enum_ScanType`, `Enum_IdleType`, `Enum_MessageTag` by their catalog names; `act_type`, `direct_attack`, `magic_attack`, `search_range`, `tracing_range` stay unloaded or unused.
- **Report lines to add:** rows with a Flee reaction, rows with agree turns, Family rows, rows whose aggro distance exceeds their give-up distance, `bossSpawner_C` points (section 5.4 item 7), rows with a non-zero `box_life`.

### Task 18 — NPC arena, spawn manager, respawn

- **Read first:** `hdko/game/core/GameServer.cpp:771-840` (spawn row → bodies), `hdko/game/map/Map.cpp:506-552` (respawn sweep), `hdko/game/unit/Monster.cpp:24-46` (reset list), `hdko/game/unit/Npc.h:480-489`, `hdko/docs/server/Cadences.md` "Edge-triggered".
- **Take:** revive the same arena entry with the full reset list; stamp the respawn time once; summons (later) expire instead of respawning.
- **Rise decides:** the one-sided delay range, the corpse time, `is_map_npc`, `is_enabled`, placement inside the radius, the leash anchor (section 5.4).
- **Open:** corpse and respawn order (5.4 item 2); boss spawners (item 7).
- **Also:** start the think and wander clocks of a new body with a random phase (HDKO's boot spike).

### Task 20 — spawned NPCs on the wire

- **Read first:** `hdko/game/unit/Npc.cpp:150-165` (no observer, no packet), `hdko/game/map/Map.cpp:538-552` (the respawn announcement is a full spawn, never a partial list), `hdko/game/unit/TickContext.h:92-98` (the victim announces its own death on every damage path).
- **Take:** the entity writes spawn, move, HP and death from its canonical state; nothing is serialized for an NPC without observers; one death announcement path for every cause of death.
- **Rise decides:** every record: the dynamic open of `BP_NPC_Base_C`, the 0x03/0x05 entry with selector 1, movement as 0x02/0x02 with `actor_kind` 1, the close with `Relevancy`.
- **Open, do not guess:** the HP carrier to observers between hits (0x84 was never captured; a kill carries HP in 0x15/0x02; UDP `hp` is a replicated property of `NPC_C`), the monster's swing record, the respawn form, the points M-1 to M-5 of section 3.4.

### Task 21 — monster AI

- **Read first:** `hdko/game/unit/Monster.cpp:128-260` (pass order, retention), `:262-314` and `:967-990` (keep or switch), `:315-499` (acquire and filters), `:501-535` and `:943-965` (assist), `:607-645` (no target), `:821-899` (attack and chase), `:902-941` (struck); `hdko/docs/server/MonsterAggression.md` §4–§7, §12; `hdko/docs/server/AiTick-threading.md` "Activity gating", "Allocation-free neighbor scans".
- **Take:** the pass order of section 1.2; the candidate filter; the ledger with sums; the struck interrupt; keep-or-switch as a pure seeded function; the activity gate that never gates chase or return; allocation-free scans.
- **Rise decides:** aggro (Idle trigger), the damage reaction including Flee, give-up and leash, speeds, wander, group assist, stand-off distance.
- **Plan notes:** `AiState` needs a flee state or a register line (section 1.4); `AiLeashCm` is a fallback only (section 2 row 11); "aggression from the agree-mode rows" means the Idle trigger (section 2, clarification); the full heal on return is our guess, not HDKO's.
- **Tests worth adding:** `passive_monster_with_a_flee_reaction_runs_instead_of_fighting`, `target_beyond_the_give_up_distance_ends_the_chase`, `leash_is_measured_from_the_spawn_point`, `struck_monster_reacts_on_its_next_think`, `first_thinks_after_spawn_are_spread_over_ticks`.

### Task 23 — NPC shop

- **Read first:** `hdko/docs/server/NpcShopSystem.md` (whole), `hdko/game/systems/NpcShopSystem.cpp:48-78`, `:80-262`, `:265-366`; `hdko/docs/server/NpcEventSystem.md` "Entry gates".
- **Take:** the order of the checks; the interaction gate shared by every NPC-bound request; a typed refusal per cause; "all lines valid before anything is applied"; the anti-spoof check of the sold slot.
- **Rise decides:** the request structs, the prices (divisor 5), the server-chosen slot, the list from `selling_group`.
- **Guessed (HDKO):** the 11 m range until `#b8`.

### Task 26 — death (monster part)

- **Read first:** `hdko/docs/server/CombatReward.md` "What it is", `hdko/game/systems/CombatReward.cpp:100-110`, `hdko/docs/server/DeathSystem.md` "Every death path routes through `Die`", `hdko/docs/research/2026-08-03-phase1-combat-exp-hp.md` P1.1.
- **Take:** one death funnel for every damage path; the per-death latch (a second kill of the same body does nothing); no damage after death; the ledger survives until the respawn.
- **Rise decides:** the kill records (0x15/0x02 with 0x06), no `Destroyed` close, the corpse time.
- **Plan note:** D-4's credit rule is KO 2369's top damager, not HDKO's last hitter (section 6.3).

### Task 30 — loot roll and ownership

- **Read first:** `hdko/docs/server/LootSystem.md` (whole), `hdko/game/math/LootMath.cpp:8-70`, `hdko/game/systems/LootSystem.cpp:42-60` and `:719-728`, `hdko/game/map/Map.h:159-177`.
- **Take:** roll at the death with the injected RNG; lean box contents; the item is created at the pick-up commit after the free-slot check; one eligibility function that Phase 6 replaces.
- **Rise decides:** the box as a `DropBox_C` dynamic actor, the loot RPC chain, `box_life`, the float `money`, the drop tables and limits.
- **Guessed (HDKO):** gold as 70–100 % of `money`; independent slot rolls; uniform group members (the last two are already registered by Task 13).
- **Not HDKO:** the ownership window and the box life (HDKO has neither).

---

## 11. Register candidates (`guessed (HDKO)`)

A row enters `docs/phase-3/guessed-values.md` only when a task uses the value (R-PROTO-10); Task 37a approves the mechanic keys.

| Value or formula | HDKO source | Would be used by | Confirm by |
|---|---|---|---|
| AI think and scan interval 300 ms | `constants/Item.h:153` | `AiScanIntervalMs` (Task 21) | `#a4` (delay before the first chase move) |
| Keep-or-switch arms 50 / 30 / 15 / 5 % | `constants/Npc.h:86-97` | target switch (Task 21) | not reachable in A–C; stays guessed |
| Damage only, never healing, enters the ledger | `Monster.cpp:902-941` | ledger (Tasks 21, 24) | not observable alone |
| First-action stagger up to one pass | `constants/Npc.h:23` | attack cadence (Task 21) | `#a4` (spread of the intervals) |
| Default attack interval 1200 ms | `constants/Item.h:146` | only if a default is needed before `#a4` | `#a4` |
| Interaction range 11 m | `constants/Trade.h:365` | shop distance (Task 23) | `#b8` |
| Gold = `money` × 70–100 % | `LootMath.cpp:13-22` | gold drop (Task 30) | session C (P-GOLD) |
| Loot rights belong to the killer first | `LootSystem.cpp:719-728` | ownership (Task 30) | `#b9`, E2E-C |
| Cast chance 20 % (28.56 % for one mode), slot weights 7.5 / 7.5 / 85 % | `Npc.cpp:518-545` | only for a row with skills and no usable Rise wait | `#a4` on a casting monster |
| Regeneration 3 % of maximum HP per 15 s, also in combat | `constants/Npc.h:9-14` | only if a monster's regeneration is needed | `#a4` (HP of a damaged Beast over time) |
| Party: 50 m, +30 % per member, level ladder, level-weighted shares | `CombatReward.cpp:40-47`, `:184-232` | Phase 6 | Phase 6 observation |

---

## 12. Open points handed on

| # | Open point | Owner |
|---|---|---|
| O-1 | The wire record of a monster's swing and of a hit taken; the attack interval and its unit | `#a4`; Task 24 |
| O-2 | HP of a monster to observers between hits (0x84, 0x15/0x02 or the UDP `hp` property) | `#a2`; S2-L walk (R3-05); Task 20 |
| O-3 | Corpse time and respawn: order, and the form on the wire | `#a2`, `#b9`; Task 18, Task 20 |
| O-4 | Units of `movement_speed`, `idle_random_location_delay`, `idle_maximum_slot_speed`, the skill waits | Task 15a tools on S2-L and S3-L; R3-05 |
| O-5 | The exact meaning of the trigger lists inside AttackMelee (within 1000 and beyond 5000 around a melee distance of 500) | R3-05 (behaviour-tree read); `#a4` |
| O-6 | Whether the official server sleeps monsters without players (`IsNpcSleep`) | S2-L walk |
| O-7 | Boss spawners in Phase 3: implement Rise's boss rules or exclude the class | controller (section 5.4 item 7) |
| O-8 | A flee state in `AiState` | controller, Task 21 brief |
| O-9 | The height of a moving monster without a navmesh | E2E-B; Phase 8 |
| O-10 | Which monsters of the served zones have agree turns, Family groups or a ranged switch | Task 14 report |

# Phase 1 — level-1 character values and movement base (client RE, K93)

Replaces the dropped `observation-2026-12.md`. No official-server session was run (K93): every value
below comes from the client (DataTables, Blueprints, class dump, SDK, live reads of the running
client) or from the zone captures already in the prototype, and is marked `verified`, `observed` or
`guessed`. Every `guessed` value has a row in [guessed-values.md](guessed-values.md).

Consumers: Task 20 (creation rules, `initial_character`), Task 23 (player state on the wire),
Task 36 (speed check), Task 40 (acceptance register).

Sources (paths under `C:/riseonlinepoc/` unless they start with `docs/data/` or `catalog/`):

| Short name | Source |
|---|---|
| peer RE | `.superpowers/sdd/phase-1/peer-re-character-creation.md` (A0–A8, "Speed modifiers"), `peer-re-live-reads.md` item (c), `peer-re-followups.md` "Speed combine operator" (outside git; the facts it gives are restated here) |
| decisions | K93, K96, K97, K98 (`docs/brainstorm/2026-12-06-decision-log.md`) |
| rules | `data/character-creation-rules.json` (`legalCombos`, `classIdMapping`, `nameRules`, `startLocation`; each entry carries its own `evidence`) |
| initial | `data/character-initial-values.json` (`formulas`, `perClass`, `common`, `unresolved`) |
| COEF | `data/sqlite-extracted/live_ram_COEFFICIENT.jsonl` (live RAM rows of `COEFFICIENT`) = `content.class_coefficient` |
| actors | `data/tcp-world-actors.json` (0x03/05 bodies of player actors, `zone-20261204-141121-multi_00001_20261204141122.pcap`) |
| class_start | `docs/data/tables/class_start.md` (our imported table; §1c derivation) |
| dump / SDK | `docs/RiseOnline-Win64-Shipping-dump-20261204-193545-Ingame.jsonl`, `docs/RiseOnline-Win64-Shipping_SDK-Ingame.h` |

## 1. What decides the values

- The `/create-character` body carries **identity and appearance only** (name, serverId, nation,
  `classid`, `Race`, colour/index/morph fields): no stats, items or position (peer RE A2; `UmgSkin2`
  `ExecuteUbergraph_UmgSkin2` bytecode, offsets in rules `createRequest.fields`). The server assigns
  everything else. **verified**.
- **Values depend on the class only.** Race selects nation, gender and class (rules `legalCombos`,
  16 rows of `DT_CharacterGenderDefineGroupDB`); appearance is cosmetic. The DataTables the creator
  reads besides the combo table (`SelectRaceTemplateDT`, `CharacterBaseBody`,
  `CharacterCreateDeatailsDT`, `DT_CharacterSkinMaterial`, morph slider tables) hold meshes,
  materials, colours, slider limits and description texts, no stat or vital column
  (`docs/datatable-findings/*.md`, SDK structs). Nation-2 classes have the same COEFFICIENT rows and
  templates as nation 1 (initial `perClass`). **verified** (no client table maps appearance or race
  to a stat).
- No client table carries a level-1 stat block or a starter item list (peer RE A7). Stats come from
  the class base stats + the COEFFICIENT formulas below.

## 2. Identity per choice

`classid` (request, `CharacterClass`): Warrior 0, Rogue 1, Mage 2, Priest 3 (**verified**,
`UmgSkin2.SelectClass` EnumProperty `CharacterClass`). Stored class (`EPlayerClass`) =
`(nation == 1 ? 100 : 200) + 6 + 2·classid`:

| Stored class | Status | Evidence |
|---|---|---|
| 106, 206, 208 | observed | level-1 actors 1862, 7810 (106), 8509 (206), 8540 (208) carry these ids (actors) |
| 108, 112, 212 | guessed | every captured actor of these classes (L18–L85) carries the even id; no level-1 actor |
| 110, 210 | guessed | no Mage actor in any capture; formula only |

Kurian is not creatable (K45): no `CharacterClass`, `ClassRace` or combo row.

| Race | Name | Nation | Gender | classid | Class | Family |
|---:|---|---:|---|---:|---:|---|
| 8 | Orc_Warrior_Male | 1 | M | 0 | 106 | Warrior |
| 15 | Orc_Warrior_Female | 1 | F | 0 | 106 | Warrior |
| 9 | Orc_Rogue_Male | 1 | M | 1 | 108 | Rogue |
| 14 | Orc_Rogue_Female | 1 | F | 1 | 108 | Rogue |
| 11 | Orc_Mage_Female | 1 | F | 2 | 110 | Mage |
| 16 | Orc_Mage_Male | 1 | M | 2 | 110 | Mage |
| 12 | Orc_Priest_Female | 1 | F | 3 | 112 | Priest |
| 13 | Orc_Priest_Male | 1 | M | 3 | 112 | Priest |
| 0 | Human_Warrior_Female | 2 | F | 0 | 206 | Warrior |
| 10 | Human_Warrior_Barbar | 2 | M | 0 | 206 | Warrior |
| 2 | Human_Rogue_Female | 2 | F | 1 | 208 | Rogue |
| 3 | Human_Rogue_Male | 2 | M | 1 | 208 | Rogue |
| 4 | Human_Mage_Female | 2 | F | 2 | 210 | Mage |
| 5 | Human_Mage_Male | 2 | M | 2 | 210 | Mage |
| 6 | Human_Priest_Female | 2 | F | 3 | 212 | Priest |
| 7 | Human_Priest_Male | 2 | M | 3 | 212 | Priest |

A request is legal iff `(nation, Race, classid)` equals one row (**verified**, rules `legalCombos`).
`Human_Warrior_Male` (race 1) has no row and is refused.

## 3. Level-1 stats and vitals per class family

### 3a. Formulas (L = level; STA, INT, STR include item bonuses; `trunc` towards zero)

- maxHp = trunc(COEF.hp·L²·STA + 0.1·L·STA + ⌊STA/5⌋ + 20) + item HP
- maxMp, classes with COEF.mp ≠ 0 (Mage, Priest): t = INT + 30; trunc(COEF.mp·L²·t + 0.2·L·t + ⌊t/5⌋ + 20) + item MP
- maxMp, classes with COEF.SP ≠ 0 (Warrior, Rogue): trunc(COEF.SP·L²·STA + 0.1·L·STA + ⌊STA/5⌋) + item MP
- maxWeight = (STR + L)·50 + weight bonus
- defense = trunc(COEF.Ac·(L + item AC))
- stat total (5 stats + unspent points) = 300 + 3·(min(L,60) − 1) + 5·max(0, L − 60) → **300 at L1**
- skill point total = 2·max(0, L − 9) → **0 at L1**

**verified**: all reproduce the captured characters with error 0 (initial `verification`: 126 checks,
0 failed; class_start §1c: seven characters incl. the L57 and L82 priests whose inputs the server
sent). At L1 the COEF term is below 0.2, so HP/MP at L1 depend almost only on STA/INT.

### 3b. Values

COEF rows (live RAM): 106/206 hp 0.0026 SP 0.003; 108/208 hp 0.0015 SP 0.003; 110/210 hp 0.0010
mp 0.0018; 112/212 hp 0.0015 mp 0.0015; Ac 1.0 for all.

| Family | STR | STA | DEX | INT | CHA | Free points | maxHp | maxMp | maxWeight | Defense | Stats status | Vitals status |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| Warrior (106/206) | 70 | 70 | 60 | 50 | 40 | 10 | 41 | 21 (SP) | 3550 | 1 | observed | observed |
| Rogue (108/208) | 60 | 55 | 70 | 55 | 50 | 10 | 36 | 16 (SP) | 3050 | 1 | STR observed; INT, CHA template invariant; STA, DEX guessed | observed |
| Mage (110/210) | 50 | 40 | 50 | 75 | 75 | 10 | 32 | 62 (MP) | 2550 | 1 | guessed | guessed |
| Priest (112/212) | 50 | 60 | 55 | 75 | 50 | 10 | 38 | 62 (MP) | 2550 | 1 | guessed | guessed |

Values recomputed in this task from COEF and the formulas; they equal `content.class_start`
(class_start §1c). **K98 (O-1):** these `class_start` values are used; Rogue STA/DEX, Mage and
Priest stay guessed; every class starts with 10 unspent points. "Template invariant" = the same
value in every DM template of the class while the other stats absorb all level-up points, i.e. an
upper bound that every captured character of the class meets exactly. Derivation per family:

- **Warrior — observed.** Actor 1862 (class 106, L1, no item, `itemWeight` 0) has maxWeight 3550
  → STR 70; actors 7810 (106) and 8509 (206) also 3550; HP 41 and SP 21 hold only for STA 70–74, and
  the L2 actor 1963 (class 106: HP 48, SP 28, maxWeight 4250 → STR 83) fixes STA 70. DEX 60, INT 50,
  CHA 40 are the invariant values of all 9 Warrior DM templates; the L2 total 303 = 83 + 70 + 150
  matches exactly. 290 of 300 are stats → **10 unspent points at L1**.
- **Rogue.** HP 36 / SP 16 **observed** (actor 8540, class 208, L1); maxWeight 3050 → STR 60
  (**observed**; equal to the invariant of the 6 Rogue DM templates). INT 55 and CHA 50 are template
  invariants. STA 55–58 fits HP and SP; 55 and DEX 70 (STA + DEX = 125 with 10 free points, as the
  warrior) are **guessed**.
- **Mage — guessed.** DEX 50 is the invariant of the 18 Mage templates; STR 50 and STA 40 are the
  template minima (upper bounds); INT/CHA split the rest equally. No Mage actor exists in any capture.
  Range: maxHp ≤ 32 (STA ≤ 40), maxMp 58–68 for INT 65–90.
- **Priest — guessed.** DEX 55 and CHA 50 are template invariants and the L57 priest's own values;
  INT 75 in both own-stat captures and every template; STR + STA = 110 in all of them, STA 60 is the
  L57 priest's (upper bound). Range: maxHp 21–38 for STA 8–60.

**Correction of the prototype policy.** The Node prototype assigns all 300 points at L1 (no free
points; warrior STR 80, peer RE A4 candidate, `docs/account-character-store.md` "Creation" item 5).
The captures contradict it: STR 80 would give maxWeight 4050, the three level-1 warriors show 3550.
Task 20 uses `content.class_start` (10 free points), not the prototype policy (decided: K98 O-1).

### 3c. Other level-1 record values

| Value | Level 1 | Status | Evidence |
|---|---|---|---|
| level | 1 | verified | create contract; level-1 actors |
| exp | 0 | verified | definitional; `LEVEL_UP` L1 MaxExp 30 is the threshold to L2 |
| skill points (11 `skillPo` slots) | all 0 | verified | formula 2·max(0, L − 9) |
| current HP / MP | = max | observed | every level-1 actor has hp = maxHp, mana = maxMana |
| authority | 1 (player) | observed | every captured player actor; prototype `docs/gm-features.md` §1 (a new account is a player) |
| awake level | 0 | observed | L57 priest 0; DM templates only at L85 |
| craft info | 19 rows (cType 0–18), cXP 0, TimeDuration 0 | observed | UDP ch 43 frame 1620 (initial `common.craftInfo`) |
| accepted / completed / skill quests, animals, NFTs | empty | observed | empty even for the L57 priest (initial `common`) |
| zone | 7000 (Dorion) | verified | `DT_TeleportGateInfoDB` row "Dorion" LevelNumber 7000 MinLevel 1 |
| attack power (no weapon) | 4 (3 for a rogue) | ported (K141, Phase 3 Task 22; supersedes the guessed 3 of K98 O-6) | the port of the client's recalc (`docs/phase-3/formulas-attack-defence.md` §1.4–§1.5): unarmed `D` = 3 (0 for a rogue), `c` = 0, so attack = `trunc((STR + 40) × 3 × 0.005)` + 3 = 4 at level 1 for STR 50..=70; a rogue (`D` = 0) has 3; it reproduces the captured unarmed values 85 (P57) and 113 (P82) |
| gear score | 0 | guessed, K98 (O-6) | item-derived; no item equipped |
| gold, bank money, loyalty (+ monthly), action points, premium, clan, equipment, inventory, skill bar | from the start template (below); default rows empty / zero | K98 (O-2) | server-side values; only one L57 character observed; actor 1862 (L1) wears nothing, the other L1 actors wear only event/costume items; no L1 self 0x31 capture |
| auto-loot settings | struct default | guessed | the L57 priest's settings may be user-made |

**Start template (K98 O-2).** Everything a new character starts with beyond stats and vitals comes
from server-owned tables keyed by class and nation, like HDKO's `create_new_char_set` /
`create_new_char_value` (inspiration only): items (slot, item, amount), gold, bank money, premium,
action points, loyalty, clan and any other start value. Character creation reads them from the
database. The default rows are empty / zero, so the normal start is empty. Task 20 builds the tables;
their design goes to the user for approval (K46) before the migration.

### 3d. Start position (per nation, map data **verified**, use **guessed**)

`PlayerTown_C` (`MMOPlayerStart` subclass) actors of `/Game/Maps/Dorion/L_Dorion` (rules
`startLocation`), yaw 0, `PlayerLevelCap` 25:

| Nation | Actor | x | y | z | RandomRadius (cm) |
|---|---|---:|---:|---:|---:|
| 1 KARUS | LunaskarCastleTown1_0 | −103610.45 | −2891.3936 | −56.871857 | 1880.2515 |
| 2 ELMORAD | ProteanCastleTown1_1 | −103930.125 | −2871.0452 | −65.7056 | 1236.185 |

**Placement (K98 O-3):** the new character's first spawn, respawn, return to town and every
teleport to a start or teleport point land at a random point within the point's `RandomRadius`
around its centre. The randomness is injected (R-ARCH-8) and fixed in tests. The client does not
show the server's choice; the rule is the user's decision. `content.class_start` stores centre and
radius.

### 3e. Override proposals for `content.class_start` (K52)

| Column (rows) | class_start | Task 6 finding | Proposal |
|---|---|---|---|
| Warrior stats, free points, HP, SP (race 0, 8, 10, 15) | 70/70/60/50/40, 10, 41, 21, observed | confirmed (weight 3550 + L2 actor); the peer's STR 80 / 0 free points is contradicted | no override |
| Rogue HP 36, SP 16, STR 60 (race 2, 3, 9, 14) | observed | confirmed (actor 8540) | no override |
| Rogue STA 55, DEX 70 | guessed | no new evidence (STA 55–58) | no override; stays guessed |
| Mage stats and vitals (race 4, 5, 11, 16) | guessed | no new evidence; recomputed 32/62 | no override; stays guessed |
| Priest stats and vitals (race 6, 7, 12, 13) | guessed | peer candidate STA 60 / INT 75 → 38/62 agrees | no override; stays guessed (the candidate uses the same reasoning, not new evidence) |
| `class` 108, 110, 112, 210, 212 | guessed | no level-1 actor; formula | no override |
| zone and position | centre + `random_radius` | map data confirmed; K98 (O-3) uses the radius | no override (the random point is computed at placement, the columns stay) |

**Result: no override row is proposed.** No client value corrects an imported one, nothing that is
guessed in `class_start` became verified, and K98 (O-1) keeps the `class_start` values.

## 4. Character name rule (K93, K97) — final, not guessed

- **Rule:** ASCII letters, digits and underscore (`A–Z`, `a–z`, `0–9`, `_`), 3 to 20 characters:
  `^[A-Za-z0-9_]{3,20}$`, the approved table CHECK. The user's rule, final (K93, amended by K97);
  enforced by the server. Uniqueness is a server rule (Task 20).
- **What the client checks:** length only. `UmgSkin2` `ExecuteUbergraph_UmgSkin2` compares
  `KismetStringLibrary::Len` (UTF-16 code units) with ≤ 2 (@0x047e4) and > 20 (@0x04806), shows
  "Player Name Min 3 Max 20" (@0x0485c), and `OnTextChanged` truncates at 20 (`GetSubstring(…, 0,
  20)`, @0x0546e). No charset, regex or blocked-word check is called (`DT_BlockedWordsDT` is not used
  by the creator). **verified** (rules `nameRules.evidence`).
- The client shows a server refusal from `{"type": "<not success>", "message": …}` (peer RE A2).
- An ASCII name (underscore included) has the same bytes in ANSI and UTF-8, so the mixed name encodings of the TCP
  messages (gap list G-P1-14) do not matter for names created under this rule.

## 5. Movement speed base (K93, K96) — for Task 36

### 5a. Pawn movement component values

`ModularPlayerCharacter_C` uses `NativeCharacterMovementComponent` ("CharMoveComp",
`//Script/RiseOnline/NativeCharacterMovementComponent`, dump line 3373, SDK from line 33126). The
dump and the SDK give offsets and types, **no default values**; the values come from the peer's live
`read_instance` of the in-world pawn (peer-re-live-reads.md item (c): build 3794, a Priest in Dorion,
no buff, no mount, raw IEEE-754 hex given per field). A re-read in this task was not possible (no
client running the dumper); the CharMoveComp template export of the pawn Blueprint
(`data/raw/bps/Content__MMO__Blueprints__ModularPlayerCharacter.json`, 90 bytes) is unversioned and
cannot be decoded without the usmap (data-inventory section H).

| Field | Offset | Value | Unit | Status | Catalog |
|---|---:|---:|---|---|---|
| `MaxWalkSpeed` (engine) | 648 | 450.0 | cm/s | observed | `pawn.movement.max_walk_speed_cm_per_s` |
| `MaxPlayerWalkSpeed` (Rise) | 4120 (0x1018) | 150.0 | cm/s | observed | `pawn.movement.max_player_walk_speed_cm_per_s` |
| `SpeedPercend` (Rise, "SpeedPercent") | 4124 (0x101C) | 1.0 | factor | observed | — (neutral value at rest) |
| `PlayerWalkType` (Rise, `EWalkType`) | 4128 (0x1020) | not read | Sprint 0, Walk 1, SitDown 2, Mound 3 | enum verified | `catalog/enums/rise/character.toml` |
| `MaxWalkSpeedCrouched` | 652 | 300.0 | cm/s | observed | — (not used in Phase 1) |
| `MaxSwimSpeed`, `MaxFlySpeed`, `MaxCustomMovementSpeed` | 656, 660, 664 | 450.0 | cm/s | observed | — (not Phase 1) |
| `MaxAcceleration` | 668 | 8192.0 | cm/s² | observed | — |

Per class: the read is one Priest. Neither the dump nor any DataTable has a per-class or per-race
movement value (the movement fields live on the shared component class; `CharacterCreateDeatailsDT`
"Mobility" is a description texture). The same base for every class/race is **guessed** (register).

### 5b. Base per movement mode

| Mode (`EWalkType`) | Base | Status |
|---|---|---|
| Sprint (0) = run | `MaxWalkSpeed` 450 cm/s (`pawn.movement.run_base`) | guessed, K98 (O-5): the live read shows MaxWalkSpeed 450 at SpeedPercend 1.0, but the code that picks the field per mode is native |
| Walk (1) | `MaxPlayerWalkSpeed` 150 cm/s (`pawn.movement.walk_base`) | guessed, K98 (O-5): same |
| SitDown (2) | 0 (no movement while sitting) | guessed, K98 (O-5) |
| Mound (3) = mounted | `content.mount.speed` of the mount item (900–1100, cm/s) is written into `MaxWalkSpeed` and so replaces the run base | base swap **verified** (BP bytecode, below); unit cm/s guessed, K98 (O-4) (gap list G-P2-08) |

K98 (O-5): the same bases for every class and race (guessed).

**Alternative reading, not excluded.** 450 may be only the engine ceiling, and the run speed could
instead be `MaxPlayerWalkSpeed` 150 × `SpeedPercend` (peer-re-live-reads.md item (c) notes this).
The single read does not separate the two: `PlayerWalkType` was not read. A re-read of
`PlayerWalkType`, `MaxWalkSpeed` and the live velocity while running and while walking decides it.

**Speed modifier model (static BP bytecode of `MMOCharacter_C`, verified; peer RE follow-up
"Speed combine operator", `.superpowers/sdd/phase-1/peer-re-followups.md`):**

- `SpeedPercend` is **one slot**. `MagicType4DamageEvent(SkillID, Type, Stun, Speed, Duration)`
  assigns it `Speed / 100`, or `0.0` when the speed type (`Type4SpeedType`) is 22 or 47
  (`EX_Let` at `.uexp` 0x8486, then `SetSpeedPercent(SpeedPercend)` at 0x84fd). The right-hand side
  never reads the old value: **no accumulation**, the latest effect wins (a slow overwrites a buff).
- `MagicType4DamageRemoveEvent` carries no speed; the clear path calls `SetSpeedPercent(1.0)`
  (0x8fcd). These are the only two `SetSpeedPercent` call sites.
- The mount writes `CharacterMovement.MaxWalkSpeed` directly (block at 0x7d4e): a base swap,
  independent of `SpeedPercend`.
- **Open (native, guessed):** whether the native `SetSpeedPercent` computes base × pct or
  base × (1 + pct), and whether it clamps. Evidence for base × pct: the rest value 1.0 (live read and
  the clear path) and `movement_speed_percent` 100 = unchanged (150 = "+50 %", content table).
  Observable by a live read with one known speed buff active (follow-up "live experiment" steps 2–4).

**For Task 36:** the K96 modifiers collapse to `effective = base(mode, mount-swapped) ×
SpeedPercend`, where `SpeedPercend` is the value of the **latest** active MAGIC_TYPE4 speed effect
(`movement_speed_percent` / 100, or 0 for speed types 22/47, 1.0 when none). Stacked speed effects
are not summed or multiplied, and the client resets the slot to 1.0 on a remove event even if an
earlier effect is still running (the remove path does not restore it). `SetFrezePlayer(isFrezePlayer, colldown, SkillId)` roots the pawn
(speed 0, guessed).

### 5c. Modifier sources visible in the client (K96; full extraction is Task 4 Step 3c)

| Source | Data | Content table | Status |
|---|---|---|---|
| Walk/run toggle | `PlayerWalkType` | — | field verified, effect guessed (5b) |
| Mount | `MountInfoServerDT.Speed` float | `content.mount.speed` (48 rows, 900–1100) | column verified; writes `MaxWalkSpeed` (base swap) verified; unit cm/s guessed, K98 (O-4) |
| Skill buff / debuff | `MAGIC_TYPE4.Speed` int, 100 = unchanged | `content.magic_type_4.movement_speed_percent` (740 rows, 1–200; buff types 6 "speed up", 40 "speed down") | column verified (30 of 30 wire frames); one slot `SpeedPercend` = Speed/100, speed types 22/47 → 0, latest wins, verified (5b); native operator and clamp guessed |
| Transform | `MAGIC_TYPE6.Speed` int | `content.magic_type_6.movement_speed` (1 row, 0) | guessed |
| Freeze / root | `SetFrezePlayer`; MAGIC_TYPE4 speed types 22/47 set `SpeedPercend` 0 | — | UFunction and the 22/47 branch verified; `SetFrezePlayer` speed 0 guessed |
| Items and set bonuses | no movement-speed column in `ITEMTABLE*`, `ITEMEXT` or the title bonuses; `SET_ITEM*` has `IncMountSpeed` (mount speed bonus, sent as 0x13/02 attribute 33 into `m_IncreaseMountSpeed`) and `IncSpeedDebuffRate` / `DecSpeedDebuffRate` (strength of speed debuffs) | `content.item_set.increase_mount_speed`, `increase_speed_debuff_rate`, `decrease_speed_debuff_rate` (0..50; `item_set_extra` the same, all 0) | columns verified; units guessed (register); other item speed effects act through `MAGIC_TYPE4` buffs (guessed); see `blockers.md` G-P1-08 Step 3c |
| Per-map movement asset | `WordMovementSettingAsset` (jump, teleport, footsteps) | — | verified: not a speed source |

## 6. Questions to the user and their answers (K98)

The client cannot answer these; the user answered them in K98.

| # | Question | Answer (K98) | Status |
|---|---|---|---|
| O-1 | Level-1 base stats of Rogue (STA/DEX), Mage and Priest are not in any client table or capture. Keep the `class_start` values (3b)? | yes; every class has 10 unspent points (captures), not 0 as in the Node prototype | Rogue STA/DEX, Mage, Priest guessed |
| O-2 | Start gold, bank money, loyalty, action points, premium, equipment, inventory and skill bar of a new character: nothing evidenced. | a server-owned start template keyed by class and nation (3c); default rows empty / zero; table design approved by the user (K46) before its migration | decided |
| O-3 | Start point: centre of the nation's `PlayerTown_C` or a random point within `RandomRadius`? | random point within `RandomRadius` for first spawn, respawn, return to town and every teleport to a point; randomness injected (3d) | decided |
| O-4 | Mount speed (`content.mount.speed`, 900–1100): cm/s replacing the run base while mounted? | yes | guessed (unit); the base swap itself is verified (5b) |
| O-5 | Walk/run bases: run 450 cm/s, walk 150 cm/s, sitting 0, the same for every class and race? | yes | guessed |
| O-6 | Unarmed level-1 attack power 3 (formula with weapon damage 0) and gear score 0? | yes | guessed |

Resolved by decision, not asked: the name rule (K93, K97); the Mage class id 110/210 follows the
observed pattern (guessed, register); appearance colours are stored and echoed (peer RE A8 item 5);
morph limits use the union of `_00`/`_01` (peer RE A8 item 6, Task 20).

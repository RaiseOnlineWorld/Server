# `content.mechanic_setting` — named server constants of the combat mechanics

> **Design approved by the user on 2026-12-11 (K133).** The migration is `migrations/content/0020_mechanic_setting.sql`. Plan Task 9 of `docs/superpowers/plans/2026-12-11-phase-3-combat.md`; the values are approved later in Task 37.

Pattern and reasons: the server-owned companion tables of [magic_server_setting.md](magic_server_setting.md) (K52, K69).

| Field | Value |
|---|---|
| Kind | server_owned |
| Task group | Phase 3 (new; not part of groups 14a-14g) |
| Table comment | `server: named constants of regeneration, combat windows, death, loot and AI cadence; never written by the import` |
| Table status | guessed (a key is `verified` or `observed` only where its source says so) |
| Approval | design approved 2026-12-11 (K46, K133); the values are approved in Task 37 |
| Extractor | none |
| Rows | none from an import; the migration seeds the keys known at design time (below); a later task that needs a key adds its own seed row |

## 1. Sources

### 1a. Base sources (Rise)

| Source | Location | What it gives | Status |
|---|---|---|---|
| Official captures | `captures/` (0x38 town-return reasons 2/3) | the recent-damage window of `CombatRecentDamageWindowMs` | observed |
| Official sessions A and B | plan Tasks 10 and 11 (not yet run) | regeneration, experience-loss, loot and combat values | observed once run |
| Client item table | purchase limit used by the client (`npc_shop_item.md` 2c) | `GoldCarryCap` candidate | guessed (G-P4-10) |

Which source wins when two disagree: `docs/brainstorm/authoritative-source-map.md`; official observation (K33) beats every other source, and a value with no observation stays `guessed`.

### 1b. Inspiration (HDKO, K40)

| HDKO table / column | Idea taken | Difference from Rise | Resulting column status |
|---|---|---|---|
| HDKO `docs/server/{AiTick-threading.md, MonsterAggression.md, DeathSystem.md, LootSystem.md}` | which constants exist (scan interval, leash, activity margin, loot windows, exp loss) | no HDKO number is copied as a value unless it is entered as `guessed` with that source | guessed |

## 2. Columns

| New name | Original | Type | Meaning | Unit | Enum | Null | Status | Basis / note |
|---|---|---|---|---|---|---|---|---|
| `setting_key` | — | text | Name of the constant; equals a variant of the code enum `MechanicKey` (D-7) | — | — | no | guessed | primary key; CamelCase with the unit as the last word (`...Ms`, `...Cm`, `...Percent`) |
| `value` | — | numeric | The value in the unit of the key | `unit` column | — | no | guessed | `numeric` holds integers, percents and factors without float rounding; the code narrows it per key |
| `unit` | — | text | Unit word: `ms`, `cm`, `percent`, `factor`, `count`, `gold` | — | — | yes | guessed | NULL only for a dimensionless count |
| `status` | — | text | `verified`, `observed` or `guessed` (spec 18.3) | — | — | no | guessed | CHECK in (`verified`,`observed`,`guessed`) |
| `source` | — | text | Where the value comes from (capture id, session, document and line, or HDKO file) | — | — | no | guessed | CHECK `source <> ''`; a value without a source is refused |
| `note` | — | text | Free explanation | — | — | yes | guessed | |

Keys seeded by the migration (value, status, source):

| Key | Value | Status | Source |
|---|---|---|---|
| `CombatRecentDamageWindowMs` | 3000 | verified | 0x38 reasons 2/3 in the existing captures |
| `ChannelChangeCombatWindowMs` | 3000 | guessed | K121 U-8 |
| `GoldCarryCap` | 2100000000 | guessed | G-P4-10, the client's purchase limit |
| `LevelCap` | 85 | verified | K139 (user decision 2026-12-12); the client's setting `0x14BEEB660` holds 85 (`formulas-progression-loot.md` §0.4); migration `content/0023` (Task 14); unit NULL (a level, a dimensionless count) |
| `SpawnFirstDelayMs` | 15000 | verified | `docs/data/event-spawn-model.md` §1.2; migration `content/0024` (Task 18, K146); unit `ms` |
| `BossUpperChannelFrom` | 3 | verified | `event-spawn-model.md` §1.2; migration `content/0024` (Task 18, K146); unit `count` |
| `BossUpperChannelRollMax` | 100 | verified | `event-spawn-model.md` §1.2 (roll 0..100); migration `content/0024` (Task 18, K146); unit `count` |
| `BossUpperChannelPassMax` | 10 | verified | `event-spawn-model.md` §1.2 (spawn when the roll is at most 10); migration `content/0024` (Task 18, K146); unit `count` |
| `AiScanIntervalMs` | 300 | guessed | HDKO `constants/Npc.h:40-52`, `Monster.cpp:327-335` (think 300 ms); migration `content/0026` (Task 21, K146); unit `ms` |
| `AiKeepHarderHitPercent` | 50 | guessed | HDKO keep-or-switch rule (`hdko-npc-ai.md`); migration `content/0026` (Task 21, K146); unit `percent`: a roll (0 ..= 100) below it keeps the target when its last hit was the harder one |
| `AiKeepFartherStrikerPercent` | 80 | guessed | HDKO keep-or-switch rule; migration `content/0026` (Task 21, K146); unit `percent`: a roll below it (and not below the first) keeps the target when the striker is farther away |
| `AiKeepLowerDefencePercent` | 95 | guessed | HDKO keep-or-switch rule; migration `content/0026` (Task 21, K146); unit `percent`: a roll below it (and not below the second) keeps the target when its defence is lower; a higher roll switches |
| `AiLeashCm` | 8000 | guessed | fallback only when a profile has no give-up distance (8000 = the largest AttackMelee beyond-distance in Rise's data); used only by a profile with neither a reachable give-up distance (the AttackMelee beyond trigger to Idle, or the AttackRanged one when a ranged switch makes it reachable) nor an `idle_maximum_slot_distance` (controller ruling, Task 14 re-review; Task 21 review m-1); migration `content/0026` (Task 21, K146); unit `cm` |
| `AiActivityMarginCm` | 4800 | guessed | HDKO activity cell of 48 m (`Monster.cpp:152-159`); migration `content/0026` (Task 21, K146); unit `cm` |
| `NpcInteractionRangeCm` | 1100 | guessed | HDKO NPC interaction range (`kMaxNpcRange` 11 m, `hdko/game/common/constants/Trade.h:365`); migration `content/0027` (Task 23, K146); unit `cm` |
| `GmBasicAttackDamage` | 32500 | guessed | compiled value of the client's settings word 0x14BEEB520 (fad 0.4, 2.4); migration `content/0029` (Task 24, K151); unit `count`: the damage of a basic attack whose attacker has authority 0 (game master); nothing else of the hit runs |
| `MagicDamageFormula` | 1 | guessed | compiled value of the client's settings word 0x14BEEB528 (fsd 4.2, 11); migration `content/0029` (Task 24, K151); unit `count`: the formula generation of GetMagicDamage: 1 the Rise form, 0 the older form, any other value adds no elemental damage |
| `RogueType2SkillVariant` | 2 | guessed | compiled value of the client's settings word 0x14BEEB52C (fad 0.4, 2.5; fsd 6.2); migration `content/0029` (Task 24, K151); unit `count`: the base value variant of a rogue's type-1 skill of Type 2 (2, 3 or 4; any other value takes the m_HandAttack form) |
| `DamageSpreadFactor` | 0.2 | guessed | compiled value of the client's settings float 0x14BEEB5A4 (fad 0.4, 2.4; fsd 11); migration `content/0029` (Task 24, K151); unit `factor`: the random range factor of the spread of the basic attack and of type-1 and type-2 skill damage |
| `ReducedSpreadFactor` | 0.15 | guessed | compiled value of the client's settings float 0x14BEEB5A8 (fad 0.4; fsd 6.2); migration `content/0029` (Task 24, K151); unit `factor`: the random range factor of the spread of the rogue variants 2 and 4 of a type-1 Type 2 skill |
| `ArrowCriticalMinFactor` | 0.2 | guessed | compiled value of the client's settings float 0x14BEEB5AC (fad 0.4; fsd 6.3); migration `content/0029` (Task 24, K151); unit `factor`: the lower bound of the extra multiplier of a critical arrow |
| `ArrowCriticalMaxFactor` | 0.3 | guessed | compiled value of the client's settings float 0x14BEEB5B0 (fad 0.4; fsd 6.3); migration `content/0029` (Task 24, K151); unit `factor`: the upper bound of the extra multiplier of a critical arrow |
| `DungeonMonsterBonusOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB697 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: m_IncreaseDungeonMonsterDamageRate raises damage against a monster in a dungeon |
| `ChanceDamageBonusOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB699 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: the m_IncreaseDamageRate roll runs |
| `MonsterWeaponMitigationOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB6C9 (fad 0.4, 3); migration `content/0029` (Task 24, K151); unit `count`: non-zero: GetACDamage applies the target's weapon-kind row 0 against a target that is not a player |
| `RuneCriticalCooldownMs` | 30000 | guessed | compiled value of the client's settings float 0x14BEEB7C8, 30.0 s (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `ms`: the cooldown of the rune critical bonus; 0 = no cooldown |
| `ItemTriggerCooldownMs` | 45000 | guessed | compiled value of the client's settings float 0x14BEEB7CC, 45.0 s (fsd 4.6, 11); migration `content/0029` (Task 24, K151); unit `ms`: the cooldown of the item-skill triggers of GetMagicDamage's tail |
| `ItemTriggerSpellCountOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB7D5 (fsd 4.4, 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: GetMagicDamage passes the skill's arrow count to the item-skill triggers |
| `RuneCriticalBonusPercent` | 25 | guessed | compiled value of the client's settings word 0x14BEEB7F4 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `percent`: the percent the rune critical adds to the damage |
| `PriestTargetBonusOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB7FF (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: a priest-line target whose base INT is above PriestTargetIntThreshold takes PriestTargetBonusPercent more damage |
| `PriestTargetIntThreshold` | 150 | guessed | compiled value of the client's settings word 0x14BEEB800 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: the base INT above which a priest-line target takes the extra damage |
| `PriestTargetBonusPercent` | 10 | guessed | compiled value of the client's settings word 0x14BEEB804 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `percent`: the extra damage percent against such a priest |
| `SpecialDamageModeDamage` | 10 | guessed | compiled value of the client's settings word 0x14BEEB808 (fad 0.4, 2.1); migration `content/0029` (Task 24, K151); unit `count`: the fixed damage of every hit on a player while the special damage mode is active |
| `ManaBurnCap` | 2000 | guessed | compiled value of the client's settings word 0x14BEEB818 (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: the most MP the one-shot mana burn takes |
| `SpecialDamageMode` | 0 | guessed | compiled value of the client's settings byte 0x14BEEB934 (fad 0.4, 2.1; fpl 0.4); migration `content/0029` (Task 24, K151); unit `count`: non-zero: the special damage mode (every hit on a player deals SpecialDamageModeDamage); the same byte stops the regeneration (Task 29) |
| `SpecialDamageModeKind` | 0 | guessed | compiled value of the client's settings byte 0x14BEEB936 (fad 0.4, 2.1); migration `content/0029` (Task 24, K151); unit `count`: 7: the special damage mode is active |
| `ArrowCriticalChancePercent` | 0 | guessed | runtime global 0x14C48DEF4, uninitialised in the analysed image (fad 0.4; fsd 6.3, O-3); migration `content/0029` (Task 24, K151); unit `percent`: the percent chance of a player's critical arrow |
| `Type1SpreadOff` | 0 | guessed | runtime global 0x14C48DF24, 0 in the analysed image (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: a type-1 skill deals its base value without the spread |
| `Type2SpreadOff` | 0 | guessed | runtime global 0x14C48DF25, 0 in the analysed image (fad 0.4; fsd 11); migration `content/0029` (Task 24, K151); unit `count`: non-zero: a type-2 skill deals its base value without the spread |
| `AttackTriggerHookOff` | 0 | guessed | runtime global 0x14C48DFD2, 0 in the analysed image (fad 0.4, 2.1); migration `content/0029` (Task 24, K151); unit `count`: non-zero: the basic attack skips the attacker's item-skill trigger hook |
| `DefendTriggerHookOff` | 0 | guessed | runtime global 0x14C48DFD3, 0 in the analysed image (fad 0.4, 2.1); migration `content/0029` (Task 24, K151); unit `count`: non-zero: the basic attack skips a player target's defence trigger hook |
| `PassiveReductionsOff` | 0 | guessed | runtime global 0x14C48DFE8 (fsd 7.4 step 8c); not on the K151 list; migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `count`: non-zero: a player's HP change skips the chance reduction and the class passives; the official priest's hits taken show the 85 % passive (official-session-mining.md 6), so 0 |
| `SwingIntervalToleranceMs` | 100 | guessed | ours (Task 24): the client's swing timer runs on world time and the requests carry network jitter; 24 official gaps: median 1.501 s, least 1.470 s against the 1.49 s interval; migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `ms`: a basic-attack request sooner than the swing interval since the last accepted swing by more than this lands nothing |
| `MonsterHitAttackFactor` | 200 | guessed | HDKO game/math/CombatMath.cpp:85-138 (F7, K141 fallback: GetDamageNpcToPlayer is a client stub, fad 7); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `count`: a monster's hit on a player: hitB = damage x this / (defence + MonsterHitDefenceOffset) |
| `MonsterHitDefenceOffset` | 240 | guessed | HDKO game/math/CombatMath.cpp:85-138 (F7); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `count`: a monster's hit on a player: the offset added to the defence of the divisor |
| `MonsterHitBaseFactor` | 0.85 | guessed | HDKO game/math/CombatMath.cpp:85-138 (F7); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `factor`: a monster's hit on a player: the share of hitB every landed hit deals |
| `MonsterHitSpreadFactor` | 0.3 | observed | official recording of 2026-12-22: 949 hits of 16 monsters on one Rogue, defence 1 to 178; with a base factor of 0.85, 0.29 and 0.31 do not fit (status: migration `content/0133`, Phase 4 Task 38c). Before: HDKO game/math/CombatMath.cpp:85-138 (F7); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `factor`: a monster's hit on a player: the share of the roll 0 ..= hitB added |
| `MonsterHitGreatPercent` | 150 | observed | official recording of 2026-12-22: 949 hits of 16 monsters on one Rogue, defence 1 to 178; 1.49 and 1.51 do not fit (status: migration `content/0133`, Phase 4 Task 38c). Before: HDKO game/math/CombatMath.cpp:125-127 (F7, CNpc GREAT_SUCCESS x1.5); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `percent`: a monster's hit on a player: the percent a great success deals |
| `MonsterHitMinimumDamage` | 1 | guessed | HDKO game/math/CombatMath.cpp:85-138 (F7: at least 1); migration `content/0029` (Task 24; approved by the user as proposed, K152, 2026-12-13); unit `count`: a monster's hit on a player: the least damage of a landed hit |
| `DeathExpLossPercent` | 4 | observed | official session 2026-12-12, K142: level 82 without a premium lost 221,315,968 = 4 % of 5,532,899,200; migration `content/0031` (Task 26); unit `percent`: the percent of the level's maximum experience a player loses at a death; a premium lowers it by its `experience_restore_percent` (guessed, K142) |
| `SameVictimKillLimit` | 50 | guessed | compiled value of the client's settings word 0x14BEEB754 (fpl 0.4, 2), K151; migration `content/0031` (Task 26); unit `count`: the most rewarded kills of the same enemy player in a row; above it the attacker gets no reward; 0 = no limit |
| `LootOwnershipMs` | 30000 | guessed | K146 (Task 37a): ours, the DropBox_C Blueprint is not in the executable (fpl 5.5, O6); no two-character capture (K140 U-2); migration `content/0033` (Task 30, K146, K151); unit `ms`: how long the loot owner and its list alone may take from a box after it appears; then anyone may |
| `LootBoxLifeMs` | 30000 | observed | K146 (Task 37a): official session 2026-12-12, 16 unlooted boxes closed 29.8-30.5 s after they opened (official-session-mining.md 12); migration `content/0033` (Task 30, K146, K151); unit `ms`: the life of a loot box whose monster template has no box_life; it restarts at the owner's first open of a box with content |
| `LootSoloGroupKeyBase` | 255 | guessed | compiled value of the client's settings word 0x14BEEB510 (fpl 0.4, 5.1), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the base of the group key of a solo damager in the owner modes 1, 2 and 8: base + 100 + its id |
| `LootPartyCoinFactor` | 0.3 | guessed | compiled value of the client's settings float 0x14BEEB57C (fpl 0.4, 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `factor`: the party gold factor of gold mode 1 and of GetPartyCoinDrop |
| `LootDropRateBonusOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB698 (fpl 0.4, 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: non-zero: the looter's m_IncreaseDropRateItem raises the drop chance |
| `LootGoldMode` | 3 | guessed | compiled value of the client's settings word 0x14BEEB6B8 (fpl 0.4, 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the gold mode of the drop generator: 1, 2 or 3 |
| `LootBoxTypeLowRollMax` | 2000 | guessed | compiled value of the client's settings word 0x14BEEB7EC (fpl 0.4, 5.2), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the box drop type roll of title 3: a roll of 1..10000 at most this gives type 0 |
| `LootBoxTypeMiddleRollSpan` | 4000 | guessed | compiled value of the client's settings word 0x14BEEB7F0 (fpl 0.4, 5.2), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the box drop type roll of title 3: a roll above LootBoxTypeLowRollMax + this gives type 2, else type 1 |
| `LootPremiumOnlyGateOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB7FD (fpl 0.4, 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: non-zero: a monster with a premium list drops only for a looter with one of its premium types |
| `LootPlayerCounterGate` | 36000 | guessed | compiled value of the client's settings word 0x14BEEC41C (fpl 0.4, 5.3 gate 3), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the per-player drop gate of the generator: the seconds the player helper ran today, while it runs (Phase 4 Task 33; inferred, 36000 s is the "10:00:00" of the helper window) |
| `LootBoxDropTypeOn` | 0 | guessed | runtime global 0x14C48DF4C, 0 in the analysed client image (fpl 5.1, 5.2), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: non-zero: the box drop type is rolled from the title at the spawn and the owner modes other than 0 run |
| `LootPartyDropAverageOn` | 0 | guessed | runtime global 0x14C48DFDA, 0 in the analysed client image (fpl 5.3 gate 6), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: non-zero: the drop percent of a looter in a party is its party's average |
| `LootDropEventPercent` | 0 | guessed | runtime global 0x14C48DEF1, 0 in the analysed client image (fpl 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `percent`: the global drop event percent added to every slot's chance |
| `LootStopFlags` | 0 | guessed | runtime global 0x14C48DF38, 0 in the analysed client image (fpl 5.3), K151; migration `content/0033` (Task 30, K146, K151); unit `count`: the flag word of the drop generator: bit 18 stops every drop, bit 29 the gold, bit 30 the items |
| `LootRangeCm` | 1100 | guessed | K159: the same as `NpcInteractionRangeCm`; the 38 official `TryToLootBox` calls of 2026-12-12 reached 41 / 182 / 774 cm (min / median / max, player to box); migration `content/0033` (Task 30, K159); unit `cm`: the farthest a player may be from a loot box, or from the NPC a chest request names, for the request to be served |
| `CastAnchorToleranceCm` | 30 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:3620-3643, game/unit/Upc.cpp:10424-10432 (the 30 cm cast anchor; magst 2.2 gate 2); migration `content/0030` (Task 25, K153); unit `cm`: a cast-bar skill whose caster stands farther than this from the point where it opened the cast fails its landing |
| `CastTimeLenientPercent` | 50 | guessed | ours (Task 25, D-11): CastTime has no resolved unit (15 took 1.44 s and 20 took 1.36 s on the wire, 96 % and 68 % of the raw number read as tenths of a second); migration `content/0030` (Task 25, K153); unit `percent`: a landing sooner than this percent of the nominal cast time (the raw CastTime read as tenths of a second) is logged as a violation and still lands |
| `CastOpenTimeoutExtraMs` | 5000 | guessed | ours (Task 25, D-11); migration `content/0030` (Task 25, K153); unit `ms`: an open cast whose landing request has not come this long after its nominal cast time is closed by the tick |
| `CooldownGracePercent` | 10 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4577-4599, game/common/constants/Magic.h:1170-1196 (ReCastTime x 90 ms per tenth: a 10 % grace); migration `content/0030` (Task 25, K153); unit `percent`: the cooldown a landed cast stamps is the row's ReCastTime less this percent, so that the server is never stricter than the client |
| `CastLandingRangeFactor` | 2 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4139-4186 (a cast-bar skill at phase 3 is checked against twice its range; magst 2.2 gate 19); migration `content/0030` (Task 25, K153); unit `factor`: at the landing of a cast-bar skill the reach bound is multiplied by this, so that a target may walk during the cast |
| `CastGroundSlackCm` | 2400 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:4187-4220, game/common/constants/Magic.h:1005 (range + 24 m; magst 2.2 gate 20); migration `content/0030` (Task 25, K153); unit `cm`: the ground point of an area cast must lie within the skill's range plus this of the caster |
| `DotStepMs` | 2000 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5756-5796, game/common/constants/MagicUnit.h:78-80 (one tick every 2 s, F11); most Rise texts say every 2 seconds; the official session's monster curses ticked every ~2.0 s (official-session-mining.md 3); migration `content/0030` (Task 25, K153); unit `ms`: the step of an over-time effect of MAGIC_TYPE3: ticks = duration / step, the total spread over the ticks |
| `ArrowReachCm` | 5500 | guessed | guessed (HDKO): game/common/constants/Magic.h:943 (the archery gate reach 55 m; magst F17's arrow part); migration `content/0030` (Task 25, K153); unit `cm`: the server's own reach of an arrow skill: the client's isInAttackRange is always true for arrows (a bow's Range 320-420 read as metres, fsd 9.2) |
| `FlySkillCooldownOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB76C (fsd 10, 11); migration `content/0030` (Task 25; K151 (compiled tunable)); unit `count`: non-zero: a landed cast stamps the skill's cooldown (FlySkillConsume); 0 stamps none |
| `CastBarFromCastTime` | 10 | guessed | ours (Task 25): official session 2026-12-12: skills of CastTime 0 and 5 (Superior Impact, Sprint, Aarvad's Myth, the potions) land on their only request, skills of CastTime 15 send phase 3 after their cast bar; 10 to 13 were not observed; migration `content/0030` (Task 25, K153); unit `count`: a skill whose raw CastTime is at least this has a cast bar (phase 1 opens, phase 3 lands); below it the phase-1 request lands it |
| `MagicDamageCharismaDivisor` | 102.5 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `factor`: the guessed magic damage: a mage-line caster scales the amount by ceil(amount x CHA / this) |
| `MagicDamageCoefficient` | 485 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: amount = this x amount / (resistance + MagicDamageResistOffset) |
| `MagicDamageResistOffset` | 510 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the offset added to the target's resistance of the divisor |
| `MagicDamageSpreadFactor` | 0.1 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `factor`: the guessed magic damage: the share of the roll 0 ..= amount / 2 added |
| `MagicDamageBaseFactor` | 0.85 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `factor`: the guessed magic damage: the share of the amount every hit deals |
| `MagicDamagePlayerDivisor` | 3 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the divisor against a player target |
| `MagicDamageWarriorDivisor` | 2 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the divisor of a warrior-line caster |
| `MagicDamageCap` | 32000 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the largest amount either way |
| `MagicDamageAttackDivisor` | 5 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: a caster outside the mage line folds in its attack x 100 / this |
| `MagicDamageHitFactor` | 2 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the attack term's hitB = attack x this / (defence + MagicDamageDefenceOffset) |
| `MagicDamageDefenceOffset` | 240 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: the offset added to the target's defence in the attack term |
| `MagicDamageApDivisor` | 80 | guessed | guessed (HDKO): hdko/game/magic/MagicEngine.cpp:5821-5966, game/common/constants/Magic.h:1407-1443 (F9, the magic damage; no client body, fsd 5.2); migration `content/0030` (Task 25, K153); unit `count`: the guessed magic damage: a caster outside the mage line deals hitB x (amount / this) |
| `FreezeMinMs` | 1000 | guessed | the client's compiled clamp of `SetFrezePlayer`'s duration, lower bound 1.0 s (native `0x1456B5F90`; `blockers.md` R3-07), approved at that value, guessed, by the user's K171 (3) (it replaces the controller ruling that had read it under K151); migration `content/0032` (Task 28); unit `ms`: the shortest movement lock of a freeze or stun |
| `FreezeMaxMs` | 5000 | guessed | the same compiled clamp's upper bound 5.0 s, approved at that value, guessed, by the user's K171 (3) (it replaces the controller ruling that had read it under K151); migration `content/0032` (Task 28); unit `ms`: the longest movement lock of a freeze or stun |
| `RegenIntervalMs` | 5000 | observed | the observed interval approved by K146: `observation-offline.md` §7.3 (median 5.10 s / 5.08 s), the official session 2026-12-12 (`official-session-mining.md` §7: 311 standing ticks, median 5.081 s); `HPTimeChange` has no native caller, the driver is server code (`fpl` §4.4); migration `content/0034` (Task 29); unit `ms`: how often a player's regeneration tick runs |
| `HpRegenProcOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB69D (fpl 0.4, 4.1), K151; migration `content/0034` (Task 29); unit `count`: non-zero: the item HP-regeneration proc of the tick runs |
| `MpRegenProcOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB69E (fpl 0.4, 4.1), K151; migration `content/0034` (Task 29); unit `count`: non-zero: the item MP-regeneration proc of the tick runs |
| `LowHp10TriggerOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB6A3 (fpl 0.4, 4.3), K151; migration `content/0034` (Task 29); unit `count`: non-zero: the 10 % low-HP set-item trigger runs |
| `LowHp20TriggerOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB6A5 (fpl 0.4, 4.3), K151; migration `content/0034` (Task 29); unit `count`: non-zero: the 20 % low-HP set-item trigger runs |
| `LowHp20TriggerChance` | 5000 | guessed | compiled value of the client's settings word 0x14BEEB6A8 (fpl 0.4, 4.3), K151; migration `content/0034` (Task 29); unit `count`: the chance of the 20 % trigger of 10000 (10000 fires without a roll, else a roll of 0 ..= 10000 below it) |
| `LowHp10TriggerChance` | 10000 | guessed | compiled value of the client's settings word 0x14BEEB6AC (fpl 0.4, 4.3), K151; migration `content/0034` (Task 29); unit `count`: the chance of the 10 % trigger of 10000 (10000 fires without a roll, else a roll of 0 ..= 10000 at most it) |
| `MonsterRegenIntervalMs` | 9000 | observed | measured (content `0924`, P9-170): the official recordings of 2026-12-25 and 2026-12-26 (`docs/phase-9/k357-data/k357-monsters-seen.csv`, K357) show 5 % per tick every 8.94 .. 9.13 s on four monsters (Black Mummy 9.04, Graveguard 9.02, Soul 9.13, Wumbat 8.94); before, approved by the user (K160): the official session 2026-12-12 (`official-session-mining.md` §2) bounds a monster's period to 8.35 .. 9.55 s (two monsters); 9000 lies inside the bound; HDKO's 15 s (`magst` F14) lies outside it; no client body (`fpl` §4.4); migration `content/0034` (Task 29); unit `ms`: how often a living monster regenerates, also in combat |
| `MonsterRegenPercent` | 5 | observed | approved by the user (K160): the official session 2026-12-12 (`official-session-mining.md` §2): 33 of 33 gains between two hits are trunc(5 % × maximum HP), also in combat; migration `content/0034` (Task 29); unit `percent`: the share of its maximum HP a living monster regains per tick, truncated |
| `RewindableUpgradeRateBonusOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB696 (executor 0x1457BA9D0), K188; migration `content/0046` (Phase 4 Task 11a); unit `count`: non-zero: the equipment bonus raises the chance of a relic or Nyra upgrade |
| `RewindablePassCouponOn` | 1 | guessed | compiled value of the client's settings byte 0x14BEEB7BE (executor 0x1457BA9D0), K188; migration `content/0046` (Phase 4 Task 11a); unit `count`: non-zero: the guaranteed relic scroll 810421000 is accepted |
| `HelperFreeDailyMinutes` | 0 | verified | K219 (6) (user, 2026-12-22): none, as the official game since patch 14.0.0 (July 2026) and the client's premium table (0 hours for every premium); migration `content/0091`, before 120 of `content/0090` (Phase 4 Task 33); unit `count`: the free minutes of the ROW Assistant per daily period for every premium but Elite |
| `JobChangeCooldownMs` | 60000 | guessed | user decision K208 (1), 2026-12-22: 60 seconds between two job changes; migration `content/0095` (Phase 4 Task 34); unit `ms`: the least time between two job changes of a character |
| `JobChangeMinimumLevel` | 1 | guessed | user decision K208 (1), 2026-12-22: the level must be enough for the job; every class_start class is open at level 1; migration `content/0095` (Phase 4 Task 34); unit `count`: the least character level of a job change |
| ~~`CraftingRecipeListServer`~~ | — | — | **Removed (K374 (4), question P8-N4-1, 2026-12-26):** all servers of one database shared it, so a second server would have offered the first one's recipe list (G-P8-63, data review N-4). Seeded by `content/0102` (Phase 4 Task 20, K65 27-A), deleted by `content/0554`; the loader refuses the key. The list a server offers is its own `game_server_id`, overridden for one server by `game.game_server.crafting_recipe_list` (game 0561, [`docs/tools/game-servers.md`](../../tools/game-servers.md)) |
| `PremiumSwitchCooldownMs` | 60000 | guessed | ours (Phase 4 Task 14): the client only says to wait for a while; migration `content/0102` (Phase 4 Task 20); unit `ms`: the least time between two switches of an account's active premium; 0 = no wait |
| `BattlePoints100Price` | 100000 | guessed | user decision K220 (1), 2026-12-22: the official price of the mobile edition; migration `content/0096` (Phase 4 Task 34); unit `gold`: the gold for 100 battle points |
| `BattlePoints250Price` | 400000 | guessed | user decision K220 (1), 2026-12-22: the official price of the mobile edition; migration `content/0096` (Phase 4 Task 34); unit `gold`: the gold for 250 battle points |
| `BattlePoints500Price` | 1000000 | guessed | user decision K220 (1), 2026-12-22: the official price of the mobile edition; migration `content/0096` (Phase 4 Task 34); unit `gold`: the gold for 500 battle points |
| `MonsterAreaHitDelayMs` | 1000 | observed | official recording of 2026-12-22: Snowman, MultiCastAgreeAlanSkill to the damage 1.0 s, one clear case; migration `content/0130` (Phase 4 Task 38c); unit `ms`: how long after its start an area of a monster's scripted skill lands |
| `MonsterAreaWarningMs` | 3000 | guessed | patch note 6.0.0 (1 Jun 2023): a visual warning 3 seconds before the areas of Frosthorn and Gor'Khan; guessed for every other monster; migration `content/0130` (Phase 4 Task 38c); unit `ms`: the same for an area whose row names a mark on the ground (trigger_effect_path, trigger_niagara_path) |
| `MonsterThrowDelayMs` | 450 | observed | official recording of 2026-12-22: Snowman, MultiCastAgreModePlayAnim to AIFlyAtack and the damage, median of 23; migration `content/0130` (Phase 4 Task 38c); unit `ms`: how long after its start a skill thrown at a target lands |
| `MonsterTurnWaitPercent` | 100 | guessed | the column names say seconds; the Snowman casts about four times as often (official recording of 2026-12-22), no other monster was seen; migration `content/0130` (Phase 4 Task 38c); unit `percent`: the wait columns of content.npc_agree_mode are read as this percent of seconds |
| `MonsterRandomAreaIntervalMs` | 2500 | guessed | the developers' note in the name of skill 29951146: they fall for 15 to 20 seconds; the rows hold 7 places; migration `content/0130` (Phase 4 Task 38c); unit `ms`: the time between two of the single areas a monster throws around itself |
| `ClanBuildingCostVersion` | 1 | guessed | user decision K227 (3): the buildings follow the Aarvad price list; migration `content/0900` (Phase 9, K351); unit `count`: which official price list the clan buildings follow: 1 Aarvad, 2 Galantis; it counts for what is started from then on |
| `ClanPremiumCash` | 10000 | observed | PN 17.0.0 picture 72 and official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop; migration `content/0900` (Phase 9, K351); unit `count`: the Rise Cash one Clan Premium takes out of the clan's balance |
| `ClanPremiumHours` | 720 | observed | official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop: 30 days; migration `content/0900` (Phase 9, K351); unit `count`: how long one purchase of Clan Premium lasts, in hours |
| `ClanPremiumExperiencePercent` | 20 | observed | official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop; migration `content/0900` (Phase 9, K351); unit `percent`: the experience a member gains from a kill while the clan has Clan Premium, in percent |
| `ClanPremiumGoldPercent` | 5 | observed | official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop; migration `content/0900` (Phase 9, K351); unit `percent`: the gold of a box a member gains while the clan has Clan Premium, in percent |
| `ClanPremiumBattlePoints` | 5 | observed | official forum post F 31205 and K227 (2): the Clan Premium of the Clan Shop; migration `content/0900` (Phase 9, K351); unit `count`: the battle points a member gains for a rewarded kill while the clan has Clan Premium |
| `ClanRefundPercent` | 50 | guessed | user decision K227 (1); migration `content/0900` (Phase 9, K351); unit `percent`: the share of its donations a removed member gets back, in percent |
| `ClanBankGrade` | 3 | guessed | user decision K227 (2); migration `content/0900` (Phase 9, K351); unit `count`: the lowest grade of a clan that may put items into the Clan Bank |
| `ClanBankSlots` | 160 | observed | PN 17.0.0 picture 71: 5 pages of 32; migration `content/0900` (Phase 9, K351); unit `count`: the slots of the Clan Bank; never more than the 256 its container holds |
| `MarketTaxPercent` | 3 | observed | PN 9.5.0; GameAHTax 3.0 in the official recording of 2026-12-22; migration `content/0900` (Phase 9, K351); unit `percent`: what the seller does not get of a sale in the marketplace, in percent of the price |
| `MarketMerchantTaxPercent` | 2 | observed | GameShopTax 2.0 in the official recording of 2026-12-22 (build 2026-12-17); migration `content/0900` (Phase 9, K351); unit `percent`: what the seller does not get of a sale at a hired merchant, in percent of the price |
| `MarketRoomMerchantTaxPercent` | 3 | observed | GameShopTax 3.0 on the official room servers of Land of Despair (zone 15000, recording of 2026-12-26) and the Snowball War (zone 18501, recording of 2026-12-25); 2.0 on every other zone server; migration `content/0990` (Phase 11 follow-ups); unit `percent`: the hired-merchant tax a room's server replicates as GameShopTax, in percent; the tax a sale at a hired merchant pays stays MarketMerchantTaxPercent |
| `MarketTotalMax` | 2100000000 | observed | the client's text C9 (docs/phase-6/client-texts.md); migration `content/0900` (Phase 9, K351); unit `gold`: the most gold the open orders of one kind of a character ask for together |
| `MarketSellerLevelMin` | 40 | observed | PN 3.1.1 (old); migration `content/0900` (Phase 9, K351); unit `count`: the level from which a player may offer goods in the marketplace |
| `MarketOrderHours` | 24 | observed | PN 4.3.0; migration `content/0900` (Phase 9, K351); unit `count`: how long an order of the marketplace stands, in hours |
| `MarketOrderLongHours` | 48 | observed | the official shop: 48 hours with the Craft premium or a Complete one; migration `content/0900` (Phase 9, K351); unit `count`: how long an order stands with the Craft premium or a Complete one, in hours |
| `MarketZone` | 7000 | observed | official forum post F 31075 (30 Oct 2026): purchases in Dorion only; migration `content/0900` (Phase 9, K351); unit `count`: the zone where the marketplace buys and sells (Dorion) |
| `MarketClosedChannel` | 10 | observed | official forum post F 31075 (30 Oct 2026): not on channel 10; migration `content/0900` (Phase 9, K351); unit `count`: the channel of the marketplace's zone without a marketplace; 0 = none |
| `MarketSalesLimitNone` | 8 | guessed | a guide's value (docs/research/web/2026-12-22-open-rules.md section 6); migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player without a premium |
| `MarketSalesLimitElite` | 8 | observed | official forum post F 31075 (30 Oct 2026); migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player with the Elite premium |
| `MarketSalesLimitRoyal` | 12 | guessed | ours: between Elite and Farm; migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player with the Royal premium |
| `MarketSalesLimitFarm` | 16 | observed | official forum post F 31075 (30 Oct 2026): Farm, XP and Battle; migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player with the Farm, XP or Battle premium |
| `MarketSalesLimitCraft` | 20 | observed | official forum post F 31075 (30 Oct 2026); migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player with the Craft premium |
| `MarketSalesLimitComplete` | 15 | observed | the official shop: Complete premium; migration `content/0900` (Phase 9, K351); unit `count`: the open sales of a player with a Complete premium |
| `MarketBuyLimitNone` | 0 | guessed | ours: the public rules name none; migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player without a premium |
| `MarketBuyLimitElite` | 0 | observed | official forum post F 31075 (30 Oct 2026): none with Elite; migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player with the Elite premium |
| `MarketBuyLimitRoyal` | 12 | guessed | ours: as its sales; migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player with the Royal premium |
| `MarketBuyLimitFarm` | 16 | observed | official forum post F 31075 (30 Oct 2026): Farm, XP and Battle; migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player with the Farm, XP or Battle premium |
| `MarketBuyLimitCraft` | 16 | observed | official forum post F 31075 (30 Oct 2026); migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player with the Craft premium |
| `MarketBuyLimitComplete` | 15 | guessed | ours: as its sales; migration `content/0900` (Phase 9, K351); unit `count`: the open buy orders of a player with a Complete premium |
| `SeasonResetDayOfMonth` | 1 | observed | patch notes 11.0.3: the action points start again on the first of every month; migration `content/0901` (Phase 9, P9-442); unit `count`: the day of the month a month of the action points starts on, at the daily reset; 1 to 28 (the moment of the day, the daily reset at 22:00 Turkish time, is U13, `docs/phase-3/guessed-values.md`) |
| `ClanBossTopLevelActionPoints` | 10000 | guessed | patch notes 11.0.3 and 14.0.0: the clan boss has the level of the clan; the highest level needs action points (the number 10,000 is ours, K386); migration `content/0902` (Phase 9, K386); unit `count`: the action points a clan needs for the clan boss of the highest level; a clan of the highest grade with fewer meets the level below it |

A key whose value is "open" is seeded only when Task 37 fixes its value; the migration never invents a number (R-PROTO-10).

Approved seed values (Task 37a, K146, 2026-12-12; each consuming task seeds its own keys with these values; Task 37 later replaces guessed values with observed ones):

| Key | Value | Unit | Status | Source | Task |
|---|---|---|---|---|---|
| `SpawnFirstDelayMs` | 15000 | ms | verified | `docs/data/event-spawn-model.md` §1.2 | 18 |
| `BossUpperChannelFrom` | 3 | count | verified | `event-spawn-model.md` §1.2 | 18 |
| `BossUpperChannelRollMax` | 100 | count | verified | `event-spawn-model.md` §1.2 (roll 0..100) | 18 |
| `BossUpperChannelPassMax` | 10 | count | verified | `event-spawn-model.md` §1.2 (spawn when the roll is at most 10) | 18 |
| `NpcMoveBroadcastIntervalMs` | 200 | ms | guessed | K146/K149 user decision; the official session 2026-12-12 measured 250 ms (37,596 intervals, p10 250, median 253) | 20 |
| `AiScanIntervalMs` | 300 | ms | guessed | HDKO `constants/Npc.h:40-52`, `Monster.cpp:327-335` (think 300 ms) | 21 |
| keep-or-switch thresholds | 50, 80, 95 | percent | guessed | HDKO keep-or-switch rule (`hdko-npc-ai.md`) | 21 |
| `AiLeashCm` | 8000 | cm | guessed | fallback only when a profile has no give-up distance; 8000 = the largest AttackMelee beyond-distance in Rise's data | 21 |
| `AiActivityMarginCm` | 4800 | cm | guessed | HDKO activity cell of 48 m (`Monster.cpp:152-159`) | 21 |
| `NpcInteractionRangeCm` | 1100 | cm | guessed | HDKO NPC interaction range | 23 |
| `DeathExpLossPercent` | 4 | percent | observed | official session 2026-12-12, K142 (the premium reduction is guessed, K142) | 26 |
| `LevelCap` | 85 | count | verified | K139 (user decision) | 14/27 |
| `RegenIntervalMs` | 5000 | ms | observed | `observation-offline.md` §7.3 (median 5.08 s / 5.10 s); official session 2026-12-12 5.08 s | 29 |
| `LootBoxLifeMs` | 30000 | ms | observed | official session 2026-12-12 (`official-session-mining.md` §12: 29.8–30.5 s; `box_life` 0 = 30 s; restarts at the owner's first open of a box with content) | 30 |
| `LootOwnershipMs` | 30000 | ms | guessed | the box is the owner's for its whole life (HDKO rights never lapse; no two-character capture, K140 U-2) | 30 |
| `LootRangeCm` | 1100 | cm | guessed | K159: the same as `NpcInteractionRangeCm`; the official reaches were 41 / 182 / 774 cm | 30 |

Compiled tunables of the ported bodies (K141 porting rule 6), seeded with their compiled value and `status = guessed`; the follow-up question of Task 37a confirms each before the phase gate:

| Key | Value | Unit | Status | Source | Task |
|---|---|---|---|---|---|
| `ExternalTitleBonusesOn` | 1 | count (a switch, 0..=1) | guessed | the client's compiled tunable `0x14BEEB692` (`formulas-attack-defence.md` §0.4, §1.8); approved by the user (K150); migration `content/0028` | 22 |

Keys of the events and duels (Phase 7, migration `content/0540`; the code enum is `EventSettingKey`, `crates/ro-content/src/mechanic/event.rs`):

| Key | Value | Unit | Status | Meaning | Source |
|---|---|---|---|---|---|
| `EventMaximumOpenRooms` | 100 | `count` | guessed | Rooms open at once on this server | ours: no source names a value |
| `EventEmptyRoomGraceMs` | 120000 | `ms` | guessed | How long a room stays open with nobody inside | ours: no source names a value |
| `EventRoomCloseForceMs` | 30000 | `ms` | guessed | How long a closing room waits for its players to go home | ours: no source names a value |
| `EventAwayMs` | 60000 | `ms` | guessed | How long a member of a war event may be away after a lost connection (K223 (3), K226 (3)) | user decisions K223 (3), K226 (3) |
| `EventRoomStartWaitMs` | 60000 | `ms` | guessed | How long a room waits for its last player before the preparation begins | ours: no source names a value |
| `EventResultMs` | 10000 | `ms` | guessed | How long the result stands before a room sends its players home | ours: no source names a value |
| `EventResumeCountdownMs` | 5000 | `ms` | guessed | The countdown before a paused fight goes on | ours: no source names a value |
| `EventPlayerKillPoints` | 1 | `count` | verified | The points of a killed player in a team war | ours: no source names a value |
| `EventBossCorpseMs` | 60000 | `ms` | guessed | How long the corpse of an event's boss lies that has no time of its own | ours: no source names a value |
| `EventRegistrationLeadMinutes` | 4 | `count` | guessed | The registration of an event with rooms opens so long before its start | user decision K409 (10) (2026-12-29): the guide's 4-minute join window (riserehberi.com event pages, read 2026-12-29); no official text names one (content 0965; was 10, ours) |
| `EventTeamSize` | 8 | `count` | guessed | The most players of a team where the event names no number | ours (Phase 7): no source names a value |
| `EventMinimumTeamSize` | 2 | `count` | guessed | The fewest players of a team where the event names no number; with fewer the event is cancelled | user decision K303 (3) (no official source names a value; content 0548) |
| `EventFreeForAllPlayers` | 50 | `count` | guessed | The most players of a room of everybody against everybody where the event names no number | ours (Phase 7): no source names a value |
| `EventStartOnTimeMs` | 60000 | `ms` | guessed | A start noticed no later than this is on time | ours: no source names a value |
| `EventCloseWaitMs` | 60000 | `ms` | guessed | A start waits so long for the run before it to be closed | ours: no source names a value |
| `EventDungeonResetMinuteUtc` | 540 | `count` | verified | The dungeon entries renew at this minute of the day in UTC: 12:00 Turkish time (K226 (1)) | user decision K226 (1): 12:00 Turkish time, like the official game |
| `EventDungeonEntryNeedsPremium` | 1 | `count` | verified | 1 = a dungeon entry needs an active premium (official) | official dungeon text (docs/research/web) |
| `EventDungeonLingerMs` | 30000 | `ms` | verified | How long the players stay in a finished dungeon before they go to town; the room waits longer for a player without a connection (`LATE_GRACE`, K226 (3)) | official guide F 16764 (2023-02-03), K411; content 1020 (was 120000, guessed) |
| `EventSevenfoldContestMs` | 60000 | `ms` | verified | Sevenfold: a monster stops taking damage when living players of both nations stand in its slot for longer than this | official staff post F 22130 (2025-12-04); content 1022; `ro_game::event::sevenfold::slot` (not wired yet, as Sevenfold) |
| `EventSurrenderEarliestMs` | 300000 | `ms` | observed | The first vote to give up comes so long after the start of the fight | official forum F 30904 (2026-07-17): no vote in the first 5 minutes after entering (content/1006) |
| `EventSurrenderVoteMs` | 30000 | `ms` | guessed | How long a vote to give up is open | the client draws the bar of the window for 30 seconds |
| `EventSurrenderAgainMs` | 180000 | `ms` | guessed | The next vote to give up comes so long after a lost one | ours: no source names a value |
| `EventInactiveAfterMs` | 60000 | `ms` | guessed | A player without input for so long may be voted out | ours: no source names a value |
| `EventInactiveVoteMs` | 30000 | `ms` | guessed | How long a vote against an inactive player is open | ours: no source names a value |
| `EventInactiveAgainMs` | 180000 | `ms` | guessed | No new vote against the same player for so long | ours: no source names a value |
| `EventKillCoinItem` | 508210007 | `count` | verified | The Kill Coin of the lucky draw: the item a kill of the enemy nation gives while a draw sells tickets; 0 = none | client item 508210007 "Kill coin" (ITEMEXT_22); PN 10.0.6 (17 May 2025) (content 0975) |
| `EventKillCoinZone` | 6000 | `count` | verified | The zone whose kills give the Kill Coin | PN 10.0.6 (17 May 2025): Death Valley (content 0975) |
| `EventKillCoinsPerKill` | 1 | `count` | verified | Kill Coins of one kill for each taker | PN 10.0.6 (17 May 2025): each kill drops 1 (content 0975) |
| `DuelMinimumHealth` | 100 | `count` | verified | The HP each side of a duel needs ("You need to have at least 100 hp to duel.", client text) | client text of PvpDualHPLimit (docs/phase-7/re-duel.md) |
| `DuelRingRadiusCm` | 2600 | `cm` | guessed | The radius of the ring of a duel, as the client draws it | client: DualFxActor_C.Radius 52 as the scale of a sphere of 50 cm (docs/phase-7/re-duel.md) |
| `DuelAskRangeCm` | 1000 | `cm` | guessed | How far apart the two may stand until the duel starts | ours: no source names a value |
| `DuelQuestionMs` | 30000 | `ms` | guessed | How long a challenge waits for its answer | ours: no source names a value |
| `DuelAskCooldownMs` | 3000 | `ms` | guessed | The time between two challenges of one player | ours: no source names a value |
| `DuelCalmMs` | 10000 | `ms` | guessed | How long a player must have been out of any fight before a duel | ours: no source names a value |
| `DuelCountdownMs` | 3000 | `ms` | guessed | The time between the start of a duel and the first hit that counts | ours: no source names a value |
| `DuelOutsideMs` | 5000 | `ms` | guessed | How long a duellist may stay outside the ring | ours: no source names a value |
| `DuelMaximumMs` | 300000 | `ms` | guessed | The longest duel | ours: no source names a value |
| `DuelTruceMs` | 10000 | `ms` | guessed | How long the two cannot harm each other after a duel | ours: no source names a value |
| `HpRegenProcOn`, `MpRegenProcOn` | 1, 1 | count (switches, 0..=1) | guessed | the client's compiled tunables `0x14BEEB69D`, `0x14BEEB69E` (`fpl` §0.4, §4.1); K151; migration `content/0034` | 29 |
| `LowHp10TriggerOn`, `LowHp20TriggerOn` | 1, 1 | count (switches, 0..=1) | guessed | `0x14BEEB6A3`, `0x14BEEB6A5` (`fpl` §0.4, §4.3); K151; migration `content/0034` | 29 |
| `LowHp20TriggerChance`, `LowHp10TriggerChance` | 5000, 10000 | count (of 10000) | guessed | `0x14BEEB6A8`, `0x14BEEB6AC` (`fpl` §0.4, §4.3); K151; migration `content/0034` | 29 |

Withdrawn (immediates of the client bodies, formula amendments F6, F13): `ShopSellDivisor`, `LootGoldMinPercent`, `LootGoldMaxPercent`.

### 2a. Guessed columns

All columns are proposal columns. Every row with `status = guessed` also gets a line in `docs/phase-3/guessed-values.md` (R-PROTO-10).

### 2b. Source columns not imported

none (no source table).

## 3. Keys, constraints, indexes

| Object | Name | Definition | Reason |
|---|---|---|---|
| Primary key | `mechanic_setting_pkey` | `(setting_key)` | one value per key |
| Check | `mechanic_setting_status_check` | `status in ('verified','observed','guessed')` | spec 18.3 |
| Check | `mechanic_setting_source_check` | `source <> ''` | no value without a source |
| Foreign key | none | | the key set is the code enum; boot compares both and refuses a missing or unknown key |
| Index | none | | read completely at boot |

## 4. Decisions

| # | Decision | Reason | Source |
|---|---|---|---|
| 1 | One key-value table instead of a column per constant | new constants arrive in many tasks (AI, loot, regeneration, combat); one seed row each, no schema change | D-7 |
| 2 | `value numeric` | integer and fractional constants in one column, exact | naming standard 2.2 |
| 3 | Mandatory `status` and `source` per row | every guessed value is registered and approved (R-PROTO-10, K33) | spec 18.3 |
| 4 | No foreign key and never written by the import | re-import must not depend on or overwrite operator values (R-DATA-4) | K52 |
| 5 | Boot refuses a missing key, an unknown key or a value outside its declared range | no literal in production code, no silent default (R-PROTO-5) | D-7 |

## 5. Open questions

| # | Question | Blocks | Who / how to resolve |
|---|---|---|---|
| 1 | ~~Final values of the open keys~~ **Closed 2026-12-18 (Task 37, K180):** the values and statuses stand as seeded (6 verified, 4 observed, 91 guessed); no key is raised to observed before the parity samples and the drop sample; no migration is needed | — | user approval K180 |

## 6. Verification

- **Parity:** not an imported table; no `ro-import report` row.
- **Sample row:** `CombatRecentDamageWindowMs` equals 3000 with status `verified` and a non-empty source.
- **Mapping vs migration:** this table has no mapping file; the migration is the definition.
- **Enum values:** every `setting_key` equals a `MechanicKey` variant and the reverse; `status` values are the three of the check.
